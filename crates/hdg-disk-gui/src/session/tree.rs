//! Vue Arborescence : contenu d'un dossier, treemap et marquage multiple.
//!
//! L'arbre reste ici. La fenêtre reçoit les lignes visibles, les rectangles assez grands pour être vus,
//! et le détail du seul élément qu'elle désigne.

use std::path::PathBuf;

use hdg_disk_core::{FileKind, NodeId, ScanTree, format_bytes};
use serde::Serialize;

use super::Window;
use crate::marks::Marks;
use crate::text::{clean, percent};
use crate::treemap::{self, Item, Rect, Tile};

/// Lignes préparées au-dessus de celle qui est désignée.
const MARGIN: usize = 20;
/// Espace entre deux rectangles.
const GAP: f64 = 2.0;
/// Teintes de la treemap ; les fichiers utilisent les suivantes, plus sombres.
const TINTS: u32 = 8;
const REST_TINT: u32 = 2 * TINTS;
/// Taille à partir de laquelle un rectangle porte un nom, puis une taille.
const MAX_LABELS: usize = 120;
const LABEL: (f64, f64) = (54.0, 27.0);
const LABEL_WITH_SIZE: (f64, f64) = (84.0, 42.0);

#[derive(Default)]
pub struct Explorer {
    dir: Option<NodeId>,
    /// Contenu trié de `dir`, calculé une fois par dossier ouvert.
    listing: Vec<NodeId>,
    path: PathBuf,
    /// Change à chaque dossier ouvert ; `cursor` est alors la ligne à désigner.
    visit: u64,
    cursor: usize,
    pub window: Window,
    pub marks: Marks,
    canvas: (f64, f64),
    tiles: Vec<Tile>,
    merged: usize,
    pointed: Option<NodeId>,
    /// Vrai si les rectangles ont changé depuis le dernier envoi.
    pub redraw: bool,
}

#[derive(Serialize)]
pub struct State {
    scan: u64,
    /// Dossiers de la racine du scan jusqu'à celui qui est ouvert.
    crumbs: Vec<(u32, String)>,
    visit: u64,
    cursor: usize,
    count: usize,
    first: usize,
    rows: Vec<Row>,
    /// Nombre d'éléments marqués et leur taille.
    marked: Option<(usize, String)>,
}

#[derive(Serialize)]
struct Row {
    node: u32,
    name: String,
    kind: &'static str,
    ratio: f64,
    size: String,
    marked: bool,
}

#[derive(Serialize)]
pub struct Map {
    scan: u64,
    /// x, y, largeur, hauteur, teinte et nœud ; -1 pour les éléments réunis.
    tiles: Vec<(i32, i32, i32, i32, u32, i64)>,
    /// Rang du rectangle, nom et taille.
    labels: Vec<(usize, String, String)>,
}

#[derive(Serialize)]
pub struct Pointed {
    node: u32,
    name: String,
    detail: String,
    folder: bool,
}

fn is_dir(tree: &ScanTree, id: NodeId) -> bool {
    tree.get(id)
        .is_some_and(|node| node.kind == FileKind::Directory)
}

impl Explorer {
    /// Ouvre un dossier. Tout autre nœud est ignoré.
    pub fn open(&mut self, tree: &ScanTree, dir: NodeId) {
        if !is_dir(tree, dir) {
            return;
        }
        self.dir = Some(dir);
        self.listing = tree.sorted_children(dir);
        self.path = tree.node_path(dir);
        self.visit += 1;
        self.cursor = 0;
        self.window.first = 0;
        self.pointed = None;
        self.arrange(tree);
    }

    pub fn open_parent(&mut self, tree: &ScanTree) {
        let Some(left) = self.dir else { return };
        if let Some(node) = tree.get(left)
            && node.parent != NodeId::NONE.0
        {
            self.open(tree, NodeId(node.parent));
            // On remonte sur le dossier que l'on quitte.
            self.cursor = self.listing.iter().position(|&id| id == left).unwrap_or(0);
            self.window.first = self.cursor.saturating_sub(MARGIN);
        }
    }

