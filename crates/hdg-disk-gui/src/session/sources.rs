//! Vue Sources : postes de stockage connus, leur explication et leur nettoyage.

use std::path::{Path, PathBuf};

use hdg_disk_core::format_bytes;
use hdg_disk_sources::{CleanupActionId, CleanupRequest, SourceCategory, SourceFinding};
use serde::Serialize;

use super::{Share, shares};
use crate::text::{clean, clean_lines, percent};

const MAX_ITEMS: usize = 25;

const CATEGORIES: [(SourceCategory, &str, &str); 7] = [
    (SourceCategory::Dev, "dev", "accent"),
    (SourceCategory::PackageManager, "packages", "sky"),
    (SourceCategory::System, "system", "lilac"),
    (SourceCategory::Container, "containers", "teal"),
    (SourceCategory::Virtualization, "machines", "copper"),
    (SourceCategory::Browser, "browsers", "rose"),
    (SourceCategory::Desktop, "desktop", "good"),
];

/// Identifiant et couleur.
fn category_key(category: SourceCategory) -> (&'static str, &'static str) {
    CATEGORIES
        .iter()
        .find(|(candidate, ..)| *candidate == category)
        .map_or(("", "muted"), |&(_, id, tone)| (id, tone))
}

#[derive(Default)]
pub struct Sources {
    pub findings: Vec<SourceFinding>,
    pub filter: String,
    pub category: Option<String>,
    /// Identifiant de la source dépliée.
    expanded: Option<String>,
}

#[derive(Serialize)]
pub struct State {
    scan: u64,
    filter: String,
    total: String,
    count: usize,
    categories: Vec<Share>,
    category: Option<String>,
    rows: Vec<Row>,
}

#[derive(Serialize)]
struct Row {
    id: String,
    name: String,
    tone: &'static str,
    size: String,
    ratio: f64,
    share: String,
    cleanable: bool,
    opened: Option<Details>,
}

#[derive(Serialize)]
struct Details {
    about: &'static str,
    impact: &'static str,
    safety: (&'static str, &'static str),
    program: String,
    /// Présent s'il diffère de la taille allouée.
    apparent: Option<String>,
    notes: String,
    items: Vec<Item>,
    hidden: usize,
}

#[derive(Serialize)]
struct Item {
    label: String,
    path: String,
    size: String,
    cleanable: bool,
}

impl Sources {
    pub fn toggle(&mut self, id: String) {
        self.expanded = (self.expanded.as_ref() != Some(&id)).then_some(id);
    }

    /// Un nouveau scan peut faire disparaître la catégorie filtrée, et avec elle son filtre.
    pub fn replace(&mut self, findings: Vec<SourceFinding>) {
        self.findings = findings;
        let mut categories = self.findings.iter().map(|f| category_key(f.category).0);
        if let Some(id) = &self.category
            && !categories.any(|category| category == id)
        {
            self.category = None;
        }
    }

    /// Nettoyage de toute la source, ou de son élément de rang `item`.
    pub fn requests(&self, id: &str, item: Option<usize>) -> Vec<CleanupRequest> {
        let Some(finding) = self.findings.iter().find(|finding| finding.id == id) else {
            return Vec::new();
        };
        let Some(rank) = item else {
            return cleanup_requests(finding, None);
        };
        let item = finding.items.get(rank);
        match item.and_then(|item| item.path.as_deref()) {
            Some(path) => cleanup_requests(finding, Some(path)),
            None => Vec::new(),
        }
    }

    /// Répercute un nettoyage : l'élément `target` a disparu.
    pub fn forget_path(&mut self, target: &Path) {
        for finding in &mut self.findings {
            let (mut allocated, mut apparent) = (0, 0);
            finding.items.retain(|item| {
                let removed = item.path.as_deref() == Some(target);
                if removed {
                    allocated += item.allocated_bytes;
                    apparent += item.apparent_bytes;
                }
                !removed
            });
            finding.paths.retain(|path| path != target);
            finding.allocated_bytes = finding.allocated_bytes.saturating_sub(allocated);
            finding.apparent_bytes = finding.apparent_bytes.saturating_sub(apparent);
        }
        self.findings
            .retain(|finding| finding.allocated_bytes > 0 || !finding.items.is_empty());
    }

    pub fn reduce(&mut self, action_id: &str, bytes_freed: u64) {
        for finding in &mut self.findings {
            if finding.action_id.as_deref() == Some(action_id) {
                finding.allocated_bytes = finding.allocated_bytes.saturating_sub(bytes_freed);
                finding.apparent_bytes = finding.apparent_bytes.saturating_sub(bytes_freed);
            }
        }
    }

