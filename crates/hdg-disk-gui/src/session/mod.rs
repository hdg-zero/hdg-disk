//! Ce que montre la fenêtre, et la seule autorité sur ce qu'elle peut faire.
//!
//! Tout se passe dans un fil, qui reçoit les demandes de la fenêtre et les résultats des travaux.
//! L'état est envoyé par sujets : le cadre, puis la seule vue affichée, et seulement s'il change.

mod cleanup;
mod growth;
mod live;
mod programs;
mod sources;
mod tree;
mod volumes;

use std::collections::HashMap;
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use hdg_disk_core::{NodeId, ScanOptions, ScanProgress, ScanTree, format_bytes, home_dir, scan};
use hdg_disk_helper::{HelperClient, load_observed_creators};
use hdg_disk_index::{
    GrowthSummary, IndexPaths, load_attribution_cache, load_pacman_db_smart, load_snapshot,
};
use hdg_disk_sources::{
    ActionLog, AttributionReport, CleanupActionId, CleanupRequest, PacmanDb, SourceFinding,
    analyze_tree, list_catalog,
};
use hdg_disk_volumes::StorageState;
use serde::Serialize;

use crate::launch::Start;
use crate::protocol::{Notice, Place, Request, View};
use crate::secret::Line;
use crate::text::{clean, clean_lines, local_time, percent};
use cleanup::{Cleanup, Completed, Outcome, Simulated};
use growth::Growth;
use live::{Fanotify, Live, Sample};
use programs::Programs;
use sources::Sources;
use tree::Explorer;
use volumes::Volumes;

const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);
const LOG_LENGTH: usize = 30;
/// Au-delà, une liste ne tiendrait sur aucun écran.
const MAX_ROWS: usize = 200;

/// Demande de la fenêtre ou résultat d'un travail ; `None` si le travail s'est arrêté net.
pub enum Event {
    Line(Line),
    /// La fenêtre n'est plus là.
    Closed,
    Cached(Option<Cached>),
    Scanned(Option<Result<Scanned, String>>),
    /// Historique lu pour le scan de ce numéro.
    History(u64, Option<Growth>),
    /// Comparaison de ces deux scans.
    Compared((u64, u64), Option<Result<GrowthSummary, String>>),
    Helper(Option<bool>),
    Simulated(u64, Option<Simulated>),
    Executed(Option<Vec<Outcome>>),
    Sampled(Option<Sample>),
    Fanotify(Option<Fanotify>),
    Storage(StorageState),
    WatchEnded(String),
    VolumeDone(Option<Result<String, String>>),
}

/// Travaux exécutés hors du fil principal, qui en reçoit le résultat.
pub struct Tasks(Sender<Event>);

impl Tasks {
    pub fn new(sender: Sender<Event>) -> Self {
        Self(sender)
    }

    pub fn sender(&self) -> Sender<Event> {
        self.0.clone()
    }

    pub fn run<T: 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
        done: impl FnOnce(Option<T>) -> Event + Send + 'static,
    ) {
        let sender = self.sender();
        std::thread::spawn(move || {
            let result = catch_unwind(AssertUnwindSafe(work)).ok();
            let _ = sender.send(done(result));
        });
    }
}

/// Une mesure et sa couleur.
#[derive(Serialize)]
pub struct Fact {
    pub label: &'static str,
    pub value: String,
    pub tone: &'static str,
}

impl Fact {
    pub fn new(label: &'static str, value: impl Into<String>, tone: &'static str) -> Self {
        Self {
            label,
            value: value.into(),
            tone,
        }
    }
}

/// Part d'un total, dont la légende sert de filtre.
#[derive(Serialize)]
pub struct Share {
    id: &'static str,
    label: &'static str,
    tone: &'static str,
    ratio: f64,
    size: String,
}

/// Identifiant, libellé, couleur et taille.
type Sized = (&'static str, &'static str, &'static str, u64);

pub fn shares(sizes: &[Sized], total: u64) -> Vec<Share> {
    let share = |&(id, label, tone, bytes): &Sized| Share {
        id,
        label,
        tone,
        ratio: percent(bytes, total) / 100.0,
        size: format_bytes(bytes),
    };
    sizes.iter().map(share).collect()
}

/// Ce qui grossit attire l'œil ; ce qui diminue rassure.
pub fn growth_tone(delta: i64) -> &'static str {
    match delta {
        1.. => "warning",
        0 => "secondary",
        _ => "good",
    }
}

