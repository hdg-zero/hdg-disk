//! Vue En direct : débits, écritures observées et fichiers fantômes.
//!
//! Rien n'est relevé quand la vue n'est pas à l'écran.

use std::time::{Duration, Instant};

use hdg_disk_core::{OpenDeletedReport, format_bytes, format_rate, scan_open_deleted};
use hdg_disk_helper::{FanotifyEventDto, HelperClient};
use hdg_disk_sources::{LiveIoMonitor, LiveIoSnapshot};
use serde::Serialize;

use super::{Event, Fact, Tasks};
use crate::text::{clean, clean_lines};

const INTERVAL: Duration = Duration::from_millis(1500);
const MAX_EVENTS: usize = 100;
const MAX_ROWS: usize = 25;
const ENABLE_FANOTIFY: &str = "sudo sed -i 's/^HDG_DISK_FANOTIFY=.*/HDG_DISK_FANOTIFY=1/' \
     /etc/hdg-disk/helper.conf && sudo systemctl enable hdg-disk-helper && \
     sudo systemctl restart hdg-disk-helper";

pub struct Sample {
    /// Rendu avec le relevé : les débits se calculent par différence avec le précédent.
    monitor: LiveIoMonitor,
    snapshot: LiveIoSnapshot,
    open_deleted: OpenDeletedReport,
}

/// État de la surveillance fanotify, fournie par le helper.
pub struct Fanotify {
    enabled: bool,
    overflow_count: u64,
    events: Result<Vec<FanotifyEventDto>, String>,
}

impl Default for Fanotify {
    fn default() -> Self {
        Self {
            enabled: false,
            overflow_count: 0,
            events: Ok(Vec::new()),
        }
    }
}

#[derive(Default)]
pub struct Live {
    displayed: bool,
    due: Option<Instant>,
    monitor: Option<LiveIoMonitor>,
    snapshot: LiveIoSnapshot,
    open_deleted: OpenDeletedReport,
    sampling: bool,

    asking: bool,
    fanotify_enabled: bool,
    overflow_count: u64,
    fanotify_error: Option<String>,
    /// Vrai si l'utilisateur a demandé le flux, qui passe par une autorisation Polkit.
    show_events: bool,
    events: Vec<FanotifyEventDto>,
    last_seq: u64,
}

#[derive(Serialize)]
pub struct State {
    facts: Vec<Fact>,
    /// Nom, groupe complet, écriture et lecture.
    groups: Vec<(String, String, Rate, Rate)>,
    /// Nom, PID, écriture et cumul.
    processes: Vec<(String, u32, Rate, String)>,
    events: Events,
    /// Processus, PID, fichier et taille.
    ghosts: Vec<(String, u32, String, String)>,
}

/// Débit, et vrai s'il n'est pas nul.
type Rate = (String, bool);

#[derive(Serialize)]
struct Events {
    enabled: bool,
    /// Commande qui active la surveillance.
    command: &'static str,
    shown: bool,
    summary: String,
    error: String,
    /// Programme, précisions et chemin.
    rows: Vec<(String, String, String)>,
}

impl Live {
    /// À appeler à chaque changement de vue ou de visibilité.
    pub fn display(&mut self, displayed: bool) {
        if displayed && !self.displayed {
            self.due = Some(Instant::now());
        } else if !displayed {
            self.due = None;
        }
        self.displayed = displayed;
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.due
    }

    /// Lance le relevé suivant s'il est dû.
    pub fn refresh(&mut self, tasks: &Tasks) {
        let now = Instant::now();
        if self.due.is_none_or(|due| due > now) {
            return;
        }
        self.due = Some(now + INTERVAL);
        if !self.sampling {
            self.sampling = true;
            let mut monitor = self.monitor.take().unwrap_or_default();
            let sample = move || Sample {
                snapshot: monitor.sample(),
                open_deleted: scan_open_deleted(),
                monitor,
            };
            tasks.run(sample, Event::Sampled);
        }
        // Séparé du relevé : la demande d'autorisation peut attendre l'utilisateur.
        if !self.asking {
            self.asking = true;
            let since = self.show_events.then_some(self.last_seq);
            tasks.run(move || read_fanotify(since), Event::Fanotify);
        }
    }

    pub fn receive_sample(&mut self, sample: Option<Sample>) {
        self.sampling = false;
        if let Some(sample) = sample {
            self.monitor = Some(sample.monitor);
            self.snapshot = sample.snapshot;
            self.open_deleted = sample.open_deleted;
        }
    }

    pub fn receive_fanotify(&mut self, status: Option<Fanotify>) {
        self.asking = false;
        let Some(status) = status else { return };
        self.fanotify_enabled = status.enabled;
        self.overflow_count = status.overflow_count;
        match status.events {
            Ok(events) => {
                self.last_seq = events.iter().map(|e| e.seq).fold(self.last_seq, u64::max);
                self.events.extend(events);
                let excess = self.events.len().saturating_sub(MAX_EVENTS);
                self.events.drain(..excess);
            }
            Err(err) => {
                // Sans quoi un refus rouvrirait la demande d'autorisation à chaque relevé.
                self.show_events = false;
                self.fanotify_error = Some(err);
            }
        }
    }

