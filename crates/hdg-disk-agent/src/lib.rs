//! Agent de session : monte les disques amovibles dès leur branchement et en prévient l'utilisateur.
//!
//! Il tourne en utilisateur et ne fait que demander à UDisks2, comme un gestionnaire de fichiers.
//! Tout arrive par un seul canal : sans événement, aucun fil ne se réveille.

mod launch;
mod lock;
mod notifications;
mod policy;
mod settings;
mod text;

use std::collections::BTreeMap;
use std::ops::ControlFlow;
use std::sync::Arc;
use std::sync::mpsc::{self, Sender};

use anyhow::{Context, Result, anyhow};
use hdg_disk_volumes::{Client, Detail, Update, Usage, Volume, VolumeContent, watch};
use zbus::Connection;
use zbus::connection::Builder;

pub use launch::{Launch, gui_program};
pub use lock::LockMonitor;
pub use settings::Settings;

use notifications::Notifications;
use policy::{AttachmentId, Decision, Memory};
use text::{Action, Mounted, Report};

/// Ce dont l'agent a besoin de son environnement.
pub struct Environment {
    pub client: Client,
    /// Bus de session, absent si les notifications sont coupées.
    pub session: Option<Connection>,
    /// Absent, la session est tenue pour déverrouillée.
    pub lock: Option<LockMonitor>,
    pub launch: Box<dyn Fn(Launch) -> Result<()>>,
}

impl Environment {
    /// Environnement de la session en cours.
    pub fn of_session(settings: &Settings) -> Result<Self> {
        let session = settings
            .notifications
            .then(|| {
                zbus::block_on(async {
                    Builder::session()
                        .method_timeout(notifications::TIMEOUT)
                        .build()
                        .await
                })
                .context("connexion au bus de session impossible")
            })
            .transpose()?;
        let lock = LockMonitor::connect()
            .inspect_err(|err| {
                tracing::warn!(
                    "verrouillage non suivi, les disques seront montés même écran verrouillé : {err:#}"
                );
            })
            .ok();
        Ok(Self {
            client: Client::connect()?,
            session,
            lock,
            launch: Box::new(launch::spawn),
        })
    }
}

enum Event {
    Storage(Result<Update>),
    Locked(bool),
    /// Une source d'événements s'est tarie : l'agent ne peut plus faire son travail.
    Lost(anyhow::Error),
    Mounted {
        attachment: AttachmentId,
        outcomes: Vec<(Volume, Result<Option<Mounted>>)>,
    },
    Ejected {
        attachment: AttachmentId,
        name: String,
        result: Result<()>,
    },
    Notification(notifications::Event),
}

impl From<notifications::Event> for Event {
    fn from(event: notifications::Event) -> Self {
        Self::Notification(event)
    }
}

struct Agent {
    client: Arc<Client>,
    settings: Settings,
    notifications: Option<Notifications>,
    launch: Box<dyn Fn(Launch) -> Result<()>>,
    tx: Sender<Event>,
    memory: Memory,
    reports: BTreeMap<AttachmentId, Report>,
    session_locked: bool,
    /// Dernier état reçu, à réexaminer au déverrouillage de la session.
    last: Option<Update>,
}

/// Fait tourner l'agent. Ne revient que si une connexion est perdue : systemd le relance alors.
pub fn run(settings: Settings, environment: Environment) -> Result<()> {
    let Environment {
        client,
        session,
        lock,
        launch,
    } = environment;
    let client = Arc::new(client);
    let (tx, rx) = mpsc::channel();
    let mut agent = Agent {
        client: client.clone(),
        settings,
        notifications: session
            .map(|conn| Notifications::connect(conn, tx.clone()))
            .transpose()?,
        launch,
        tx: tx.clone(),
        memory: Memory::default(),
        reports: BTreeMap::new(),
        session_locked: lock.as_ref().is_some_and(LockMonitor::is_locked),
        last: None,
    };
    if let Some(lock) = lock {
        follow_lock(lock, tx.clone());
    }
    std::thread::spawn(move || {
        let ended = watch(&client, Detail::Volumes, |update| {
            match tx.send(Event::Storage(update)) {
                Ok(()) => ControlFlow::Continue(()),
                Err(_) => ControlFlow::Break(()),
            }
        });
        if let Err(err) = ended {
            let _ = tx.send(Event::Lost(err));
        }
    });

    for event in rx {
        agent.handle(event)?;
    }
    Ok(())
}

