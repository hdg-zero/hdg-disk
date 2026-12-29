//! Vue Volumes : disques, montage, chiffrement, éjection et santé SMART.
//!
//! Un fil attend les signaux d'UDisks2, un autre exécute l'opération demandée : rien n'est
//! interrogé périodiquement.

use std::ops::ControlFlow;
use std::path::PathBuf;

use anyhow::Result;
use hdg_disk_core::format_bytes;
use hdg_disk_volumes::{
    Client, Detail, Drive, Health, HealthStatus, StorageState, Usage, Volume, VolumeContent, watch,
};
use serde::Serialize;

use super::{Event, Fact, Tasks};
use crate::protocol::{DriveAction, VolumeAction};
use crate::secret::Secret;
use crate::text::{clean, clean_lines};
use crate::unlock;

/// Seuils à partir desquels l'occupation change de couleur.
const USAGE_WARNING: f32 = 0.85;
const USAGE_CRITICAL: f32 = 0.95;

/// Saisie de la phrase secrète d'un volume.
struct Prompt {
    /// Objet D-Bus du volume.
    volume: String,
    secret: Secret,
}

#[derive(Default)]
pub struct Volumes {
    watching: bool,
    storage: Option<StorageState>,
    error: Option<String>,
    /// Opération en cours ; une seule à la fois.
    running: Option<String>,
    outcome: Option<Result<String, String>>,
    prompt: Option<Prompt>,
    /// Volume à déverrouiller dès que l'état des disques est connu.
    unlock_when_ready: Option<String>,
}

#[derive(Serialize)]
pub struct State {
    ready: bool,
    error: Option<String>,
    running: Option<String>,
    /// Message de la dernière opération, et vrai si elle a réussi.
    outcome: Option<(String, bool)>,
    drives: Vec<DriveState>,
    others: Vec<VolumeState>,
    prompt: Option<PromptState>,
}

#[derive(Serialize)]
struct PromptState {
    volume: String,
    name: String,
    /// Nombre de caractères tapés.
    length: usize,
}

#[derive(Serialize)]
struct DriveState {
    id: String,
    name: String,
    detail: String,
    ejectable: bool,
    smart: bool,
    health: Option<HealthState>,
    volumes: Vec<VolumeState>,
}

#[derive(Serialize)]
struct HealthState {
    label: &'static str,
    tone: &'static str,
    facts: Vec<Fact>,
    warnings: Vec<String>,
}

#[derive(Serialize)]
struct VolumeState {
    id: String,
    /// Profondeur dans les conteneurs chiffrés.
    depth: usize,
    name: String,
    detail: String,
    icon: &'static str,
    tone: &'static str,
    size: String,
    usage: Option<UsageState>,
    status: String,
    /// Nécessaire au système : ne peut pas être démonté ici.
    critical: bool,
    actions: Vec<(VolumeAction, &'static str)>,
}

#[derive(Serialize)]
struct UsageState {
    text: String,
    ratio: f32,
    tone: &'static str,
}

impl Volumes {
    /// Nombre de disques présents, une fois la vue ouverte.
    pub fn drive_count(&self) -> Option<usize> {
        self.storage.as_ref().map(|storage| storage.drives.len())
    }

    /// Suit les disques à partir de la première ouverture de la vue.
    pub fn start_watching(&mut self, tasks: &Tasks) {
        if self.watching || self.error.is_some() {
            return;
        }
        self.watching = true;
        let sender = tasks.sender();
        let work = move || {
            let client = Client::connect()?;
            let mut failure = None;
            watch(&client, Detail::Full, |update| match update {
                Ok(update) => match sender.send(Event::Storage(update.state)) {
                    Ok(()) => ControlFlow::Continue(()),
                    Err(_) => ControlFlow::Break(()),
                },
                Err(err) => {
                    failure = Some(err);
                    ControlFlow::Break(())
                }
            })?;
            failure.map_or(Ok(()), Err)
        };
        tasks.run(work, |result: Option<Result<()>>| {
            Event::WatchEnded(match result {
                Some(Err(err)) => format!("{err:#}"),
                _ => "le suivi des disques s'est arrêté".into(),
            })
        });
    }