/// Lignes visibles d'une longue liste.
pub struct Window {
    pub first: usize,
    count: usize,
}

impl Default for Window {
    fn default() -> Self {
        Self {
            first: 0,
            count: 60,
        }
    }
}

impl Window {
    pub fn set(&mut self, first: usize, count: usize) {
        self.first = first;
        self.count = count.min(MAX_ROWS);
    }

    pub fn range(&self, len: usize) -> Range<usize> {
        let first = self.first.min(len.saturating_sub(1));
        first..first.saturating_add(self.count).min(len)
    }
}

/// Dernier scan enregistré d'un dossier.
pub struct Cached {
    tree: Option<ScanTree>,
    report: Option<AttributionReport>,
    growth: Growth,
}

pub struct Scanned {
    tree: ScanTree,
    findings: Vec<SourceFinding>,
    report: AttributionReport,
    pacman: Arc<PacmanDb>,
    /// Le résultat est affiché même s'il n'a pas pu être enregistré.
    save_error: Option<String>,
}

pub struct Session {
    tasks: Tasks,
    index_paths: IndexPaths,
    view: View,
    /// Faux si la fenêtre n'est pas à l'écran.
    seen: bool,

    root: PathBuf,
    /// Numéro du scan affiché ; 0 tant qu'il n'y en a pas eu depuis l'ouverture.
    serial: u64,
    progress: Option<Arc<ScanProgress>>,
    /// Un autre dossier a été demandé pendant un scan : il est lancé à la fin de celui-ci.
    scan_queued: bool,
    tree: Option<ScanTree>,
    pacman: Arc<PacmanDb>,

    error: Option<String>,
    cleaned: Option<String>,
    helper: bool,
    log: Option<Vec<LogEntry>>,
    plans: u64,
    cleanup: Option<Cleanup>,

    sources: Sources,
    programs: Programs,
    explorer: Explorer,
    growth: Growth,
    live: Live,
    volumes: Volumes,

    outbox: Outbox,
}

#[derive(Serialize)]
struct Frame {
    version: &'static str,
    view: View,
    folder: String,
    progress: Option<String>,
    total: Option<String>,
    counts: Counts,
    error: Option<String>,
    cleaned: Option<String>,
    helper: bool,
    /// Une suppression est en cours : la fenêtre attend sa fin pour se fermer.
    busy: bool,
}

#[derive(Serialize)]
struct Counts {
    sources: Option<usize>,
    programs: Option<usize>,
    volumes: Option<usize>,
}

#[derive(Serialize)]
struct LogEntry {
    title: String,
    date: String,
    command: String,
    result: String,
    success: bool,
}

/// Lignes à envoyer à la fenêtre.
#[derive(Default)]
struct Outbox {
    lines: Vec<String>,
    /// Dernier état envoyé de chaque sujet.
    sent: HashMap<&'static str, String>,
}

impl Outbox {
    fn add<T: Serialize>(&mut self, topic: &'static str, state: &T) {
        #[derive(Serialize)]
        struct News<'a, T> {
            topic: &'static str,
            state: &'a T,
        }
        let line = match serde_json::to_string(&News { topic, state }) {
            Ok(line) => line,
            Err(err) => return tracing::error!("état illisible ({topic}) : {err}"),
        };
        if self.sent.get(topic) != Some(&line) {
            self.sent.insert(topic, line.clone());
            self.lines.push(line);
        }
    }
}