fn follow_lock(mut lock: LockMonitor, tx: Sender<Event>) {
    std::thread::spawn(move || {
        loop {
            let event = lock.wait().map_or_else(Event::Lost, Event::Locked);
            let is_last = matches!(event, Event::Lost(_));
            if tx.send(event).is_err() || is_last {
                break;
            }
        }
    });
}

impl Agent {
    fn handle(&mut self, event: Event) -> Result<()> {
        match event {
            Event::Lost(err) => return Err(err),
            Event::Storage(Ok(update)) => self.examine(update),
            // Le dernier état connu reste valable : le suivant dira ce qui a changé.
            Event::Storage(Err(err)) => tracing::warn!("disques illisibles : {err:#}"),
            Event::Locked(locked) => {
                self.session_locked = locked;
                if let Some(update) = self.last.take() {
                    self.examine(update);
                }
            }
            Event::Mounted {
                attachment,
                outcomes,
            } => self.mounted(attachment, outcomes),
            Event::Ejected {
                attachment,
                name,
                result,
            } => self.ejected(attachment, &name, result),
            Event::Notification(event) => self.notification(event),
        }
        Ok(())
    }

    fn examine(&mut self, update: Update) {
        let decisions = self
            .memory
            .update(&update, self.session_locked, &self.settings);
        for decision in decisions {
            self.apply(decision);
        }
        self.drop_outdated(&update);
        // Un démontage ou un redémarrage ne compte qu'une fois.
        self.last = Some(Update {
            state: update.state,
            ..Update::default()
        });
    }

    fn apply(&mut self, decision: Decision) {
        match decision {
            Decision::Arrived {
                attachment,
                name,
                ejectable,
                mount,
                locked,
                quiet,
            } => {
                let report = self.reports.entry(attachment).or_default();
                report.name = name;
                report.ejectable = ejectable;
                if !quiet {
                    report.locked.extend(locked);
                }
                report.quiet = quiet;
                if mount.is_empty() {
                    self.show_report(attachment);
                } else {
                    // La notification attend les montages, pour tout réunir.
                    self.mount(attachment, mount);
                }
            }
            Decision::Left {
                attachment,
                torn_out,
            } => {
                // Après une éjection réussie, le rapport est déjà oublié et « Vous pouvez retirer »
                // reste affiché.
                if self.reports.remove(&attachment).is_some() {
                    self.close(attachment);
                }
                if let Some(name) = torn_out {
                    tracing::warn!("{name} retiré sans éjection");
                    self.show(attachment, text::torn_out(&name));
                }
            }
        }
    }

    /// Un montage peut durer, le temps de réparer un journal : chaque disque a son fil.
    fn mount(&self, attachment: AttachmentId, volumes: Vec<Volume>) {
        let (client, tx) = (self.client.clone(), self.tx.clone());
        std::thread::spawn(move || {
            let outcomes = volumes
                .into_iter()
                .map(|volume| {
                    let outcome = client.mount_unattended(&volume).map(|path| {
                        path.map(|path| Mounted {
                            object: volume.object.clone(),
                            name: text::volume_name(&volume),
                            usage: Usage::of(&path),
                            path,
                        })
                    });
                    (volume, outcome)
                })
                .collect();
            let _ = tx.send(Event::Mounted {
                attachment,
                outcomes,
            });
        });
    }

    fn mounted(
        &mut self,
        attachment: AttachmentId,
        outcomes: Vec<(Volume, Result<Option<Mounted>>)>,
    ) {
        // Retiré pendant le montage : il n'y a plus rien à en dire.
        let Some(report) = self.reports.get_mut(&attachment) else {
            return;
        };
        for (volume, outcome) in outcomes {
            match outcome {
                Ok(Some(mounted)) if !report.quiet => report.mounted.push(mounted),
                Ok(_) => {}
                Err(err) => {
                    tracing::warn!("{err:#}");
                    report
                        .failed
                        .push((text::volume_name(&volume), text::cause(&err)));
                }
            }
        }
        self.show_report(attachment);
    }