    pub fn retry(&mut self, tasks: &Tasks) {
        self.error = None;
        self.start_watching(tasks);
    }

    pub fn watch_ended(&mut self, err: String) {
        self.watching = false;
        self.error = Some(err);
    }

    /// Ouvre la saisie de la phrase secrète de ce volume, dès que les disques sont connus.
    pub fn unlock_when_ready(&mut self, query: String) {
        self.unlock_when_ready = Some(query);
        self.open_requested_prompt();
    }

    pub fn receive(&mut self, storage: StorageState) {
        self.storage = Some(storage);
        self.error = None;
        // Volume retiré, ou déverrouillé ailleurs : la saisie n'a plus d'objet.
        if let Some(prompt) = &self.prompt
            && !self.volume(&prompt.volume).is_some_and(is_locked)
        {
            self.prompt = None;
        }
        self.open_requested_prompt();
    }

    fn open_requested_prompt(&mut self) {
        let Some(storage) = &self.storage else {
            return;
        };
        let Some(query) = self.unlock_when_ready.take() else {
            return;
        };
        match storage.find_volume(&query) {
            Ok(volume) if is_locked(volume) => {
                let id = volume.object.clone();
                self.ask_secret(id);
            }
            Ok(volume) => {
                let name = volume.display_name();
                self.outcome = Some(Err(format!("{name} n'est pas verrouillé")));
            }
            Err(err) => self.outcome = Some(Err(format!("{err:#}"))),
        }
    }

    fn ask_secret(&mut self, volume: String) {
        self.prompt = Some(Prompt {
            volume,
            secret: Secret::default(),
        });
    }

    fn volume(&self, id: &str) -> Option<&Volume> {
        let mut volumes = self.storage.iter().flat_map(StorageState::volumes);
        volumes.find(|volume| volume.object == id)
    }

    pub fn type_secret(&mut self, text: &str) {
        if let Some(prompt) = &mut self.prompt {
            prompt.secret.push(text);
        }
    }

    pub fn erase(&mut self, all: bool) {
        if let Some(prompt) = &mut self.prompt {
            if all {
                prompt.secret.clear();
            } else {
                prompt.secret.pop();
            }
        }
    }

    /// Ferme la saisie et efface ce qui a été tapé.
    pub fn cancel_unlock(&mut self) {
        self.prompt = None;
    }

    pub fn dismiss(&mut self) {
        self.outcome = None;
    }

    pub fn finish(&mut self, outcome: Option<Result<String, String>>) {
        self.running = None;
        self.outcome = Some(
            outcome.unwrap_or_else(|| Err("opération interrompue de façon inattendue".into())),
        );
    }

    /// Exécute une opération à part, puis relit l'état.
    fn run(
        &mut self,
        tasks: &Tasks,
        label: String,
        operation: impl FnOnce(&Client) -> Result<String> + Send + 'static,
    ) {
        self.running = Some(label);
        self.outcome = None;
        let sender = tasks.sender();
        let work = move || {
            let client = Client::connect()?;
            let message = operation(&client);
            // Les signaux ne couvrent pas tout, comme l'espace occupé.
            if let Ok(state) = client.state() {
                let _ = sender.send(Event::Storage(state));
            }
            message
        };
        tasks.run(work, |result: Option<Result<String>>| {
            Event::VolumeDone(result.map(|done| done.map_err(|err| format!("{err:#}"))))
        });
    }