impl Session {
    pub fn new(tasks: Tasks, index_paths: IndexPaths, start: Start) -> Self {
        let mut session = Self {
            tasks,
            index_paths,
            view: View::default(),
            seen: true,
            root: home_dir(),
            serial: 0,
            progress: None,
            scan_queued: false,
            tree: None,
            pacman: Arc::default(),
            error: None,
            cleaned: None,
            helper: false,
            log: None,
            plans: 0,
            cleanup: None,
            sources: Sources::default(),
            programs: Programs::default(),
            explorer: Explorer::default(),
            growth: Growth::default(),
            live: Live::default(),
            volumes: Volumes::default(),
            outbox: Outbox::default(),
        };
        if let Start::Scan(path) = &start {
            session.root.clone_from(path);
        }
        session.load_cached();
        session.probe_helper();
        match start {
            // Une ouverture simple analyse le dossier personnel.
            Start::Show => session.scan(),
            start => session.start(start),
        }
        session
    }

    /// Demande d'un lancement, le premier ou un suivant.
    fn start(&mut self, start: Start) {
        match start {
            Start::Show => {}
            Start::Scan(path) => {
                self.root = path;
                self.scan();
            }
            Start::Unlock(volume) => {
                self.show(View::Volumes);
                self.volumes.unlock_when_ready(volume);
            }
        }
    }

    pub fn is_executing(&self) -> bool {
        self.cleanup.as_ref().is_some_and(Cleanup::is_executing)
    }

    /// Prochain réveil nécessaire sans événement. `None` au repos.
    pub fn deadline(&self) -> Option<Instant> {
        let progress = self.progress.as_ref();
        let progress = progress.map(|_| Instant::now() + PROGRESS_INTERVAL);
        progress.into_iter().chain(self.live.deadline()).min()
    }

    // --- Demandes

    pub fn on_request(&mut self, request: Request) {
        match request {
            Request::Show { view } => self.show(view),
            Request::Seen { on } => {
                self.seen = on;
                self.show(self.view);
            }
            Request::Scan { path } => {
                // Un chemin affiché n'est pas forcément fidèle : seul un autre texte le remplace.
                if let Some(path) = path
                    && path != self.folder()
                {
                    self.root = path.trim().into();
                }
                self.scan();
            }
            Request::ScanPlace { place } => {
                self.root = match place {
                    Place::Home => home_dir(),
                    Place::System => "/".into(),
                };
                self.scan();
            }
            Request::StopScan => {
                self.scan_queued = false;
                if let Some(progress) = &self.progress {
                    progress.cancel();
                }
            }
            Request::Launch { start } => match Start::decode(&start) {
                Some(start) => self.start(start),
                None => tracing::warn!("lancement illisible"),
            },
            Request::Dismiss { notice } => match notice {
                Notice::Error => self.error = None,
                Notice::Cleanup => self.cleaned = None,
                Notice::Volumes => self.volumes.dismiss(),
            },
            Request::ProbeHelper => self.probe_helper(),
            Request::Journal { on } => self.log = on.then(read_log),
            Request::Rows { first, count } => match self.view {
                View::Programs => self.programs.window.set(first, count),
                View::Tree => self.explorer.window.set(first, count),
                _ => {}
            },
            Request::Filter { text } => match self.view {
                View::Sources => self.sources.filter = text,
                View::Programs => self.programs.set_filter(text),
                _ => {}
            },

            Request::Category { id } => self.sources.category = id,
            Request::Expand { source } => self.sources.toggle(source),
            Request::CleanSource { source } => {
                let requests = self.sources.requests(&source, None);
                self.simulate(requests);
            }
            Request::CleanItem { source, item, scan } if scan == self.serial => {
                let requests = self.sources.requests(&source, Some(item));
                self.simulate(requests);
            }

            Request::Layer { id } => self.programs.set_layer(id),
            Request::Select { row, scan } if scan == self.serial => self.programs.select(row),
            Request::Alias { folder, program } => self.programs.save_alias(&folder, &program),

            Request::Canvas { width, height } => {
                self.explorer.resize(self.tree.as_ref(), width, height);
            }
            Request::Enter { node, scan } if scan == self.serial => {
                if let Some(tree) = &self.tree {
                    self.explorer.open(tree, NodeId(node));
                }
            }
            Request::Up => {
                if let Some(tree) = &self.tree {
                    self.explorer.open_parent(tree);
                }
            }
            Request::Point { node, scan } if scan == self.serial => {
                self.explorer.point(node.map(NodeId));
            }
            Request::Mark { node, scan } if scan == self.serial => {
                if let Some(tree) = &self.tree {
                    self.explorer.toggle_mark(tree, NodeId(node));
                }
            }
            Request::ClearMarks => self.explorer.marks.clear(),
            Request::TrashMarks {} => {
                let marks = self.explorer.marks.top_level().into_iter();
                let requests = marks.map(|(path, _)| CleanupRequest {
                    action_id: CleanupActionId::MoveToTrash.as_str().into(),
                    path: Some(path.into()),
                    ..Default::default()
                });
                let requests = requests.collect();
                self.simulate(requests);
            }
            // Numéro périmé : le nœud ou le rang désigne maintenant autre chose.
            Request::CleanItem { .. }
            | Request::Select { .. }
            | Request::Enter { .. }
            | Request::Point { .. }
            | Request::Mark { .. } => {}

            Request::Compare { old, new } => {
                if self.growth.choose(old, new) {
                    let paths = self.index_paths.clone();
                    let compare =
                        move || growth::compare(&paths, old, new).map_err(|err| format!("{err:#}"));
                    self.tasks
                        .run(compare, move |result| Event::Compared((old, new), result));
                }
            }
            Request::Events { on } => self.live.show_events(on),

            Request::Volume { id, action } => {
                if let Some(path) = self.volumes.act(&self.tasks, &id, action) {
                    self.root = path;
                    self.show(View::Tree);
                    self.scan();
                }
            }
            Request::Drive { id, action } => self.volumes.act_on_drive(&self.tasks, &id, action),
            Request::Erase { all } => self.volumes.erase(all),
            Request::SubmitSecret => self.volumes.submit_secret(&self.tasks),
            Request::CancelUnlock => self.volumes.cancel_unlock(),
            Request::RetryVolumes => self.volumes.retry(&self.tasks),

            Request::Execute { plan } => {
                if let Some(cleanup) = &mut self.cleanup {
                    cleanup.execute(&self.tasks, plan);
                }
            }
            Request::Permanent { on } => {
                let plan = self.next_plan();
                if let Some(cleanup) = &mut self.cleanup {
                    cleanup.set_permanent(&self.tasks, plan, on);
                }
            }
            Request::CancelCleanup => {
                if !self.is_executing() {
                    self.cleanup = None;
                }
            }
        }
    }