    pub fn state(&self, scan: u64) -> State {
        let total: u64 = self.findings.iter().map(|f| f.allocated_bytes).sum();
        let mut sizes: Vec<_> = CATEGORIES
            .iter()
            .filter_map(|&(category, id, tone)| {
                let findings = self.findings.iter().filter(|f| f.category == category);
                let bytes: u64 = findings.map(|f| f.allocated_bytes).sum();
                (bytes > 0).then_some((id, category.label_fr(), tone, bytes))
            })
            .collect();
        sizes.sort_by_key(|&(.., bytes)| std::cmp::Reverse(bytes));

        let query = self.filter.trim().to_lowercase();
        let category = self.category.as_deref();
        let rows = self.findings.iter().filter(|finding| {
            category.is_none_or(|id| category_key(finding.category).0 == id)
                && (query.is_empty()
                    || finding.name.to_lowercase().contains(&query)
                    || finding.program.to_lowercase().contains(&query))
        });
        State {
            scan,
            filter: self.filter.clone(),
            total: format_bytes(total),
            count: self.findings.len(),
            categories: shares(&sizes, total),
            category: self.category.clone(),
            rows: rows.map(|finding| self.row(finding, total)).collect(),
        }
    }

    fn row(&self, finding: &SourceFinding, total: u64) -> Row {
        let share = percent(finding.allocated_bytes, total);
        Row {
            id: finding.id.clone(),
            name: clean(&finding.name),
            tone: category_key(finding.category).1,
            size: format_bytes(finding.allocated_bytes),
            ratio: share / 100.0,
            share: format!("{share:.0} %"),
            cleanable: !cleanup_requests(finding, None).is_empty(),
            opened: (self.expanded.as_ref() == Some(&finding.id)).then(|| details(finding)),
        }
    }
}

fn details(finding: &SourceFinding) -> Details {
    let help = help(&finding.id);
    let items = finding.items.iter().take(MAX_ITEMS).map(|item| Item {
        label: clean(&item.label),
        path: item
            .path
            .as_ref()
            .map(|path| clean(&path.to_string_lossy()))
            .unwrap_or_default(),
        size: format_bytes(item.allocated_bytes),
        // Une source d'un seul élément se nettoie depuis sa propre ligne.
        cleanable: finding.items.len() > 1
            && item.path.is_some()
            && !cleanup_requests(finding, item.path.as_deref()).is_empty(),
    });
    Details {
        about: help.what_it_is,
        impact: help.delete_impact,
        safety: help.safety,
        program: clean(&finding.program),
        apparent: (finding.apparent_bytes != finding.allocated_bytes)
            .then(|| format_bytes(finding.apparent_bytes)),
        notes: finding
            .notes
            .as_deref()
            .map(clean_lines)
            .unwrap_or_default(),
        items: items.collect(),
        hidden: finding.items.len().saturating_sub(MAX_ITEMS),
    }
}

struct Help {
    what_it_is: &'static str,
    delete_impact: &'static str,
    /// Libellé et couleur.
    safety: (&'static str, &'static str),
}

