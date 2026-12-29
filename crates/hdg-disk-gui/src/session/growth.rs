//! Vue Croissance : comparaison de deux scans et courbe des principaux propriétaires.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

use anyhow::Result;
use hdg_disk_core::{format_bytes, format_signed_bytes};
use hdg_disk_index::{GrowthSummary, HistoryStore, IndexPaths, OwnerSeries, ScanRecord};
use serde::Serialize;

use super::programs::OwnerKey;
use super::{Fact, growth_tone};
use crate::text::{clean, local_time};

/// Courbes affichées, et leurs couleurs.
const SERIES: [&str; 6] = ["accent", "copper", "good", "lilac", "warning", "sky"];
const MAX_ROWS: usize = 40;

/// `redb` n'accepte qu'une ouverture à la fois, et un scan enregistre pendant que la vue lit.
static HISTORY: Mutex<()> = Mutex::new(());

pub fn lock_history() -> MutexGuard<'static, ()> {
    HISTORY.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Historique du dossier affiché.
#[derive(Default)]
pub struct Growth {
    /// Scans du dossier affiché, du plus ancien au plus récent.
    scans: Vec<ScanRecord>,
    compared: Option<(u64, u64)>,
    summary: Option<GrowthSummary>,
    series: Vec<OwnerSeries>,
}

#[derive(Serialize)]
pub struct State {
    /// Du plus récent au plus ancien : numéro et libellé.
    scans: Vec<(u64, String)>,
    old: u64,
    new: u64,
    facts: Vec<Fact>,
    chart: Option<Chart>,
    /// Nom, précision et évolution.
    owners: Vec<Change>,
    folders: Vec<Change>,
}

#[derive(Serialize)]
struct Change {
    name: String,
    hint: String,
    delta: String,
    tone: &'static str,
}

/// Coordonnées entre 0 et 1, l'origine en bas à gauche.
#[derive(Serialize)]
struct Chart {
    /// Graduations, de bas en haut.
    scale: [String; 3],
    /// Abscisse et date de chaque scan.
    dates: Vec<(f64, String)>,
    series: Vec<Series>,
}

#[derive(Serialize)]
struct Series {
    name: String,
    tone: &'static str,
    last: String,
    /// Abscisse, ordonnée et taille.
    points: Vec<(f64, f64, String)>,
}

impl Growth {
    /// Relit l'historique de `root` et compare ses deux derniers scans.
    pub fn load(paths: &IndexPaths, root: &Path) -> Self {
        Self::read(paths, root).unwrap_or_else(|err| {
            tracing::warn!("historique illisible : {err:#}");
            Self::default()
        })
    }

    fn read(paths: &IndexPaths, root: &Path) -> Result<Self> {
        let _guard = lock_history();
        let history = HistoryStore::open(&paths.history_db_path)?;
        let mut growth = Self {
            scans: history.list_scans(Some(root))?,
            series: history.top_owners_timeseries(Some(root), SERIES.len())?,
            ..Self::default()
        };
        if let [.., old, new] = growth.scans.as_slice() {
            let compared = (old.scan_id, new.scan_id);
            growth.compared = Some(compared);
            growth.summary = Some(history.growth_between(compared.0, compared.1)?);
        }
        Ok(growth)
    }

    /// Évolution de chaque propriétaire depuis le scan précédent.
    pub fn by_owner(&self) -> HashMap<OwnerKey, i64> {
        let summary = self.summary.iter();
        summary
            .flat_map(|summary| &summary.owner_diffs)
            .map(|diff| ((diff.layer, diff.owner.clone()), diff.delta_allocated))
            .collect()
    }

    /// Choisit deux scans de la liste ; faux si l'un n'en fait pas partie.
    pub fn choose(&mut self, old: u64, new: u64) -> bool {
        let known = |id| self.scans.iter().any(|scan| scan.scan_id == id);
        if !known(old) || !known(new) {
            return false;
        }
        self.compared = Some((old, new));
        self.summary = None;
        true
    }