    pub fn type_secret(&mut self, text: &str) {
        self.volumes.type_secret(text);
    }

    fn show(&mut self, view: View) {
        self.view = view;
        self.live.display(self.seen && view == View::Live);
        if view == View::Volumes {
            self.volumes.start_watching(&self.tasks);
        } else {
            self.volumes.cancel_unlock();
        }
    }

    fn folder(&self) -> String {
        clean(&self.root.to_string_lossy())
    }

    fn next_plan(&mut self) -> u64 {
        self.plans += 1;
        self.plans
    }

    /// Ouvre la fenêtre de nettoyage : rien ne s'exécute avant sa confirmation.
    fn simulate(&mut self, requests: Vec<CleanupRequest>) {
        if requests.is_empty() || self.is_executing() {
            return;
        }
        let plan = self.next_plan();
        self.cleanup = Some(Cleanup::new(
            &self.tasks,
            plan,
            requests,
            Arc::clone(&self.pacman),
            self.index_paths.clone(),
        ));
    }

    fn probe_helper(&self) {
        self.tasks
            .run(HelperClient::is_system_available, Event::Helper);
    }

    /// Lit le dernier scan enregistré, affiché en attendant le nouveau.
    fn load_cached(&self) {
        let root = self.root.clone();
        let paths = self.index_paths.clone();
        let load = move || {
            let root = std::fs::canonicalize(&root).unwrap_or(root);
            Cached {
                tree: load_snapshot(&paths.snapshot_path_for(&root)).ok(),
                report: load_attribution_cache(&paths.attribution_path_for(&root)).ok(),
                growth: Growth::load(&paths, &root),
            }
        };
        self.tasks.run(load, Event::Cached);
    }