fn help(id: &str) -> Help {
    match id {
        "cargo_targets" => Help {
            what_it_is: "Artefacts de compilation Rust (dossiers target/ contenant bibliothèques intermédiaires et binaires debug/release).",
            delete_impact: "Aucune perte de code source. Le prochain `cargo build` ou `cargo test` recompilera le projet depuis zéro (plus long la première fois).",
            safety: ("Sûr", "good"),
        },
        "cargo_rustup_cache" => Help {
            what_it_is: "Crates téléchargés (~/.cargo/registry, ~/.cargo/git) et chaînes d'outils Rust installées (~/.rustup/toolchains).",
            delete_impact: "Nettoie les anciennes crates inutilisées. Aucun impact sur vos projets ; les crates manquantes seront retéléchargées si besoin.",
            safety: ("Sûr", "good"),
        },
        "other_dev_caches" => Help {
            what_it_is: "Caches locaux de compilation et de paquets de développement (npm, pip, uv, sccache, go-build, gradle, Blender, Godot).",
            delete_impact: "Envoyé vers la corbeille XDG (réversible). Les prochains builds ou lancements recréeront ces caches en retéléchargeant/recompilant les dépendances.",
            safety: ("Sûr (corbeille)", "good"),
        },
        "pacman_cache" => Help {
            what_it_is: "Archives .pkg.tar.zst des paquets déjà téléchargés et installés par pacman dans /var/cache/pacman/pkg.",
            delete_impact: "`paccache -rk2` garde les 2 dernières versions de chaque paquet installé et purge le reste. Aucun impact sur les logiciels installés ; limite juste le downgrade hors-ligne des très vieilles versions.",
            safety: ("Sûr", "good"),
        },
        "aur_builds" => Help {
            what_it_is: "Dépôts Git clonés, sources et paquets construits localement par paru ou yay dans ~/.cache/paru ou ~/.cache/yay.",
            delete_impact: "Supprime uniquement les fichiers de construction et archives en cache. Les paquets AUR déjà installés restent intacts.",
            safety: ("Sûr", "good"),
        },
        "pacman_orphans" => Help {
            what_it_is: "Paquets installés comme dépendances d'autres logiciels, mais dont plus aucun paquet installé n'a besoin (`pacman -Qtdq`).",
            delete_impact: "Désinstalle ces paquets et leurs configurations (`pacman -Rns`). Vérifiez la liste avant de valider si vous utilisez directement l'un de ces outils.",
            safety: ("À confirmer", "warning"),
        },
        "systemd_journal" => Help {
            what_it_is: "Journaux binaires système et utilisateur de systemd dans /var/log/journal.",
            delete_impact: "Réduit la taille des logs anciens jusqu'au plafond choisi (ex. 500 Mio via `journalctl --vacuum-size`). Vous perdez seulement l'historique des anciens logs.",
            safety: ("Sûr", "good"),
        },
        "systemd_coredump" => Help {
            what_it_is: "Instantanés mémoire enregistrés lors des plantages passés d'applications (/var/lib/systemd/coredump).",
            delete_impact: "Supprime ces captures de crash (utiles uniquement pour le débogage post-mortem). Aucun effet sur le fonctionnement du système.",
            safety: ("Sûr", "good"),
        },
        "btrfs_snapshots" => Help {
            what_it_is: "Instantanés Btrfs gérés par snapper ou timeshift ; la taille affichée correspond à l'espace exclusif retenu.",
            delete_impact: "Applique la rétention `number` de snapper (NUMBER_LIMIT) ; les instantanés les plus récents sont conservés. Vous ne pourrez plus restaurer le système à ces états précis.",
            safety: ("À confirmer", "warning"),
        },
        "open_deleted" => Help {
            what_it_is: "Fichiers déjà supprimés sur disque mais toujours maintenus ouverts par un processus en cours d'exécution.",
            delete_impact: "Aucune suppression directe possible : l'espace est libéré automatiquement dès que le processus concerné est redémarré ou fermé.",
            safety: ("Informatif", "sky"),
        },
        "browsers" => Help {
            what_it_is: "Caches HTTP, médias et Service Workers stockés par Firefox, Chromium, Chrome ou Brave.",
            delete_impact: "Envoyé vers la corbeille XDG (navigateur fermé). Vos favoris, mots de passe et historique restent intacts ; quelques pages chargeront un peu plus lentement au premier accès.",
            safety: ("Sûr (corbeille)", "good"),
        },
        "flatpak" => Help {
            what_it_is: "Applications, runtimes partagés OSTree et caches applicatifs Flatpak (~/.var/app/*/cache).",
            delete_impact: "`flatpak uninstall --unused` retire uniquement les runtimes devenus inutiles après mise à jour. Vos données personnelles Flatpak sont conservées.",
            safety: ("À confirmer", "warning"),
        },
        "docker" => Help {
            what_it_is: "Images, conteneurs arrêtés, réseaux inutilisés et cache de build Docker dans /var/lib/docker.",
            delete_impact: "`docker system prune` supprime les conteneurs arrêtés et images non utilisées (dangling). Les images retirées devront être retéléchargées ou reconstruites.",
            safety: ("À confirmer", "warning"),
        },
        "podman" => Help {
            what_it_is: "Images, conteneurs arrêtés et stockage rootless Podman (~/.local/share/containers/storage).",
            delete_impact: "`podman system prune` supprime les conteneurs arrêtés et images orphelines. Les conteneurs en cours d'exécution sont préservés.",
            safety: ("À confirmer", "warning"),
        },
        "virtual_machines" => Help {
            what_it_is: "Disques virtuels qcow2/raw pour QEMU/libvirt (souvent creux : l'espace alloué réel peut différer de la taille apparente).",
            delete_impact: "`qemu-img convert` compacte les blocs libérés dans l'image sans perdre de données, VM impérativement arrêtée (vérifiez la copie avant suppression).",
            safety: ("À confirmer", "warning"),
        },
        "trash" => Help {
            what_it_is: "Fichiers mis à la corbeille utilisateur dans ~/.local/share/Trash.",
            delete_impact: "Vide définitivement la corbeille : les fichiers supprimés ne pourront plus être restaurés facilement.",
            safety: ("À confirmer", "warning"),
        },
        _ => Help {
            what_it_is: "Poste de stockage détecté automatiquement par le catalogue Arch de hdg-disk.",
            delete_impact: "« Nettoyer » affiche la commande exacte et le gain estimé avant toute modification.",
            safety: ("Vérification requise", "sky"),
        },
    }
}

