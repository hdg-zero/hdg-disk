//! Nettoyage : simulation, confirmation unique, puis exécution d'une ou plusieurs demandes.
//!
//! Chaque simulation porte un numéro. La fenêtre ne peut exécuter qu'elle, une fois affichée : un
//! changement d'option en produit une autre, et l'ancien numéro ne vaut plus rien.

use std::sync::Arc;

use hdg_disk_core::format_optional_bytes;
use hdg_disk_helper::{HelperClient, execute_via_pkexec};
use hdg_disk_index::{IndexPaths, load_pacman_db_smart};
use hdg_disk_sources::{
    ActionLog, ActionLogEntry, CleanupActionId, CleanupRequest, DryRunResult, ExecutionResult,
    PacmanDb, SafetyLevel, execute_action, simulate_action,
};
use serde::Serialize;

use super::{Event, Fact, Tasks};
use crate::text::{clean, clean_lines};

/// Demande exécutée avec succès.
pub type Completed = (CleanupRequest, ExecutionResult);
pub type Outcome = (CleanupRequest, Result<ExecutionResult, String>);

pub struct Job {
    request: CleanupRequest,
    /// Simulation, ou raison du refus.
    simulation: Result<DryRunResult, String>,
}

impl Job {
    /// Simulation d'une demande exécutable en l'état.
    fn runnable(&self) -> Option<&DryRunResult> {
        self.simulation
            .as_ref()
            .ok()
            .filter(|sim| sim.active_process_warning.is_none())
    }

    fn blocker(&self) -> Option<&str> {
        match &self.simulation {
            Ok(sim) => sim.active_process_warning.as_deref(),
            Err(err) => Some(err),
        }
    }
}

pub struct Simulated {
    jobs: Vec<Job>,
    pacman: Arc<PacmanDb>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Phase {
    Simulating,
    Ready,
    Executing,
}

pub struct Cleanup {
    plan: u64,
    phase: Phase,
    jobs: Vec<Job>,
    pacman: Arc<PacmanDb>,
    index_paths: IndexPaths,
    permanent: bool,
    failures: Vec<String>,
}

#[derive(Serialize)]
pub struct State {
    plan: u64,
    phase: Phase,
    title: String,
    facts: Vec<Fact>,
    /// Commandes exécutées telles quelles.
    commands: Vec<String>,
    details: String,
    refused: Vec<String>,
    failures: Vec<String>,
    /// Présent si la corbeille peut être évitée.
    permanent: Option<bool>,
    runnable: bool,
}

impl Cleanup {
    /// Lance la simulation de toutes les demandes, sous le numéro `plan`.
    pub fn new(
        tasks: &Tasks,
        plan: u64,
        mut requests: Vec<CleanupRequest>,
        pacman: Arc<PacmanDb>,
        index_paths: IndexPaths,
    ) -> Self {
        for request in &mut requests {
            if CleanupActionId::parse(&request.action_id)
                .is_some_and(CleanupActionId::allowed_in_root_helper)
            {
                request.path = None;
            }
        }
        let mut cleanup = Self {
            plan,
            phase: Phase::Simulating,
            jobs: Vec::new(),
            permanent: requests.iter().any(|request| request.permanent),
            pacman,
            index_paths,
            failures: Vec::new(),
        };
        cleanup.simulate(tasks, plan, requests);
        cleanup
    }

    pub fn is_executing(&self) -> bool {
        self.phase == Phase::Executing
    }

    fn simulate(&mut self, tasks: &Tasks, plan: u64, requests: Vec<CleanupRequest>) {
        self.plan = plan;
        self.phase = Phase::Simulating;
        self.failures.clear();
        let pacman = Arc::clone(&self.pacman);
        let index_paths = self.index_paths.clone();
        let work = move || {
            // Sans base pacman, les fichiers des paquets ne seraient pas reconnus comme protégés.
            let pacman = if pacman.is_empty() {
                Arc::new(load_pacman_db_smart(&index_paths))
            } else {
                pacman
            };
            let jobs = requests
                .into_iter()
                .map(|request| Job {
                    simulation: simulate_action(&request, &pacman)
                        .map_err(|err| format!("{err:#}")),
                    request,
                })
                .collect();
            Simulated { jobs, pacman }
        };
        tasks.run(work, move |result| Event::Simulated(plan, result));
    }