    /// Analyse le dossier affiché, après le scan en cours s'il y en a un, qui est alors annulé.
    fn scan(&mut self) {
        if let Some(progress) = &self.progress {
            progress.cancel();
            self.scan_queued = true;
            return;
        }
        let progress = Arc::new(ScanProgress::default());
        self.progress = Some(Arc::clone(&progress));
        let options = ScanOptions::new(self.root.clone());
        let paths = self.index_paths.clone();
        self.tasks.run(
            move || run_scan(&options, &progress, &paths),
            Event::Scanned,
        );
    }

    // --- Résultats des travaux

    pub fn on_event(&mut self, event: Event) {
        match event {
            Event::Line(_) | Event::Closed => {}
            Event::Cached(cached) => {
                // Le scan a été plus rapide : il est plus récent.
                if let Some(cached) = cached
                    && self.serial == 0
                {
                    self.show_growth(cached.growth);
                    self.programs.replace(cached.report);
                    if let Some(tree) = cached.tree {
                        self.explorer.replace_tree(&tree);
                        self.tree = Some(tree);
                    }
                }
            }
            Event::Scanned(result) => self.receive_scan(result),
            Event::History(scan, growth) => {
                if scan == self.serial {
                    self.show_growth(growth.unwrap_or_default());
                }
            }
            Event::Compared(scans, Some(Ok(summary))) => self.growth.receive(scans, summary),
            Event::Compared(_, Some(Err(err))) => self.error = Some(err),
            Event::Compared(_, None) => self.error = Some("comparaison interrompue".into()),
            Event::Helper(available) => self.helper = available.unwrap_or(false),
            Event::Simulated(plan, result) => {
                if let Some(cleanup) = &mut self.cleanup {
                    cleanup.receive_simulation(plan, result);
                }
            }
            Event::Executed(outcomes) => {
                let Some(cleanup) = &mut self.cleanup else {
                    return;
                };
                let completed = cleanup.settle(outcomes);
                if !cleanup.has_failed() {
                    self.cleanup = None;
                }
                if self.log.is_some() {
                    self.log = Some(read_log());
                }
                self.apply_cleanups(&completed);
            }
            Event::Sampled(sample) => self.live.receive_sample(sample),
            Event::Fanotify(status) => self.live.receive_fanotify(status),
            Event::Storage(storage) => self.volumes.receive(storage),
            Event::WatchEnded(err) => self.volumes.watch_ended(err),
            Event::VolumeDone(outcome) => self.volumes.finish(outcome),
        }
    }

    pub fn on_tick(&mut self) {
        self.live.refresh(&self.tasks);
    }

    fn receive_scan(&mut self, result: Option<Result<Scanned, String>>) {
        let progress = self.progress.take();
        let was_cancelled = progress.is_some_and(|progress| progress.is_cancelled());
        match result {
            Some(Ok(done)) => self.show_scan(done),
            // Les résultats précédents restent affichés.
            Some(Err(_)) if was_cancelled => {}
            Some(Err(err)) => self.error = Some(err),
            None => self.error = Some("le scan s'est arrêté de façon inattendue".into()),
        }
        if std::mem::take(&mut self.scan_queued) {
            self.scan();
        }
    }

    fn show_scan(&mut self, done: Scanned) {
        self.serial += 1;
        self.explorer.replace_tree(&done.tree);
        self.sources.replace(done.findings);
        self.programs.replace(Some(done.report));
        self.pacman = done.pacman;
        self.error = done.save_error;

        let root = done.tree.root_path.clone();
        let paths = self.index_paths.clone();
        let scan = self.serial;
        self.tasks.run(
            move || Growth::load(&paths, &root),
            move |growth| Event::History(scan, growth),
        );
        self.tree = Some(done.tree);
    }

    fn show_growth(&mut self, growth: Growth) {
        self.programs.growth = growth.by_owner();
        self.growth = growth;
    }