/// Demandes qui nettoient `finding`, ou son seul élément `only`.
///
/// Une action système n'accepte aucun chemin ; une action sur un chemin vise chaque élément.
fn cleanup_requests(finding: &SourceFinding, only: Option<&Path>) -> Vec<CleanupRequest> {
    let Some(id) = finding
        .action_id
        .as_deref()
        .and_then(CleanupActionId::parse)
    else {
        return Vec::new();
    };
    let request = |path: Option<PathBuf>| CleanupRequest {
        action_id: id.as_str().to_string(),
        path,
        ..Default::default()
    };
    match id {
        CleanupActionId::RestartProcessInfo => Vec::new(),
        _ if !id.takes_path() => vec![request(None)],
        _ => finding
            .items
            .iter()
            .filter_map(|item| item.path.as_deref())
            .filter(|path| only.is_none_or(|only| *path == only))
            .filter(|path| {
                id != CleanupActionId::Qcow2Compact
                    || path.extension().is_some_and(|ext| ext == "qcow2")
            })
            .map(|path| request(Some(path.to_path_buf())))
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_known_sources_have_dedicated_help_info() {
        const KNOWN_IDS: [&str; 16] = [
            "cargo_targets",
            "cargo_rustup_cache",
            "other_dev_caches",
            "pacman_cache",
            "aur_builds",
            "pacman_orphans",
            "systemd_journal",
            "systemd_coredump",
            "btrfs_snapshots",
            "open_deleted",
            "browsers",
            "flatpak",
            "docker",
            "podman",
            "virtual_machines",
            "trash",
        ];

        let fallback = help("unknown_test_id");
        for id in KNOWN_IDS {
            let info = help(id);
            assert!(!info.what_it_is.is_empty(), "missing description for {id}");
            assert!(!info.delete_impact.is_empty(), "missing impact for {id}");
            assert_ne!(
                info.what_it_is, fallback.what_it_is,
                "source {id} fell back to generic help"
            );
        }
    }

    fn finding(action: &str, paths: &[&str]) -> SourceFinding {
        SourceFinding {
            id: "test".into(),
            name: "Test".into(),
            program: "test".into(),
            category: SourceCategory::Dev,
            allocated_bytes: 1,
            apparent_bytes: 1,
            paths: Vec::new(),
            items: paths
                .iter()
                .map(|path| hdg_disk_sources::SourceDetailItem {
                    label: (*path).into(),
                    path: Some(path.into()),
                    allocated_bytes: 1,
                    apparent_bytes: 1,
                })
                .collect(),
            recommended_action: None,
            action_id: Some(action.into()),
            confidence: hdg_disk_core::Confidence::Certain,
            requires_root: false,
            notes: None,
        }
    }

    #[test]
    fn cleaning_a_source_covers_every_item_and_only_valid_targets() {
        let paths = |action: &str, items: &[&str], only: Option<&str>| -> Vec<Option<PathBuf>> {
            cleanup_requests(&finding(action, items), only.map(Path::new))
                .into_iter()
                .map(|request| request.path)
                .collect()
        };
        let targets = ["/a/target", "/b/target"];
        assert_eq!(
            paths("cargo_clean_project", &targets, None),
            targets.map(|path| Some(path.into()))
        );
        assert_eq!(
            paths("cargo_clean_project", &targets, Some("/b/target")),
            [Some("/b/target".into())]
        );
        assert_eq!(paths("journal_vacuum", &["/var/log/journal"], None), [None]);
        assert_eq!(
            paths("qcow2_compact", &["/vm", "/vm/a.qcow2"], None),
            [Some("/vm/a.qcow2".into())]
        );
        assert!(paths("restart_process_info", &["/x"], None).is_empty());
        assert!(paths("inconnue", &["/x"], None).is_empty());
    }

    #[test]
    fn an_item_is_designated_by_its_rank_only() {
        let sources = Sources {
            findings: vec![finding("cargo_clean_project", &["/a/target", "/b/target"])],
            ..Default::default()
        };
        let targets = |id, item| -> Vec<Option<PathBuf>> {
            let requests = sources.requests(id, item);
            requests.into_iter().map(|request| request.path).collect()
        };
        assert_eq!(targets("test", Some(1)), [Some("/b/target".into())]);
        assert_eq!(targets("test", None).len(), 2);
        assert!(targets("test", Some(9)).is_empty());
        assert!(targets("autre", None).is_empty());
    }
}
