//! Demandes de la fenêtre : une ligne JSON chacune, sur l'entrée standard.
//!
//! La liste est fermée. Un nettoyage ne désigne jamais une commande ni un chemin, seulement ce que
//! l'état envoyé montrait : une source, un élément marqué, une simulation. Le reste est décidé ici.

use serde::{Deserialize, Serialize};

/// Dans l'ordre de la barre latérale.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum View {
    #[default]
    Sources,
    Programs,
    Tree,
    Growth,
    Live,
    Volumes,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Place {
    Home,
    System,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Notice {
    Error,
    Cleanup,
    Volumes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum VolumeAction {
    Mount,
    Unmount,
    /// Ouvre la saisie de la phrase secrète.
    Unlock,
    Lock,
    Analyze,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DriveAction {
    Eject,
    RefreshHealth,
}

/// `scan` numérote le scan affiché : après un autre, les rangs et les nœuds désignent autre chose, et
/// la demande est ignorée.
#[derive(Debug, Deserialize)]
#[serde(tag = "method", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Request {
    // --- Cadre
    Show {
        view: View,
    },
    /// Faux si la fenêtre n'est plus à l'écran : les relevés en direct s'arrêtent.
    Seen {
        on: bool,
    },
    /// Dossier saisi ; sans lui, celui qui est affiché.
    Scan {
        path: Option<String>,
    },
    ScanPlace {
        place: Place,
    },
    StopScan,
    /// Demande d'un second lancement, encodée par [`crate::launch::Start`].
    Launch {
        start: String,
    },
    Dismiss {
        notice: Notice,
    },
    ProbeHelper,
    Journal {
        on: bool,
    },
    /// Lignes visibles d'une longue liste.
    Rows {
        first: usize,
        count: usize,
    },
    /// Filtre de la vue affichée.
    Filter {
        text: String,
    },

    // --- Sources
    Category {
        id: Option<String>,
    },
    Expand {
        source: String,
    },
    CleanSource {
        source: String,
    },
    CleanItem {
        source: String,
        item: usize,
        scan: u64,
    },

    // --- Programmes
    Layer {
        id: Option<String>,
    },
    /// Rang dans la liste filtrée.
    Select {
        row: usize,
        scan: u64,
    },
    Alias {
        folder: String,
        program: String,
    },

    // --- Arborescence
    /// Taille de la treemap, en pixels.
    Canvas {
        width: f64,
        height: f64,
    },
    Enter {
        node: u32,
        scan: u64,
    },
    Up,
    /// Élément survolé, ou choisi au clavier.
    Point {
        node: Option<u32>,
        scan: u64,
    },
    Mark {
        node: u32,
        scan: u64,
    },
    ClearMarks,
    /// Accolades vides : un champ en trop est refusé, comme pour les autres demandes.
    TrashMarks {},

    // --- Croissance
    Compare {
        old: u64,
        new: u64,
    },

    // --- En direct
    Events {
        on: bool,
    },

    // --- Volumes
    Volume {
        id: String,
        action: VolumeAction,
    },
    Drive {
        id: String,
        action: DriveAction,
    },
    Erase {
        all: bool,
    },
    SubmitSecret,
    CancelUnlock,
    RetryVolumes,

    // --- Nettoyage
    /// Exécute la simulation affichée, et elle seule.
    Execute {
        plan: u64,
    },
    Permanent {
        on: bool,
    },
    CancelCleanup,
}

/// Ce qui est tapé dans la phrase secrète.
///
/// Séparé de [`Request`] : `serde` recopie le contenu d'une énumération étiquetée avant de le lire.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Typed {
    pub secret: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_request_carries_a_command_or_a_path_to_clean() {
        let read = |line: &str| serde_json::from_str::<Request>(line);
        assert!(read(r#"{"method":"clean-source","source":"docker"}"#).is_ok());
        assert!(read(r#"{"method":"trash-marks"}"#).is_ok());
        for line in [
            r#"{"method":"clean-source","source":"docker","path":"/home"}"#,
            r#"{"method":"trash-marks","paths":["/home"]}"#,
            r#"{"method":"execute","plan":1,"command":"rm"}"#,
            r#"{"method":"execute"}"#,
            r#"{"method":"clean","action":"move_to_trash","path":"/home"}"#,
            r#"{"method":"mark","path":"/home"}"#,
        ] {
            assert!(read(line).is_err(), "{line}");
        }
    }
}