    /// Répercute des nettoyages réussis sur les vues, sans attendre un nouveau scan.
    fn apply_cleanups(&mut self, completed: &[Completed]) {
        let Some((_, last)) = completed.last() else {
            return;
        };
        for (request, result) in completed {
            match &request.path {
                Some(path) if removes_target(&request.action_id) => self.forget_path(path),
                // Compactage : l'original reste en place et le gain n'est connu qu'au prochain scan.
                Some(_) => {}
                None => {
                    let freed = result.bytes_freed.unwrap_or_default();
                    self.sources.reduce(&request.action_id, freed);
                }
            }
        }

        let mut message = match completed.len() {
            1 => last.message.clone(),
            count => format!("{count} éléments traités"),
        };
        let freed: Option<u64> = completed.iter().map(|(_, result)| result.bytes_freed).sum();
        if let Some(bytes) = freed {
            message = format!("{message}, {} libérés", format_bytes(bytes));
        }
        let mut warnings = completed.iter().map(|(_, result)| &result.audit_warning);
        if let Some(warning) = warnings.find_map(Option::as_ref) {
            message = format!("{message}\n{warning}");
        }
        self.cleaned = Some(message);
        self.probe_helper();
    }

    fn forget_path(&mut self, target: &Path) {
        self.explorer.marks.remove_tree(target);
        self.sources.forget_path(target);
    }

    // --- État envoyé à la fenêtre

    /// Lignes à envoyer : le cadre, puis la vue affichée, s'ils ont changé.
    pub fn news(&mut self) -> Vec<String> {
        let mut outbox = std::mem::take(&mut self.outbox);
        outbox.add("frame", &self.frame());
        outbox.add("cleanup", &self.cleanup.as_ref().map(Cleanup::state));
        outbox.add("log", &self.log);
        let scan = self.serial;
        match self.view {
            View::Sources => outbox.add("sources", &self.sources.state(scan)),
            View::Programs => outbox.add("programs", &self.programs.state(scan)),
            View::Tree => {
                let tree = self.tree.as_ref();
                let state = tree.map(|tree| self.explorer.state(tree, scan));
                outbox.add("tree", &state);
                // Des milliers de rectangles : décrits seulement quand ils changent.
                if std::mem::take(&mut self.explorer.redraw) {
                    outbox.add("map", &tree.map(|tree| self.explorer.map(tree, scan)));
                }
                let report = self.programs.report.as_ref();
                let owners = report.map_or(&[][..], |report| &report.owner_names);
                let pointed = tree.and_then(|tree| self.explorer.pointed(tree, owners));
                outbox.add("pointed", &pointed);
            }
            View::Growth => outbox.add("growth", &self.growth.state()),
            View::Live => outbox.add("live", &self.live.state()),
            View::Volumes => outbox.add("volumes", &self.volumes.state()),
        }
        self.outbox = outbox;
        std::mem::take(&mut self.outbox.lines)
    }

    fn frame(&self) -> Frame {
        let tree = self.tree.as_ref();
        let root = tree.and_then(|tree| tree.get(NodeId::ROOT));
        let sources = self.sources.findings.len();
        Frame {
            version: env!("CARGO_PKG_VERSION"),
            view: self.view,
            folder: self.folder(),
            progress: self.progress.as_ref().map(|progress| {
                let files = progress.files_scanned.load(Ordering::Relaxed);
                let bytes = progress.allocated_bytes.load(Ordering::Relaxed);
                format!("{files} fichiers, {}", format_bytes(bytes))
            }),
            total: root.map(|root| format_bytes(root.allocated_bytes)),
            counts: Counts {
                sources: (sources > 0).then_some(sources),
                programs: self.programs.report.as_ref().map(|r| r.programs.len()),
                volumes: self.volumes.drive_count(),
            },
            error: self.error.as_deref().map(clean_lines),
            cleaned: self.cleaned.as_deref().map(clean_lines),
            helper: self.helper,
            busy: self.is_executing(),
        }
    }
}