    pub fn submit_secret(&mut self, tasks: &Tasks) {
        if self.running.is_some() || self.prompt.as_ref().is_none_or(|p| p.secret.is_empty()) {
            return;
        }
        let Some(Prompt { volume, secret }) = self.prompt.take() else {
            return;
        };
        let Some(name) = self.volume(&volume).map(Volume::display_name) else {
            return;
        };
        self.run(tasks, format!("Déverrouillage de {name}"), move |_| {
            unlock::in_child(&volume, secret)
        });
    }

    /// Applique l'une des actions proposées pour ce volume. Renvoie le dossier à analyser.
    pub fn act(&mut self, tasks: &Tasks, id: &str, action: VolumeAction) -> Option<PathBuf> {
        let volume = self.volume(id)?.clone();
        let is_offered = actions(&volume)
            .iter()
            .any(|(offered, _)| *offered == action);
        if self.running.is_some() || !is_offered {
            return None;
        }
        let name = volume.display_name();
        match action {
            VolumeAction::Analyze => return volume.mount_points().first().cloned(),
            VolumeAction::Unlock => self.ask_secret(volume.object),
            VolumeAction::Mount => {
                self.run(tasks, format!("Montage de {name}"), move |client| {
                    let path = client.mount(&volume, false)?;
                    Ok(format!("{name} monté sur {}", path.display()))
                });
            }
            VolumeAction::Unmount => {
                self.run(tasks, format!("Démontage de {name}"), move |client| {
                    client.unmount(&volume)?;
                    Ok(format!("{name} démonté"))
                });
            }
            VolumeAction::Lock => {
                self.run(tasks, format!("Verrouillage de {name}"), move |client| {
                    client.lock(&volume)?;
                    Ok(format!("{name} verrouillé"))
                });
            }
        }
        None
    }

    pub fn act_on_drive(&mut self, tasks: &Tasks, id: &str, action: DriveAction) {
        let mut drives = self.storage.iter().flat_map(|storage| &storage.drives);
        let Some(drive) = drives.find(|drive| drive.object == id).cloned() else {
            return;
        };
        if self.running.is_some() {
            return;
        }
        let name = drive.name.clone();
        match action {
            DriveAction::Eject => {
                self.run(tasks, format!("Éjection de {name}"), move |client| {
                    client.eject(&drive)?;
                    Ok(format!("{name} peut être retiré"))
                });
            }
            DriveAction::RefreshHealth => {
                let label = format!("Lecture de la santé de {name}");
                self.run(tasks, label, move |client| {
                    client.refresh_health(&drive)?;
                    Ok(format!("Santé de {name} relue"))
                });
            }
        }
    }

