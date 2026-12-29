//! Vue Programmes : espace attribué à chaque propriétaire et ses emplacements.

use std::collections::HashMap;

use hdg_disk_core::{format_bytes, format_signed_bytes, home_dir};
use hdg_disk_sources::{
    AttributionReport, OwnerLayer, ProgramUsage, save_user_alias, user_alias_path,
};
use serde::Serialize;

use super::{Fact, Share, Window, growth_tone, shares};
use crate::text::{clean, path_end, percent};

pub type OwnerKey = (OwnerLayer, String);

const LAYERS: [(OwnerLayer, &str, &str, &str); 6] = [
    (OwnerLayer::Pacman, "packages", "Paquets", "good"),
    (OwnerLayer::KnownSource, "sources", "Sources", "accent"),
    (OwnerLayer::ProjectMarker, "projects", "Projets", "sky"),
    (OwnerLayer::Xdg, "applications", "Applications", "copper"),
    (OwnerLayer::Observed, "observed", "Observés", "lilac"),
    (OwnerLayer::Orphan, "orphans", "Orphelins", "warning"),
];

/// Identifiant et couleur.
fn layer_key(layer: OwnerLayer) -> (&'static str, &'static str) {
    LAYERS
        .iter()
        .find(|(candidate, ..)| *candidate == layer)
        .map_or(("", "muted"), |&(_, id, _, tone)| (id, tone))
}

#[derive(Default)]
pub struct Programs {
    pub report: Option<AttributionReport>,
    pub growth: HashMap<OwnerKey, i64>,
    pub window: Window,
    filter: String,
    layer: Option<String>,
    /// Rangs, dans le rapport, des programmes retenus par le filtre.
    visible: Vec<usize>,
    /// Désigné par sa couche et son nom : son rang change à chaque scan.
    selected: Option<OwnerKey>,
    alias_status: String,
}

#[derive(Serialize)]
pub struct State {
    scan: u64,
    filter: String,
    total: String,
    attributed: String,
    /// Programmes reconnus, avant filtre.
    known: usize,
    layers: Vec<Share>,
    layer: Option<String>,
    count: usize,
    first: usize,
    rows: Vec<Row>,
    /// Rang du programme détaillé.
    selected: Option<usize>,
    details: Option<Details>,
}

#[derive(Serialize)]
struct Row {
    name: String,
    tone: &'static str,
    ratio: f64,
    share: String,
    growth: Option<(String, &'static str)>,
    size: String,
}

#[derive(Serialize)]
struct Details {
    name: String,
    origin: String,
    tone: &'static str,
    facts: Vec<Fact>,
    /// Fin du chemin, chemin entier et taille.
    paths: Vec<(String, String, String)>,
    /// Vrai si l'attribution vient d'un nom de dossier, que l'utilisateur peut corriger.
    correctable: bool,
    status: String,
}

impl Programs {
    pub fn replace(&mut self, report: Option<AttributionReport>) {
        self.report = report;
        let programs = self.report.iter().flat_map(|report| &report.programs);
        let mut layers = programs.map(|program| layer_key(program.layer).0);
        if let Some(id) = &self.layer
            && !layers.any(|layer| layer == id)
        {
            self.layer = None;
        }
        self.refresh();
    }

    pub fn set_filter(&mut self, filter: String) {
        self.filter = filter;
        self.window.first = 0;
        self.refresh();
    }

    pub fn set_layer(&mut self, layer: Option<String>) {
        self.layer = layer;
        self.window.first = 0;
        self.refresh();
    }

    fn refresh(&mut self) {
        let query = self.filter.trim().to_lowercase();
        let layer = self.layer.as_deref();
        let is_kept = |program: &ProgramUsage| {
            layer.is_none_or(|id| layer_key(program.layer).0 == id)
                && (query.is_empty() || program.name.to_lowercase().contains(&query))
        };
        let programs = self.report.iter().flat_map(|report| &report.programs);
        self.visible = programs
            .enumerate()
            .filter(|(_, program)| is_kept(program))
            .map(|(rank, _)| rank)
            .collect();
    }

    fn program(&self, row: usize) -> Option<&ProgramUsage> {
        self.report.as_ref()?.programs.get(*self.visible.get(row)?)
    }

    pub fn select(&mut self, row: usize) {
        if let Some(program) = self.program(row) {
            self.selected = Some((program.layer, program.name.clone()));
            self.alias_status.clear();
        }
    }

    /// Rang du programme choisi ; le premier par défaut, pour que le détail ne soit jamais vide.
    fn selected_row(&self) -> Option<usize> {
        let is_selected = |row: &usize| {
            let (Some((layer, name)), Some(program)) = (&self.selected, self.program(*row)) else {
                return false;
            };
            *layer == program.layer && *name == program.name
        };
        let rows = 0..self.visible.len();
        let first = (!rows.is_empty()).then_some(0);
        rows.into_iter().find(is_selected).or(first)
    }

    /// Associe un dossier d'application à un autre programme.
    pub fn save_alias(&mut self, folder: &str, program: &str) {
        let (folder, program) = (folder.trim(), program.trim());
        if folder.is_empty() || program.is_empty() {
            return;
        }
        let path = user_alias_path(&home_dir());
        self.alias_status = match save_user_alias(&path, folder, program) {
            Ok(()) => "Enregistré : pris en compte au prochain scan.".into(),
            Err(err) => format!("Erreur : {err:#}"),
        };
    }