    pub fn show_events(&mut self, on: bool) {
        self.show_events = on;
        self.fanotify_error = None;
        if self.displayed {
            self.due = Some(Instant::now());
        }
    }

    pub fn state(&self) -> State {
        let LiveIoSnapshot { cgroups, procs, .. } = &self.snapshot;
        let ghosts = self.open_deleted.total_allocated_bytes;
        let writing = procs.iter().filter(|p| p.write_bytes_per_sec > 0).count();
        let writes = cgroups.iter().map(|c| c.write_bytes_per_sec).sum();
        let reads = cgroups.iter().map(|c| c.read_bytes_per_sec).sum();
        let rate = |bytes: u64| (format_rate(bytes), bytes > 0);
        State {
            facts: vec![
                Fact::new("Écriture", format_rate(writes), "primary"),
                Fact::new("Lecture", format_rate(reads), "primary"),
                Fact::new("Processus en écriture", writing.to_string(), "primary"),
                Fact::new(
                    "Fichiers fantômes",
                    format_bytes(ghosts),
                    if ghosts > 0 { "warning" } else { "primary" },
                ),
            ],
            groups: cgroups
                .iter()
                .take(MAX_ROWS)
                .map(|group| {
                    (
                        clean(&group.name),
                        clean(&group.raw_cgroup),
                        rate(group.write_bytes_per_sec),
                        rate(group.read_bytes_per_sec),
                    )
                })
                .collect(),
            processes: procs
                .iter()
                .take(MAX_ROWS)
                .map(|process| {
                    (
                        clean(&process.comm),
                        process.pid,
                        rate(process.write_bytes_per_sec),
                        format_bytes(process.write_bytes_total),
                    )
                })
                .collect(),
            events: self.events(),
            ghosts: self
                .open_deleted
                .files
                .iter()
                .take(MAX_ROWS)
                .map(|file| {
                    (
                        clean(&file.comm),
                        file.pid,
                        clean(&file.path),
                        format_bytes(file.allocated_bytes),
                    )
                })
                .collect(),
        }
    }

    fn events(&self) -> Events {
        let mut summary = format!("{} événements", self.events.len());
        if self.overflow_count > 0 {
            summary = format!("{summary}, {} pertes de suivi", self.overflow_count);
        }
        let row = |event: &FanotifyEventDto| {
            (
                clean(&event.comm),
                clean(&format!(
                    "{} (PID {}), {}",
                    event.owner, event.pid, event.kind
                )),
                clean(&event.path),
            )
        };
        let shown = self.fanotify_enabled && self.show_events;
        let count = if shown { MAX_ROWS } else { 0 };
        Events {
            enabled: self.fanotify_enabled,
            command: ENABLE_FANOTIFY,
            shown,
            summary,
            error: self
                .fanotify_error
                .as_deref()
                .map(clean_lines)
                .unwrap_or_default(),
            rows: self.events.iter().rev().take(count).map(row).collect(),
        }
    }
}

/// Interroge le helper ; les événements ne sont lus que si `since` est donné.
fn read_fanotify(since: Option<u64>) -> Fanotify {
    let Ok(client) = HelperClient::connect(false) else {
        return Fanotify::default();
    };
    let (enabled, overflow_count) = client.fanotify_status().unwrap_or_default();
    let events = match since {
        Some(since) if enabled => client
            .recent_fanotify_events(since)
            .map_err(|err| format!("{err:#}")),
        _ => Ok(Vec::new()),
    };
    Fanotify {
        enabled,
        overflow_count,
        events,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    fn event(seq: u64) -> FanotifyEventDto {
        FanotifyEventDto {
            seq,
            timestamp: 0,
            uid: 0,
            pid: 1,
            comm: String::new(),
            owner: String::new(),
            path: String::new(),
            kind: String::new(),
        }
    }

    #[test]
    fn events_are_bounded_and_a_refusal_stops_the_stream() {
        let mut live = Live::default();
        live.show_events(true);
        live.receive_fanotify(Some(Fanotify {
            enabled: true,
            events: Ok((1..=150).map(event).collect()),
            ..Default::default()
        }));
        assert_eq!(live.events.len(), MAX_EVENTS);
        assert_eq!(live.last_seq, 150);
        assert!(live.state().events.shown);

        live.receive_fanotify(Some(Fanotify {
            enabled: true,
            events: Err("refus".into()),
            ..Default::default()
        }));
        assert!(!live.state().events.shown);
        assert_eq!(live.state().events.error, "refus");
    }

    #[test]
    fn nothing_is_sampled_when_the_view_is_hidden() {
        let (tx, _rx) = mpsc::channel();
        let tasks = Tasks::new(tx);
        let mut live = Live::default();
        live.refresh(&tasks);
        assert!(!live.sampling);

        live.display(true);
        live.refresh(&tasks);
        assert!(live.sampling);
        assert!(live.deadline().is_some());

        live.display(false);
        assert_eq!(live.deadline(), None);
    }
}