    pub fn state(&self) -> State {
        let storage = self.storage.as_ref();
        State {
            ready: storage.is_some(),
            error: self.error.as_deref().map(clean_lines),
            running: self.running.as_deref().map(clean),
            outcome: self.outcome.as_ref().map(|outcome| match outcome {
                Ok(message) => (clean_lines(message), true),
                Err(message) => (clean_lines(message), false),
            }),
            drives: storage.map_or_else(Vec::new, |s| s.drives.iter().map(drive_state).collect()),
            others: storage.map_or_else(Vec::new, |s| volume_states(&s.other_volumes)),
            prompt: self.prompt.as_ref().map(|prompt| PromptState {
                volume: prompt.volume.clone(),
                name: self
                    .volume(&prompt.volume)
                    .map(|volume| clean(&volume.display_name()))
                    .unwrap_or_default(),
                length: prompt.secret.length(),
            }),
        }
    }
}

fn is_locked(volume: &Volume) -> bool {
    matches!(volume.content, VolumeContent::Encrypted { unlocked: None })
}

fn drive_state(drive: &Drive) -> DriveState {
    let size = if drive.media_available {
        format_bytes(drive.size)
    } else {
        "vide".into()
    };
    let device = drive.device.as_ref();
    let device = device.map(|device| device.display().to_string());
    let detail: Vec<String> = [Some(drive.kind.label_fr().into()), Some(size), device]
        .into_iter()
        .flatten()
        .collect();
    DriveState {
        id: drive.object.clone(),
        name: clean(&drive.name),
        detail: clean(&detail.join(" · ")),
        ejectable: drive.can_eject(),
        smart: drive.smart,
        health: drive.health.as_ref().map(health_state),
        volumes: volume_states(&drive.volumes),
    }
}

fn health_state(health: &Health) -> HealthState {
    let facts = [
        (
            "Température",
            health.temperature_celsius.map(|t| format!("{t:.0} °C")),
        ),
        ("Usure", health.wear_percent.map(|w| format!("{w} %"))),
        ("Réserve", health.spare_percent.map(|s| format!("{s} %"))),
        ("Écrit", health.bytes_written.map(format_bytes)),
        (
            "En service",
            health.power_on_hours.map(|h| format!("{h} h")),
        ),
        (
            "Arrêts brutaux",
            health.unsafe_shutdowns.map(|n| n.to_string()),
        ),
    ];
    HealthState {
        label: health.status.label_fr(),
        tone: match health.status {
            HealthStatus::Good => "good",
            HealthStatus::Warning => "warning",
            HealthStatus::Failing => "danger",
        },
        facts: facts
            .into_iter()
            .filter_map(|(label, value)| Some(Fact::new(label, value?, "secondary")))
            .collect(),
        warnings: health.warnings.iter().map(|text| clean(text)).collect(),
    }
}

/// Chaque volume, suivi de son contenu déverrouillé.
fn volume_states(volumes: &[Volume]) -> Vec<VolumeState> {
    let mut states = Vec::new();
    for volume in volumes {
        for (depth, volume) in volume.with_contents().enumerate() {
            states.push(volume_state(volume, depth));
        }
    }
    states
}

fn volume_state(volume: &Volume, depth: usize) -> VolumeState {
    let device = volume.device.display().to_string();
    let detail: Vec<&str> = std::iter::once(device.as_str())
        .chain(volume.format.as_deref())
        .collect();
    let (icon, tone) = match &volume.content {
        VolumeContent::Encrypted { unlocked: None } => ("lock", "warning"),
        VolumeContent::Encrypted { .. } => ("unlock", "good"),
        _ => ("drive", "muted"),
    };
    let usage = match &volume.content {
        VolumeContent::Filesystem { usage, .. } => usage.map(usage_state),
        _ => None,
    };
    VolumeState {
        id: volume.object.clone(),
        depth,
        name: clean(&title(volume)),
        detail: clean(&detail.join(" · ")),
        icon,
        tone,
        size: format_bytes(volume.size),
        usage,
        status: clean(&status(volume)),
        critical: !volume.mount_points().is_empty() && volume.is_critical(),
        actions: actions(volume),
    }
}

fn usage_state(usage: Usage) -> UsageState {
    UsageState {
        text: format!(
            "{} sur {}",
            format_bytes(usage.used),
            format_bytes(usage.total)
        ),
        ratio: usage.ratio(),
        tone: match usage.ratio() {
            USAGE_CRITICAL.. => "danger",
            USAGE_WARNING.. => "warning",
            _ => "accent",
        },
    }
}

/// Actions proposées, et les seules acceptées.
fn actions(volume: &Volume) -> Vec<(VolumeAction, &'static str)> {
    match &volume.content {
        VolumeContent::Filesystem { mount_points, .. } if mount_points.is_empty() => {
            vec![(VolumeAction::Mount, "Monter")]
        }
        VolumeContent::Filesystem { .. } => {
            let mut actions = vec![(VolumeAction::Analyze, "Analyser")];
            if !volume.is_critical() {
                actions.push((VolumeAction::Unmount, "Démonter"));
            }
            actions
        }
        VolumeContent::Encrypted { unlocked: None } => {
            vec![(VolumeAction::Unlock, "Déverrouiller")]
        }
        VolumeContent::Encrypted {
            unlocked: Some(content),
        } if !content.with_contents().any(Volume::is_critical) => {
            vec![(VolumeAction::Lock, "Verrouiller")]
        }
        _ => Vec::new(),
    }
}

fn title(volume: &Volume) -> String {
    let unnamed = match &volume.content {
        VolumeContent::Encrypted { .. } => "Volume chiffré",
        VolumeContent::Swap { .. } => "Mémoire d'échange",
        VolumeContent::Filesystem { .. } => "Volume sans nom",
        VolumeContent::Other => "Espace sans système de fichiers",
    };
    volume.label.clone().unwrap_or_else(|| unnamed.into())
}

fn status(volume: &Volume) -> String {
    match &volume.content {
        VolumeContent::Filesystem { mount_points, .. } if mount_points.is_empty() => {
            "Non monté".into()
        }
        VolumeContent::Filesystem { mount_points, .. } => {
            let paths = mount_points.iter().map(|path| path.display().to_string());
            paths.collect::<Vec<_>>().join(", ")
        }
        VolumeContent::Encrypted { unlocked: None } => "Verrouillé".into(),
        VolumeContent::Encrypted { .. } => "Déverrouillé".into(),
        VolumeContent::Swap { active: true } => "Utilisée".into(),
        VolumeContent::Swap { active: false } => "Inactive".into(),
        VolumeContent::Other => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    fn volume(object: &str, content: VolumeContent) -> Volume {
        Volume {
            object: object.into(),
            device: PathBuf::from("/dev").join(object),
            partition: 1,
            label: Some(format!("nom-{object}")),
            uuid: None,
            format: None,
            size: 1,
            read_only: false,
            system: false,
            auto: false,
            content,
        }
    }

    fn mounted(object: &str, path: &str) -> Volume {
        let content = VolumeContent::Filesystem {
            mount_points: vec![path.into()],
            usage: None,
        };
        volume(object, content)
    }

    fn storage(volumes: Vec<Volume>) -> StorageState {
        StorageState {
            drives: Vec::new(),
            other_volumes: volumes,
        }
    }

    const LOCKED: VolumeContent = VolumeContent::Encrypted { unlocked: None };

    #[test]
    fn only_offered_actions_are_accepted() {
        let (tx, _rx) = mpsc::channel();
        let tasks = Tasks::new(tx);
        let mut volumes = Volumes::default();
        volumes.receive(storage(vec![mounted("racine", "/"), volume("a", LOCKED)]));

        let analyzed = volumes.act(&tasks, "racine", VolumeAction::Analyze);
        assert_eq!(analyzed, Some("/".into()));
        volumes.act(&tasks, "racine", VolumeAction::Unmount);
        volumes.act(&tasks, "a", VolumeAction::Mount);
        volumes.act(&tasks, "inconnu", VolumeAction::Mount);
        assert_eq!(volumes.running, None);
    }

    #[test]
    fn the_prompt_shows_a_length_and_ends_with_its_volume() {
        let mut volumes = Volumes::default();
        volumes.unlock_when_ready("nom-a".into());
        assert!(volumes.prompt.is_none(), "disques encore inconnus");
        volumes.receive(storage(vec![volume("a", LOCKED)]));
        volumes.type_secret("s3cr");
        volumes.type_secret("é");
        volumes.erase(false);

        let state = serde_json::to_string(&volumes.state()).unwrap();
        assert!(state.contains(r#""length":4"#), "{state}");
        assert!(!state.contains("s3cr"), "{state}");

        volumes.receive(storage(Vec::new()));
        assert!(volumes.prompt.is_none());
    }

    #[test]
    fn an_unlock_request_on_an_open_volume_is_explained() {
        let mut volumes = Volumes::default();
        volumes.receive(storage(vec![mounted("a", "/run/media/a")]));
        volumes.unlock_when_ready("nom-a".into());
        assert!(volumes.prompt.is_none());
        assert!(matches!(volumes.outcome, Some(Err(_))));
    }
}
