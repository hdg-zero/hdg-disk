//! Treemap « squarified » (Bruls, Huizing, van Wijk) : calcul seul, le dessin revient à la fenêtre.

use hdg_disk_core::{NodeId, ScanTree};

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub fn area(self) -> f64 {
        self.width * self.height
    }
}

/// Contenu d'un rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    Node(NodeId),
    /// Éléments trop petits pour être distingués, réunis.
    Rest,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tile {
    pub item: Item,
    pub weight: u64,
    pub bounds: Rect,
}

/// Au-delà, la fenêtre recevrait plus de rectangles qu'un œil n'en distingue.
const MAX_TILES: usize = 4000;
/// Surface, en pixels, sous laquelle un élément ne se voit plus.
const MIN_AREA: f64 = 36.0;

/// Éléments à représenter parmi `children`, déjà triés par taille décroissante, et le nombre de ceux
/// qui sont réunis. Leur somme est celle du dossier, pour que les surfaces soient justes.
pub fn select(tree: &ScanTree, children: &[NodeId], area: f64) -> (Vec<(Item, u64)>, usize) {
    let size_of = |id: &NodeId| tree.get(*id).map_or(0, |node| node.allocated_bytes);
    let total: u64 = children.iter().map(size_of).sum();
    let visible = |size: u64| size > 0 && size as f64 / total as f64 * area >= MIN_AREA;
    let count = children
        .iter()
        .take(MAX_TILES)
        .take_while(|id| visible(size_of(id)))
        .count();
    let (shown, rest) = children.split_at(count);
    let mut items: Vec<_> = shown
        .iter()
        .map(|id| (Item::Node(*id), size_of(id)))
        .collect();
    let merged: u64 = rest.iter().map(size_of).sum();
    if merged > 0 {
        items.push((Item::Rest, merged));
        items.sort_by_key(|&(_, size)| std::cmp::Reverse(size));
    }
    (items, rest.len())
}

/// Répartit `items`, triés par taille décroissante, dans `bounds`.
pub fn layout(items: &[(Item, u64)], bounds: Rect) -> Vec<Tile> {
    let total: f64 = items.iter().map(|&(_, weight)| weight as f64).sum();
    if total <= 0.0 || bounds.area() <= 0.0 {
        return Vec::new();
    }
    let scale = bounds.area() / total;
    let mut tiles = Vec::with_capacity(items.len());
    let mut free = bounds;
    let mut start = 0;
    while start < items.len() {
        let side = free.width.min(free.height);
        // La rangée s'allonge tant que ses rectangles se rapprochent du carré. Triés, le premier est
        // le plus grand et le dernier le plus petit : leurs proportions suffisent.
        let largest = items[start].1 as f64 * scale;
        let (mut end, mut sum) = (start + 1, largest);
        let mut worst = aspect(largest, largest, sum, side);
        while let Some(&(_, weight)) = items.get(end) {
            let area = weight as f64 * scale;
            let next = aspect(largest, area, sum + area, side);
            if next > worst {
                break;
            }
            (worst, sum, end) = (next, sum + area, end + 1);
        }
        free = place(&items[start..end], scale, sum, free, &mut tiles);
        start = end;
    }
    tiles
}

/// Plus mauvaise proportion d'une rangée de surface `sum`, posée le long de `side`.
fn aspect(largest: f64, smallest: f64, sum: f64, side: f64) -> f64 {
    let (sum, side) = (sum * sum, side * side);
    (side * largest / sum).max(sum / (side * smallest))
}

/// Pose une rangée le long du petit côté et renvoie la place restante.
fn place(row: &[(Item, u64)], scale: f64, sum: f64, free: Rect, tiles: &mut Vec<Tile>) -> Rect {
    let vertical = free.width >= free.height;
    let (side, length) = if vertical {
        (free.height, free.width)
    } else {
        (free.width, free.height)
    };
    let thickness = if side > 0.0 {
        (sum / side).min(length)
    } else {
        0.0
    };
    let mut offset = 0.0;
    for &(item, weight) in row {
        let extent = if thickness > 0.0 {
            (weight as f64 * scale / thickness)
                .min(side - offset)
                .max(0.0)
        } else {
            0.0
        };
        let bounds = if vertical {
            Rect {
                x: free.x,
                y: free.y + offset,
                width: thickness,
                height: extent,
            }
        } else {
            Rect {
                x: free.x + offset,
                y: free.y,
                width: extent,
                height: thickness,
            }
        };
        tiles.push(Tile {
            item,
            weight,
            bounds,
        });
        offset += extent;
    }
    if vertical {
        Rect {
            x: free.x + thickness,
            width: (free.width - thickness).max(0.0),
            ..free
        }
    } else {
        Rect {
            y: free.y + thickness,
            height: (free.height - thickness).max(0.0),
            ..free
        }
    }
}

#[cfg(test)]
mod tests {
    use hdg_disk_core::FileKind;

    use super::*;

    const BOUNDS: Rect = Rect {
        x: 0.0,
        y: 0.0,
        width: 1000.0,
        height: 500.0,
    };

    #[test]
    fn layout_preserves_bounds_and_area() {
        let items: Vec<_> = (1..=500u64)
            .rev()
            .map(|size| (Item::Node(NodeId(size as u32)), size * size))
            .collect();
        let tiles = layout(&items, BOUNDS);
        assert_eq!(tiles.len(), 500);
        let area: f64 = tiles.iter().map(|tile| tile.bounds.area()).sum();
        assert!((area - BOUNDS.area()).abs() < 1.0);
        for Tile { bounds, .. } in tiles {
            assert!(bounds.x >= 0.0 && bounds.y >= 0.0);
            assert!(bounds.x + bounds.width <= BOUNDS.width + 0.01);
            assert!(bounds.y + bounds.height <= BOUNDS.height + 0.01);
        }
        assert!(layout(&[], BOUNDS).is_empty());
        assert!(layout(&items, Rect::default()).is_empty());
    }

    #[test]
    fn small_items_are_merged_without_losing_their_size() {
        let mut tree = ScanTree::new("/r".into());
        let root = tree.add_root(0, 0, 0);
        tree.add_child(root, b"gros", FileKind::File, 1_000_000, 0, 0);
        for size in 0..50u64 {
            tree.add_child(
                root,
                size.to_string().as_bytes(),
                FileKind::File,
                size,
                size,
                0,
            );
        }
        let children = tree.sorted_children(root);
        let (items, merged) = select(&tree, &children, BOUNDS.area());
        assert_eq!(merged, 50);
        assert_eq!(items.len(), 2);
        assert_eq!(items[1], (Item::Rest, 1225));

        let (items, merged) = select(&tree, &children, 1e12);
        assert_eq!(
            (items.len(), merged),
            (50, 1),
            "un élément vide n'a pas de surface"
        );
    }
}