    fn eject(&mut self, attachment: AttachmentId) {
        let Some(object) = self.memory.object(attachment).map(str::to_string) else {
            return;
        };
        let name = self
            .reports
            .get(&attachment)
            .map(|report| report.name.clone())
            .unwrap_or_default();
        let (client, tx) = (self.client.clone(), self.tx.clone());
        std::thread::spawn(move || {
            let result = client.state().and_then(|state| {
                let drive = state
                    .drives
                    .iter()
                    .find(|drive| drive.object == object)
                    .ok_or_else(|| anyhow!("le disque n'est plus là"))?;
                client.eject(drive)
            });
            let _ = tx.send(Event::Ejected {
                attachment,
                name,
                result,
            });
        });
    }

    fn ejected(&mut self, attachment: AttachmentId, name: &str, result: Result<()>) {
        match result {
            Ok(()) => {
                self.reports.remove(&attachment);
                self.show(attachment, text::ejected(name));
            }
            Err(err) => {
                tracing::warn!("{err:#}");
                // Arraché pendant l'éjection : le retrait a déjà été signalé.
                if self.memory.object(attachment).is_some() {
                    self.show(attachment, text::eject_refused(name, &text::cause(&err)));
                }
            }
        }
    }

    fn notification(&mut self, event: notifications::Event) {
        let Some(notifications) = &mut self.notifications else {
            return;
        };
        match event {
            notifications::Event::Closed { id } => notifications.forget(id),
            notifications::Event::Server { running } => notifications.server_changed(running),
            notifications::Event::Invoked { id, key } => {
                if let Some((attachment, action)) = notifications.take_action(id, &key) {
                    self.react(attachment, action);
                }
            }
        }
    }

    fn react(&mut self, attachment: AttachmentId, action: Action) {
        let request = match action {
            Action::Eject => return self.eject(attachment),
            Action::Open(path) => Launch::Folder(path),
            Action::Unlock(device) => Launch::Unlock(device),
        };
        if let Err(err) = (self.launch)(request) {
            tracing::warn!("{err:#}");
            self.show(attachment, text::launch_failed(&text::cause(&err)));
        }
    }

    /// Ferme une notification dont un bouton n'aurait plus de sens : volume démonté ou déverrouillé
    /// ailleurs depuis.
    fn drop_outdated(&mut self, update: &Update) {
        let mut outdated = Vec::new();
        for (attachment, report) in &mut self.reports {
            let before = report.mounted.len() + report.locked.len();
            report
                .mounted
                .retain(|volume| update.mounts.get(&volume.object) != Some(&false));
            report.locked.retain(|locked| {
                update.state.volumes().any(|volume| {
                    volume.object == locked.object
                        && matches!(volume.content, VolumeContent::Encrypted { unlocked: None })
                })
            });
            if report.shown && report.mounted.len() + report.locked.len() < before {
                outdated.push(*attachment);
            }
        }
        for attachment in outdated {
            self.close(attachment);
        }
    }

    fn show_report(&mut self, attachment: AttachmentId) {
        if let Some(report) = self.reports.get(&attachment)
            && !report.is_empty()
        {
            let message = report.message();
            self.show(attachment, message);
            if let Some(report) = self.reports.get_mut(&attachment) {
                report.shown = true;
            }
        }
    }

    fn show(&mut self, attachment: AttachmentId, message: text::Message) {
        if let Some(report) = self.reports.get_mut(&attachment) {
            report.shown = false;
        }
        if let Some(notifications) = &mut self.notifications {
            notifications.show(attachment, message);
        }
    }

    fn close(&mut self, attachment: AttachmentId) {
        if let Some(notifications) = &mut self.notifications {
            notifications.close(attachment);
        }
    }
}