    /// Un autre choix fait entre-temps l'emporte.
    pub fn receive(&mut self, compared: (u64, u64), summary: GrowthSummary) {
        if self.compared == Some(compared) {
            self.summary = Some(summary);
        }
    }

    pub fn state(&self) -> Option<State> {
        let (old, new) = self.compared?;
        let total = |id| {
            let scan = self.scans.iter().find(|scan| scan.scan_id == id);
            format_bytes(scan.map_or(0, |scan| scan.total_allocated))
        };
        let mut state = State {
            scans: self
                .scans
                .iter()
                .rev()
                .map(|scan| {
                    let date = local_time(scan.timestamp);
                    let size = format_bytes(scan.total_allocated);
                    (scan.scan_id, format!("{date}   {size}"))
                })
                .collect(),
            old,
            new,
            facts: Vec::new(),
            chart: chart(&self.series),
            owners: Vec::new(),
            folders: Vec::new(),
        };
        if let Some(summary) = &self.summary {
            let delta = summary.dir_diff.total_delta_allocated;
            state.facts = vec![
                Fact::new("Évolution", format_signed_bytes(delta), growth_tone(delta)),
                Fact::new("Avant", total(old), "primary"),
                Fact::new("Après", total(new), "primary"),
            ];
            let owners = summary.owner_diffs.iter();
            state.owners = changes(
                owners.map(|diff| (&*diff.owner, diff.layer.label_fr(), diff.delta_allocated)),
            );
            let folders = summary.dir_diff.entries.iter();
            state.folders =
                changes(folders.map(|diff| (&*diff.path, &*diff.path, diff.delta_allocated)));
        }
        Some(state)
    }
}

pub fn compare(paths: &IndexPaths, old: u64, new: u64) -> Result<GrowthSummary> {
    let _guard = lock_history();
    HistoryStore::open(&paths.history_db_path)?.growth_between(old, new)
}

fn changes<'a>(changes: impl Iterator<Item = (&'a str, &'a str, i64)>) -> Vec<Change> {
    changes
        .filter(|&(.., delta)| delta != 0)
        .take(MAX_ROWS)
        .map(|(name, hint, delta)| Change {
            name: clean(name),
            hint: clean(hint),
            delta: format_signed_bytes(delta),
            tone: growth_tone(delta),
        })
        .collect()
}

fn chart(series: &[OwnerSeries]) -> Option<Chart> {
    let points = || series.iter().flat_map(|(_, points)| points);
    let mut dates: Vec<i64> = points().map(|&(time, _)| time).collect();
    dates.sort_unstable();
    dates.dedup();
    let (start, end) = (*dates.first()?, *dates.last()?);
    if start == end {
        return None;
    }
    let highest = points().map(|&(_, bytes)| bytes).max().unwrap_or(0).max(1);
    let abscissa = |time: i64| (time - start) as f64 / (end - start) as f64;
    Some(Chart {
        scale: [0, highest / 2, highest].map(format_bytes),
        dates: dates
            .iter()
            .map(|&time| (abscissa(time), local_time(time)))
            .collect(),
        series: series
            .iter()
            .zip(SERIES.iter().cycle())
            .map(|((name, points), &tone)| Series {
                name: clean(name),
                tone,
                last: format_bytes(points.last().map_or(0, |&(_, bytes)| bytes)),
                points: points
                    .iter()
                    .map(|&(time, bytes)| {
                        let height = bytes as f64 / highest as f64;
                        (abscissa(time), height, format_bytes(bytes))
                    })
                    .collect(),
            })
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chart_needs_two_dates() {
        let series = |times: &[i64]| {
            let points = times.iter().map(|&time| (time, 10 * time as u64)).collect();
            vec![("a".to_string(), points)]
        };
        assert!(chart(&[]).is_none());
        assert!(chart(&series(&[5])).is_none());
        let chart = chart(&series(&[10, 15, 20])).unwrap();
        let points: Vec<_> = chart.series[0].points.iter().map(|p| (p.0, p.1)).collect();
        assert_eq!(points, [(0.0, 0.5), (0.5, 0.75), (1.0, 1.0)]);
    }
}