    /// Passe à un nouveau scan en restant, s'il existe encore, dans le dossier ouvert.
    pub fn replace_tree(&mut self, new: &ScanTree) {
        let dir = new.find_path(&self.path).filter(|&id| is_dir(new, id));
        let (visit, cursor, first) = (self.visit, self.cursor, self.window.first);
        self.open(new, dir.unwrap_or(NodeId::ROOT));
        if dir.is_some() {
            (self.visit, self.cursor, self.window.first) = (visit, cursor, first);
        }
        self.marks.sync_with(new);
    }

    pub fn resize(&mut self, tree: Option<&ScanTree>, width: f64, height: f64) {
        let canvas = (width.clamp(0.0, 16384.0), height.clamp(0.0, 16384.0));
        if canvas != std::mem::replace(&mut self.canvas, canvas)
            && let Some(tree) = tree
        {
            self.arrange(tree);
        }
    }

    fn arrange(&mut self, tree: &ScanTree) {
        let (width, height) = self.canvas;
        let bounds = Rect {
            width,
            height,
            ..Rect::default()
        };
        let (items, merged) = treemap::select(tree, &self.listing, bounds.area());
        self.tiles = treemap::layout(&items, bounds);
        self.merged = merged;
        self.redraw = true;
    }

    pub fn toggle_mark(&mut self, tree: &ScanTree, id: NodeId) {
        let Some(node) = tree.get(id).filter(|_| id != NodeId::ROOT) else {
            return;
        };
        let path = tree.node_path(id);
        if self.marks.contains(&path) {
            self.marks.remove(&path);
        } else {
            self.marks.insert(path, node.allocated_bytes);
        }
    }

    pub fn point(&mut self, node: Option<NodeId>) {
        self.pointed = node;
    }

    pub fn state(&self, tree: &ScanTree, scan: u64) -> State {
        let size_of = |id: NodeId| tree.get(id).map_or(0, |node| node.allocated_bytes);
        let largest = self.listing.first().map_or(1, |&id| size_of(id));
        let range = self.window.range(self.listing.len());
        let marked = self.marks.top_level();
        let row = |&id: &NodeId| Row {
            node: id.0,
            name: clean(&tree.node_name(id)),
            kind: match tree.get(id).map(|node| node.kind) {
                Some(FileKind::Directory) => "folder",
                Some(FileKind::Symlink) => "link",
                _ => "file",
            },
            ratio: percent(size_of(id), largest) / 100.0,
            size: format_bytes(size_of(id)),
            marked: self.marks.contains(&self.path.join(tree.node_name_os(id))),
        };
        State {
            scan,
            visit: self.visit,
            cursor: self.cursor,
            crumbs: self.crumbs(tree),
            count: self.listing.len(),
            first: range.start,
            rows: self.listing[range].iter().map(row).collect(),
            marked: (!marked.is_empty()).then(|| {
                let bytes = marked.iter().map(|(_, size)| size).sum();
                (marked.len(), format_bytes(bytes))
            }),
        }
    }

    fn crumbs(&self, tree: &ScanTree) -> Vec<(u32, String)> {
        let mut crumbs = Vec::new();
        let mut cursor = self.dir.unwrap_or(NodeId::ROOT);
        while cursor != NodeId::ROOT
            && let Some(node) = tree.get(cursor)
        {
            crumbs.push((cursor.0, clean(&tree.node_name(cursor))));
            cursor = NodeId(node.parent);
        }
        crumbs.push((NodeId::ROOT.0, clean(&tree.root_path.to_string_lossy())));
        crumbs.reverse();
        crumbs
    }

    pub fn map(&self, tree: &ScanTree, scan: u64) -> Map {
        let mut tiles = Vec::with_capacity(self.tiles.len());
        let mut labels = Vec::new();
        for tile in &self.tiles {
            // Les bords tombent sur des pixels entiers : aucun lissage, donc des espaces réguliers.
            let Rect {
                x,
                y,
                width,
                height,
            } = tile.bounds;
            let (left, top) = (x.round(), y.round());
            let width = (x + width).round() - left - GAP;
            let height = (y + height).round() - top - GAP;
            if width < 1.0 || height < 1.0 {
                continue;
            }
            let (tint, node) = match tile.item {
                Item::Rest => (REST_TINT, -1),
                Item::Node(id) => (tint(tree, id), i64::from(id.0)),
            };
            if labels.len() < MAX_LABELS && width >= LABEL.0 && height >= LABEL.1 {
                let name = match tile.item {
                    Item::Rest => format!("{} autres", self.merged),
                    Item::Node(id) => clean(&tree.node_name(id)),
                };
                let size = if width >= LABEL_WITH_SIZE.0 && height >= LABEL_WITH_SIZE.1 {
                    format_bytes(tile.weight)
                } else {
                    String::new()
                };
                labels.push((tiles.len(), name, size));
            }
            tiles.push((
                left as i32,
                top as i32,
                width as i32,
                height as i32,
                tint,
                node,
            ));
        }
        Map {
            scan,
            tiles,
            labels,
        }
    }