    pub fn receive_simulation(&mut self, plan: u64, result: Option<Simulated>) {
        if plan != self.plan || self.phase != Phase::Simulating {
            return;
        }
        self.phase = Phase::Ready;
        match result {
            Some(done) => {
                self.jobs = done.jobs;
                self.pacman = done.pacman;
            }
            None => self.interrupted("Simulation"),
        }
    }

    /// Relance la simulation avec ou sans corbeille, sous un nouveau numéro.
    pub fn set_permanent(&mut self, tasks: &Tasks, plan: u64, permanent: bool) {
        if self.phase != Phase::Ready || !self.can_skip_trash() {
            return;
        }
        self.permanent = permanent;
        let requests = self
            .jobs
            .drain(..)
            .map(|job| CleanupRequest {
                permanent,
                ..job.request
            })
            .collect();
        self.simulate(tasks, plan, requests);
    }

    fn can_skip_trash(&self) -> bool {
        !self.jobs.is_empty()
            && self.jobs.iter().all(|job| {
                matches!(
                    CleanupActionId::parse(&job.request.action_id),
                    Some(CleanupActionId::MoveToTrash | CleanupActionId::UserCacheTrash)
                )
            })
    }

    /// Exécute la simulation affichée. Tout autre numéro est ignoré.
    pub fn execute(&mut self, tasks: &Tasks, plan: u64) {
        if self.phase != Phase::Ready || plan != self.plan {
            return;
        }
        let work: Vec<(CleanupRequest, bool)> = self
            .jobs
            .iter()
            .filter_map(|job| Some((job.request.clone(), job.runnable()?.requires_root)))
            .collect();
        if work.is_empty() {
            return;
        }
        self.phase = Phase::Executing;
        self.failures.clear();
        let pacman = Arc::clone(&self.pacman);
        let run = move || {
            work.into_iter()
                .map(|(request, requires_root)| {
                    let result = if requires_root {
                        execute_as_root(&request)
                    } else {
                        execute_action(&request, &pacman, &ActionLog::default_user())
                            .map_err(|err| format!("{err:#}"))
                    };
                    (request, result)
                })
                .collect()
        };
        tasks.run(run, Event::Executed);
    }

    /// Ne garde que les demandes en échec et renvoie les autres. Vide, la fenêtre peut se fermer.
    pub fn settle(&mut self, outcomes: Option<Vec<Outcome>>) -> Vec<Completed> {
        self.phase = Phase::Ready;
        let Some(outcomes) = outcomes else {
            self.interrupted("Exécution");
            return Vec::new();
        };
        let mut completed = Vec::new();
        for (request, result) in outcomes {
            let error = match result {
                Ok(result) if result.success => {
                    self.jobs.retain(|job| {
                        (&job.request.action_id, &job.request.path)
                            != (&request.action_id, &request.path)
                    });
                    completed.push((request, result));
                    continue;
                }
                Ok(result) => result.message,
                Err(err) => err,
            };
            self.failures.push(about(&request, &error));
        }
        completed
    }

    pub fn has_failed(&self) -> bool {
        !self.failures.is_empty()
    }

    fn interrupted(&mut self, step: &str) {
        self.jobs.clear();
        self.failures = vec![format!("{step} interrompue : relancez un scan")];
    }