    pub fn state(&self, scan: u64) -> Option<State> {
        let report = self.report.as_ref()?;
        let total = report.total_allocated_bytes;
        let sizes: Vec<_> = LAYERS
            .iter()
            .filter_map(|&(layer, id, label, tone)| {
                let owners = report.programs.iter().filter(|p| p.layer == layer);
                let bytes = match layer {
                    OwnerLayer::Orphan => report.orphan_bytes,
                    _ => owners.map(|p| p.allocated_bytes).sum(),
                };
                (bytes > 0).then_some((id, label, tone, bytes))
            })
            .collect();
        let largest = self.program(0).map_or(1, |p| p.allocated_bytes);
        let attributed = percent(total.saturating_sub(report.orphan_bytes), total);
        let range = self.window.range(self.visible.len());
        let selected = self.selected_row();
        Some(State {
            scan,
            filter: self.filter.clone(),
            total: format_bytes(total),
            attributed: format!("{attributed:.0} %"),
            known: report.programs.len(),
            layers: shares(&sizes, total),
            layer: self.layer.clone(),
            count: self.visible.len(),
            first: range.start,
            rows: range
                .filter_map(|row| self.program(row))
                .map(|program| self.row(program, largest, total))
                .collect(),
            selected,
            details: selected
                .and_then(|row| self.program(row))
                .map(|program| self.details(program, total)),
        })
    }

    /// Évolution depuis le scan précédent, si elle n'est pas nulle.
    fn growth_of(&self, program: &ProgramUsage) -> Option<(String, &'static str)> {
        let key = (program.layer, program.name.clone());
        let delta = *self.growth.get(&key)?;
        (delta != 0).then(|| (format_signed_bytes(delta), growth_tone(delta)))
    }

    fn row(&self, program: &ProgramUsage, largest: u64, total: u64) -> Row {
        Row {
            name: clean(&program.name),
            tone: layer_key(program.layer).1,
            ratio: percent(program.allocated_bytes, largest) / 100.0,
            share: format!("{:.1} %", percent(program.allocated_bytes, total)),
            growth: self.growth_of(program),
            size: format_bytes(program.allocated_bytes),
        }
    }

    fn details(&self, program: &ProgramUsage, total: u64) -> Details {
        let share = percent(program.allocated_bytes, total);
        let size = format_bytes(program.allocated_bytes);
        let entries = program.entry_count.to_string();
        let mut facts = vec![
            Fact::new("Alloué", format!("{size} ({share:.1} %)"), "primary"),
            Fact::new("Apparent", format_bytes(program.apparent_bytes), "primary"),
            Fact::new("Fichiers et dossiers", entries, "primary"),
        ];
        if let Some((delta, tone)) = self.growth_of(program) {
            facts.push(Fact::new("Depuis le scan précédent", delta, tone));
        }
        let confidence = program.confidence.label_fr().to_lowercase();
        Details {
            name: clean(&program.name),
            origin: format!("{}, confiance {confidence}", program.layer.label_fr()),
            tone: layer_key(program.layer).1,
            facts,
            paths: program
                .top_paths
                .iter()
                .map(|(path, size)| (clean(path_end(path)), clean(path), format_bytes(*size)))
                .collect(),
            correctable: program.layer == OwnerLayer::Xdg,
            status: self.alias_status.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use hdg_disk_core::Confidence;

    use super::*;

    fn programs(count: usize) -> Programs {
        let usage = |rank: usize| ProgramUsage {
            owner_id: rank as u32,
            name: format!("programme-{rank}"),
            layer: match rank % 2 {
                0 => OwnerLayer::Pacman,
                _ => OwnerLayer::Xdg,
            },
            confidence: Confidence::Certain,
            allocated_bytes: (count - rank) as u64,
            apparent_bytes: 0,
            entry_count: 1,
            top_paths: Vec::new(),
        };
        let mut programs = Programs::default();
        programs.replace(Some(AttributionReport {
            programs: (0..count).map(usage).collect(),
            ..Default::default()
        }));
        programs
    }

    #[test]
    fn only_the_visible_rows_are_described() {
        let mut programs = programs(5000);
        programs.window.set(4990, 40);
        let state = programs.state(1).unwrap();
        assert_eq!(
            (state.count, state.first, state.rows.len()),
            (5000, 4990, 10)
        );
    }

    #[test]
    fn a_filter_keeps_the_selection_by_name() {
        let mut programs = programs(50);
        programs.select(43);
        programs.set_filter("PROGRAMME-4".into());
        programs.set_layer(Some("applications".into()));
        let state = programs.state(1).unwrap();
        assert_eq!(state.count, 5, "41, 43, 45, 47, 49");
        assert_eq!(state.details.unwrap().name, "programme-43");

        // La couche filtrée n'existe plus : le filtre tombe avec elle.
        programs.replace(Some(AttributionReport::default()));
        assert_eq!(programs.layer, None);
        assert!(programs.state(2).unwrap().details.is_none());
    }
}