/// Scanne, analyse et enregistre. Un scan annulé rend une erreur et n'enregistre rien.
fn run_scan(
    options: &ScanOptions,
    progress: &Arc<ScanProgress>,
    paths: &IndexPaths,
) -> Result<Scanned, String> {
    let mut tree = scan(options, Some(progress)).map_err(|err| format!("{err:#}"))?;
    let pacman = Arc::new(load_pacman_db_smart(paths));
    let (findings, report) = analyze_tree(&mut tree, &pacman, &load_observed_creators());
    if progress.is_cancelled() {
        return Err("scan interrompu".into());
    }
    let saved = {
        let _guard = growth::lock_history();
        paths.save_scan(&tree, &report)
    };
    Ok(Scanned {
        tree,
        findings,
        report,
        pacman,
        save_error: saved
            .err()
            .map(|err| format!("Scan non enregistré : {err:#}")),
    })
}

fn removes_target(action_id: &str) -> bool {
    CleanupActionId::parse(action_id).is_some_and(CleanupActionId::removes_target)
}

fn read_log() -> Vec<LogEntry> {
    let catalog = list_catalog();
    let title = |id: &str| {
        let spec = catalog.iter().find(|spec| spec.id_str == id);
        spec.map_or_else(|| clean(id), |spec| spec.title.clone())
    };
    let entries = ActionLog::default_user().read_recent(LOG_LENGTH);
    entries
        .into_iter()
        .map(|entry| LogEntry {
            title: title(&entry.action_id),
            date: entry
                .timestamp
                .parse::<jiff::Timestamp>()
                .map_or_else(|_| clean(&entry.timestamp), |t| local_time(t.as_second())),
            command: clean_lines(&entry.command),
            result: match entry.bytes_freed {
                Some(bytes) => {
                    let message = clean_lines(&entry.message);
                    format!("{message}, {} libérés", format_bytes(bytes))
                }
                None => clean_lines(&entry.message),
            },
            success: entry.success,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{self, Receiver};

    use hdg_disk_core::FileKind;

    use super::*;

    /// Session hors du dossier personnel, dont le premier scan est attendu par `scanned`.
    fn session(root: &Path) -> (Session, Receiver<Event>) {
        let (tx, rx) = mpsc::channel();
        let index = IndexPaths::from_base(root.join("index"));
        let start = Start::Scan(root.join("données"));
        (Session::new(Tasks::new(tx), index, start), rx)
    }

    fn scanned(session: &mut Session, rx: &Receiver<Event>) {
        loop {
            let event = rx.recv_timeout(Duration::from_secs(20)).unwrap();
            let is_scan = matches!(event, Event::Scanned(_));
            session.on_event(event);
            if is_scan && session.progress.is_none() {
                return;
            }
        }
    }

    fn ask(session: &mut Session, line: &str) {
        session.on_request(serde_json::from_str(line).unwrap());
    }

    fn state(session: &mut Session, topic: &str) -> Option<serde_json::Value> {
        let lines = session.news();
        let mut states = lines.iter().map(|line| serde_json::from_str(line).unwrap());
        states
            .find(|state: &serde_json::Value| state["topic"] == topic)
            .map(|mut state| state["state"].take())
    }

    fn folder() -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("données");
        std::fs::create_dir_all(data.join("grand")).unwrap();
        std::fs::write(data.join("grand/a"), vec![1; 200_000]).unwrap();
        std::fs::write(data.join("petit"), vec![1; 5000]).unwrap();
        tmp
    }

    #[test]
    fn a_stale_node_number_is_ignored() {
        let tmp = folder();
        let (mut session, rx) = session(tmp.path());
        scanned(&mut session, &rx);
        ask(&mut session, r#"{"method":"show","view":"tree"}"#);
        let tree = state(&mut session, "tree").unwrap();
        assert_eq!(tree["scan"], 1);
        assert_eq!(tree["rows"][0]["name"], "grand");
        let node = tree["rows"][0]["node"].as_u64().unwrap();

        ask(
            &mut session,
            &format!(r#"{{"method":"mark","node":{node},"scan":0}}"#),
        );
        assert!(session.explorer.marks.top_level().is_empty());
        ask(&mut session, r#"{"method":"trash-marks"}"#);
        assert!(session.cleanup.is_none(), "rien n'est marqué");
        ask(
            &mut session,
            &format!(r#"{{"method":"mark","node":{node},"scan":1}}"#),
        );
        assert!(!session.explorer.marks.top_level().is_empty());

        ask(&mut session, r#"{"method":"trash-marks"}"#);
        let cleanup = state(&mut session, "cleanup").unwrap();
        assert_eq!(cleanup["phase"], "simulating");
        ask(&mut session, r#"{"method":"execute","plan":1}"#);
        assert!(!session.is_executing(), "rien sans simulation affichée");
        assert!(tmp.path().join("données/grand/a").exists());
    }

    #[test]
    fn an_unchanged_state_is_not_sent_again() {
        let tmp = folder();
        let (mut session, rx) = session(tmp.path());
        scanned(&mut session, &rx);
        ask(
            &mut session,
            r#"{"method":"canvas","width":800,"height":600}"#,
        );
        ask(&mut session, r#"{"method":"show","view":"tree"}"#);
        assert!(state(&mut session, "map").is_some());
        assert!(session.news().is_empty());

        ask(&mut session, r#"{"method":"point","node":1,"scan":1}"#);
        let lines = session.news();
        assert_eq!(lines.len(), 1, "le détail seul : {lines:?}");
        assert!(lines[0].starts_with(r#"{"topic":"pointed""#));
    }

    #[test]
    fn a_folder_asked_during_a_scan_replaces_it() {
        let tmp = folder();
        std::fs::create_dir(tmp.path().join("autre")).unwrap();
        let (mut session, rx) = session(tmp.path());
        let other = tmp.path().join("autre");
        let request = serde_json::json!({"method": "scan", "path": other});
        ask(&mut session, &request.to_string());
        assert!(session.scan_queued);
        scanned(&mut session, &rx);
        assert_eq!(session.tree.unwrap().root_path, other);
        assert_eq!(session.error, None);
    }

    #[test]
    fn a_name_that_cannot_be_displayed_is_still_scanned() {
        use std::os::unix::ffi::OsStrExt;
        let tmp = tempfile::tempdir().unwrap();
        let name = std::ffi::OsStr::from_bytes(b"illisible-\xff");
        std::fs::create_dir(tmp.path().join(name)).unwrap();
        let (mut session, rx) = session(tmp.path());
        session.root = tmp.path().join(name);
        let request = serde_json::json!({"method": "scan", "path": session.folder()});
        ask(&mut session, &request.to_string());
        scanned(&mut session, &rx);
        assert_eq!(session.tree.unwrap().root_path, tmp.path().join(name));
    }

    #[test]
    fn a_cached_scan_never_replaces_a_fresh_one() {
        let tmp = folder();
        let (mut session, rx) = session(tmp.path());
        scanned(&mut session, &rx);
        let mut old = ScanTree::new("/ancien".into());
        let root = old.add_root(0, 0, 0);
        old.add_child(root, b"vieux", FileKind::File, 1, 1, 0);
        session.on_event(Event::Cached(Some(Cached {
            tree: Some(old),
            report: None,
            growth: Growth::default(),
        })));
        assert_eq!(session.tree.unwrap().root_path, tmp.path().join("données"));
    }

    #[test]
    fn leaving_the_view_erases_the_secret() {
        let tmp = folder();
        let (mut session, _rx) = session(tmp.path());
        let volume = hdg_disk_volumes::Volume {
            object: "/v".into(),
            device: "/dev/v".into(),
            partition: 0,
            label: None,
            uuid: None,
            format: None,
            size: 0,
            read_only: false,
            system: false,
            auto: false,
            content: hdg_disk_volumes::VolumeContent::Encrypted { unlocked: None },
        };
        session.view = View::Volumes;
        session.volumes.receive(StorageState {
            drives: Vec::new(),
            other_volumes: vec![volume],
        });
        ask(
            &mut session,
            r#"{"method":"volume","id":"/v","action":"unlock"}"#,
        );
        session.type_secret("abc");
        let prompt = |session: &mut Session| state(session, "volumes").unwrap()["prompt"].take();
        assert_eq!(prompt(&mut session)["length"], 3);

        ask(&mut session, r#"{"method":"show","view":"sources"}"#);
        ask(&mut session, r#"{"method":"show","view":"volumes"}"#);
        assert!(prompt(&mut session).is_null());
    }
}