    pub fn state(&self) -> State {
        let runnable: Vec<&DryRunResult> = self.jobs.iter().filter_map(Job::runnable).collect();
        let first = self
            .jobs
            .iter()
            .find_map(|job| job.simulation.as_ref().ok());
        let simulating = self.phase == Phase::Simulating;
        State {
            plan: self.plan,
            phase: self.phase,
            title: match (self.jobs.len(), first) {
                _ if simulating => "Calcul de la commande et du gain".into(),
                (1, Some(sim)) => sim.title.clone(),
                (0 | 1, _) => "Action impossible".into(),
                (count, _) => format!("Nettoyer {count} éléments"),
            },
            facts: facts(&runnable),
            commands: runnable
                .iter()
                .map(|sim| clean_lines(&sim.exact_command))
                .collect(),
            details: match self.jobs.as_slice() {
                [job] => job
                    .simulation
                    .as_ref()
                    .map_or_else(|_| String::new(), |sim| clean_lines(sim.details.trim())),
                _ => String::new(),
            },
            refused: self
                .jobs
                .iter()
                .filter_map(|job| Some(about(&job.request, job.blocker()?)))
                .collect(),
            failures: self.failures.clone(),
            permanent: (!simulating && self.can_skip_trash()).then_some(self.permanent),
            runnable: self.phase == Phase::Ready && !runnable.is_empty(),
        }
    }
}

fn about(request: &CleanupRequest, message: &str) -> String {
    match &request.path {
        Some(path) => format!(
            "{} : {}",
            clean(&path.to_string_lossy()),
            clean_lines(message)
        ),
        None => clean_lines(message),
    }
}

fn facts(runnable: &[&DryRunResult]) -> Vec<Fact> {
    let Some(first) = runnable.first() else {
        return Vec::new();
    };
    let estimated: Option<u64> = runnable.iter().map(|sim| sim.estimated_bytes).sum();
    // Le plus prudent l'emporte : un lot ne s'annonce pas plus sûr que son pire élément.
    let safety = if runnable
        .iter()
        .any(|sim| sim.safety == SafetyLevel::Confirm)
    {
        SafetyLevel::Confirm
    } else {
        first.safety
    };
    let reversible = runnable.iter().all(|sim| sim.reversible);
    let root = runnable.iter().any(|sim| sim.requires_root);
    vec![
        Fact::new(
            if first.moves_to_trash {
                "Récupérable au vidage"
            } else {
                "Gain estimé"
            },
            format_optional_bytes(estimated),
            "primary",
        ),
        Fact::new(
            "Sûreté",
            safety.label_fr(),
            match safety {
                SafetyLevel::Safe => "good",
                SafetyLevel::Confirm => "warning",
                SafetyLevel::Info => "secondary",
            },
        ),
        if reversible {
            Fact::new("Réversible", "Oui, par la corbeille", "good")
        } else {
            Fact::new("Réversible", "Non", "warning")
        },
        Fact::new(
            "Droits",
            if root {
                "Administrateur"
            } else {
                "Utilisateur"
            },
            "primary",
        ),
    ]
}

/// Exécute par le helper D-Bus, ou par pkexec s'il n'est pas joignable.
fn execute_as_root(request: &CleanupRequest) -> Result<ExecutionResult, String> {
    let mut result = match HelperClient::connect(false) {
        Ok(client) => client.execute(request).map_err(|err| format!("{err:#}")),
        Err(dbus_err) => execute_via_pkexec(request)
            .map_err(|err| format!("{dbus_err:#} | secours pkexec : {err:#}")),
    }?;
    // Le helper tient son propre journal ; cette copie alimente l'historique de l'utilisateur.
    let logged = ActionLog::default_user().append(&ActionLogEntry {
        timestamp: jiff::Timestamp::now().to_string(),
        action_id: result.action_id.clone(),
        command: result.exact_command.clone(),
        dry_run: false,
        bytes_freed: result.bytes_freed,
        success: result.success,
        message: result.message.clone(),
    });
    if let Err(err) = logged {
        result
            .audit_warning
            .get_or_insert_with(|| format!("Journal utilisateur non écrit : {err:#}"));
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::mpsc;

    use super::*;

    fn request(path: &str) -> CleanupRequest {
        CleanupRequest {
            action_id: "move_to_trash".into(),
            path: Some(path.into()),
            ..Default::default()
        }
    }

    fn cleanup(paths: &[&str]) -> Cleanup {
        Cleanup {
            plan: 1,
            phase: Phase::Ready,
            jobs: paths
                .iter()
                .map(|path| Job {
                    request: request(path),
                    simulation: Err("test".into()),
                })
                .collect(),
            pacman: Arc::default(),
            index_paths: IndexPaths::from_base("/nonexistent".into()),
            permanent: false,
            failures: Vec::new(),
        }
    }

    fn result(success: bool) -> ExecutionResult {
        ExecutionResult {
            action_id: "move_to_trash".into(),
            exact_command: String::new(),
            bytes_freed: Some(1),
            success,
            message: "message".into(),
            audit_warning: None,
        }
    }

    #[test]
    fn partial_failure_keeps_only_failed_requests() {
        let mut cleanup = cleanup(&["/a", "/b", "/c"]);
        let completed = cleanup.settle(Some(vec![
            (request("/a"), Ok(result(true))),
            (request("/b"), Ok(result(false))),
            (request("/c"), Err("refus".into())),
        ]));
        assert_eq!(completed.len(), 1);
        assert_eq!(cleanup.failures, ["/b : message", "/c : refus"]);
        assert_eq!(cleanup.jobs.len(), 2);
    }

    #[test]
    fn full_success_leaves_nothing_to_show_and_a_crash_is_reported() {
        let mut cleanup = cleanup(&["/a"]);
        cleanup.settle(Some(vec![(request("/a"), Ok(result(true)))]));
        assert!(!cleanup.has_failed());
        cleanup.settle(None);
        assert!(cleanup.has_failed());
    }

    /// Attend la simulation d'un vrai fichier.
    fn simulated(target: &Path) -> (Cleanup, Tasks, mpsc::Receiver<Event>) {
        let (tx, rx) = mpsc::channel();
        let tasks = Tasks::new(tx);
        let mut cleanup = Cleanup::new(
            &tasks,
            1,
            vec![request(target.to_str().unwrap())],
            Arc::default(),
            IndexPaths::from_base("/proc/hdg-disk".into()),
        );
        receive(&mut cleanup, &rx);
        (cleanup, tasks, rx)
    }

    fn receive(cleanup: &mut Cleanup, rx: &mpsc::Receiver<Event>) {
        match rx.recv().unwrap() {
            Event::Simulated(plan, result) => cleanup.receive_simulation(plan, result),
            _ => panic!("simulation attendue"),
        }
    }

    #[test]
    fn only_the_displayed_simulation_can_run() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("cache");
        std::fs::write(&target, b"x").unwrap();
        let (mut cleanup, tasks, rx) = simulated(&target);
        assert!(cleanup.state().runnable);

        cleanup.execute(&tasks, 0);
        assert!(!cleanup.is_executing(), "numéro inconnu");

        // L'option change la commande : l'ancien numéro ne doit plus rien lancer.
        cleanup.set_permanent(&tasks, 2, true);
        cleanup.execute(&tasks, 2);
        assert!(!cleanup.is_executing(), "simulation en cours");
        receive(&mut cleanup, &rx);
        cleanup.execute(&tasks, 1);
        assert!(!cleanup.is_executing(), "simulation remplacée");
        assert!(target.exists());

        assert_eq!(cleanup.state().permanent, Some(true));
        cleanup.execute(&tasks, 2);
        assert!(cleanup.is_executing());
    }

    #[test]
    fn a_protected_path_is_refused_and_cannot_run() {
        let (mut cleanup, tasks, _rx) = simulated(Path::new("/usr/lib"));
        let state = cleanup.state();
        assert!(!state.runnable);
        assert_eq!(state.refused.len(), 1);
        cleanup.execute(&tasks, 1);
        assert!(!cleanup.is_executing());
    }
}