    pub fn pointed(&self, tree: &ScanTree, owners: &[String]) -> Option<Pointed> {
        let id = self.pointed?;
        let node = tree.get(id)?;
        let total = self.dir.and_then(|dir| tree.get(dir));
        let share = percent(node.allocated_bytes, total.map_or(1, |n| n.allocated_bytes));
        let owner = owners
            .get(node.owner_id as usize)
            .map_or("Orphelin", String::as_str);
        Some(Pointed {
            node: id.0,
            name: clean(&tree.node_name(id)),
            detail: format!(
                "{} ({share:.1} %) · {}",
                format_bytes(node.allocated_bytes),
                clean(owner)
            ),
            folder: node.kind == FileKind::Directory,
        })
    }
}

/// Une teinte par propriétaire, sinon par élément.
fn tint(tree: &ScanTree, id: NodeId) -> u32 {
    let Some(node) = tree.get(id) else {
        return REST_TINT;
    };
    let seed = if node.owner_id == u32::MAX {
        id.0
    } else {
        node.owner_id
    };
    let darker = if node.kind == FileKind::Directory {
        0
    } else {
        TINTS
    };
    seed % TINTS + darker
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn tree(dirs: &[&str]) -> ScanTree {
        let mut tree = ScanTree::new("/r".into());
        let root = tree.add_root(0, 0, 0);
        for dir in dirs {
            tree.add_child(root, dir.as_bytes(), FileKind::Directory, 1, 1, 0);
        }
        tree
    }

    #[test]
    fn a_new_scan_keeps_the_open_directory() {
        let old = tree(&["a", "b"]);
        let mut explorer = Explorer::default();
        explorer.open(&old, old.find_path(Path::new("/r/a")).unwrap());

        let new = tree(&["c", "b", "a"]);
        explorer.replace_tree(&new);
        assert_eq!(explorer.path, Path::new("/r/a"));
        assert_eq!(explorer.crumbs(&new).len(), 2);

        let visit = explorer.visit;
        explorer.open_parent(&new);
        assert_eq!(explorer.listing[explorer.cursor].0, 3, "le dossier quitté");
        assert_ne!(explorer.visit, visit);
        explorer.open(&new, NodeId(3));

        explorer.replace_tree(&tree(&["b"]));
        assert_eq!(explorer.dir, Some(NodeId::ROOT));
    }

    #[test]
    fn a_huge_folder_is_described_by_what_is_visible() {
        let mut tree = ScanTree::new("/r".into());
        let root = tree.add_root(0, 0, 0);
        for size in 0..200_000u64 {
            let name = format!("fichier-{size}");
            tree.add_child(root, name.as_bytes(), FileKind::File, size, size, 0);
        }
        let mut explorer = Explorer::default();
        explorer.resize(None, 800.0, 600.0);
        explorer.open(&tree, root);
        explorer.window.set(100_000, 50);

        let state = explorer.state(&tree, 1);
        assert_eq!((state.count, state.rows.len()), (200_000, 50));
        assert_eq!(state.rows[0].name, "fichier-99999");
        let map = explorer.map(&tree, 1);
        assert!(map.tiles.len() < 4100, "{}", map.tiles.len());
        assert!(serde_json::to_string(&map).unwrap().len() < 200_000);
    }

    #[test]
    fn the_scanned_root_cannot_be_marked() {
        let tree = tree(&["a"]);
        let mut explorer = Explorer::default();
        explorer.open(&tree, NodeId::ROOT);
        explorer.toggle_mark(&tree, NodeId::ROOT);
        explorer.toggle_mark(&tree, NodeId(99));
        assert!(explorer.marks.top_level().is_empty());
        explorer.toggle_mark(&tree, NodeId(1));
        assert_eq!(explorer.marks.top_level(), [(Path::new("/r/a"), 1)]);
    }
}
