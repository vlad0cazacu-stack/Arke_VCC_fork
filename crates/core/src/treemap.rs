//! Așezarea hărții de spațiu (VCC fork): un dreptunghi pentru fiecare fișier și folder, cu aria
//! proporțională cu mărimea.
//!
//! Algoritmul e „squarified treemap” (Bruls, Huizing și van Wijk, 2000), cel folosit de
//! WinDirStat și de majoritatea programelor de acest fel. Ideea, pe scurt:
//!
//! - Elementele unui folder, sortate de la cel mai mare la cel mai mic, se așază pe rânduri de-a
//!   lungul laturii mai scurte a spațiului rămas.
//! - Un element nou intră în rândul curent doar dacă asta face dreptunghiurile rândului mai
//!   „pătrate” (raportul dintre laturi mai apropiat de 1). Altfel rândul se închide, iar
//!   elementul începe unul nou în spațiul care a rămas.
//! - Dreptunghiurile aproape pătrate se văd și se compară mai ușor decât fâșiile subțiri.
//!
//! Un folder se desenează întâi ca dreptunghi întreg, apoi, cu o margine mică (`gap`), conținutul
//! lui se așază în interior, la fel, până când dreptunghiurile devin prea mici pentru a fi văzute
//! (`min_side`). Ce e prea mic rămâne în culoarea folderului.
//!
//! Funcțiile de aici lucrează doar cu numere, fără interfață, ca să poată fi testate direct.

use crate::space_map::{NodeId, SpaceTree};

/// Un dreptunghi, în pixeli: colțul din stânga-sus și mărimea.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    /// Stânga.
    pub x: f32,
    /// Sus.
    pub y: f32,
    /// Lățime.
    pub w: f32,
    /// Înălțime.
    pub h: f32,
}

impl Rect {
    /// Dreptunghiul cu colțul `(x, y)` și mărimea `w` × `h`.
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    /// Aria.
    pub fn area(&self) -> f32 {
        self.w * self.h
    }

    /// Dacă punctul `(px, py)` e înăuntru.
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && py >= self.y && px < self.x + self.w && py < self.y + self.h
    }

    /// Același dreptunghi, micșorat cu `by` pe fiecare latură (niciodată sub zero).
    #[must_use]
    pub fn inset(&self, by: f32) -> Self {
        Self {
            x: self.x + by,
            y: self.y + by,
            w: (self.w - 2.0 * by).max(0.0),
            h: (self.h - 2.0 * by).max(0.0),
        }
    }
}

/// Un dreptunghi așezat: ce nod îl ocupă și cât de adânc e.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tile {
    /// Nodul din [`SpaceTree`].
    pub node: NodeId,
    /// Unde e.
    pub rect: Rect,
    /// Adâncimea față de folderul desenat (0 = conținutul lui direct).
    pub depth: u16,
    /// Dacă e un folder (desenat ca fundal pentru conținutul lui).
    pub is_dir: bool,
}

/// Cum se așază harta.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Marginea dintre un folder și conținutul lui, în pixeli.
    pub gap: f32,
    /// Latura minimă a unui dreptunghi desenat; ce e mai mic se lasă în culoarea folderului.
    pub min_side: f32,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            gap: 1.0,
            min_side: 2.0,
        }
    }
}

/// Așază tot ce e sub folderul `root` în `bounds`. Folderele apar înaintea conținutului lor,
/// deci desenarea în ordine pune conținutul peste fundalul folderului, iar căutarea
/// dreptunghiului de sub mouse de la coadă la cap găsește cel mai adânc nod.
pub fn layout(tree: &SpaceTree, root: NodeId, bounds: Rect, options: Options) -> Vec<Tile> {
    let mut tiles = Vec::new();
    let Some(node) = tree.node(root) else {
        return tiles;
    };
    if bounds.w <= 0.0 || bounds.h <= 0.0 || node.bytes == 0 {
        return tiles;
    }
    // O stivă în loc de recursivitate: folderele foarte adânci nu umplu stiva.
    let mut todo: Vec<(NodeId, Rect, u16)> = vec![(root, bounds, 0)];
    while let Some((dir, rect, depth)) = todo.pop() {
        let Some(dir_node) = tree.node(dir) else {
            continue;
        };
        let items: Vec<(NodeId, f64)> = dir_node
            .children()
            .iter()
            .filter_map(|&id| {
                let n = tree.node(id)?;
                (n.bytes > 0 && n.bytes != u64::MAX).then_some((id, n.bytes as f64))
            })
            .collect();
        for (id, r) in squarify(&items, rect) {
            if r.w < options.min_side || r.h < options.min_side {
                continue;
            }
            let Some(child) = tree.node(id) else { continue };
            let is_dir = child.is_dir();
            tiles.push(Tile {
                node: id,
                rect: r,
                depth,
                is_dir,
            });
            if is_dir {
                let inner = r.inset(options.gap);
                if inner.w >= options.min_side && inner.h >= options.min_side {
                    todo.push((id, inner, depth.saturating_add(1)));
                }
            }
        }
    }
    // Ordinea finală: după adâncime, ca fundalul unui folder să fie desenat înaintea conținutului.
    tiles.sort_by_key(|t| t.depth);
    tiles
}

/// Cel mai adânc dreptunghi de sub punctul `(x, y)`.
pub fn hit(tiles: &[Tile], x: f32, y: f32) -> Option<&Tile> {
    tiles.iter().rev().find(|t| t.rect.contains(x, y))
}

/// Algoritmul „squarified”: împarte `rect` între `items` (nod, mărime), cel mai mare primul,
/// fiecare cu aria proporțională cu mărimea lui.
pub fn squarify(items: &[(NodeId, f64)], rect: Rect) -> Vec<(NodeId, Rect)> {
    let mut out = Vec::with_capacity(items.len());
    let total: f64 = items.iter().map(|(_, v)| *v).sum();
    if total <= 0.0 || rect.w <= 0.0 || rect.h <= 0.0 {
        return out;
    }
    // Mărimile transformate în arii, în pixeli pătrați.
    let scale = f64::from(rect.area()) / total;
    let areas: Vec<f64> = items.iter().map(|(_, v)| v * scale).collect();
    let mut space = rect;
    let mut start = 0;
    while start < items.len() {
        // Latura de-a lungul căreia se așază rândul: cea mai scurtă a spațiului rămas.
        let side = f64::from(space.w.min(space.h));
        if side <= 0.0 {
            break;
        }
        // Rândul crește cât timp cel mai rău raport dintre laturi nu se înrăutățește.
        let mut end = start + 1;
        let mut row_sum = areas[start];
        let mut best = worst(&areas[start..end], row_sum, side);
        while end < items.len() {
            let next_sum = row_sum + areas[end];
            let next = worst(&areas[start..=end], next_sum, side);
            if next > best {
                break;
            }
            best = next;
            row_sum = next_sum;
            end += 1;
        }
        // Grosimea rândului: aria lui împărțită la latura pe care stă.
        let thick = (row_sum / side) as f32;
        let mut offset = 0.0f32;
        let horizontal = space.w >= space.h;
        for (i, area) in areas.iter().enumerate().take(end).skip(start) {
            let length = (area / f64::from(thick.max(f32::MIN_POSITIVE))) as f32;
            let r = if horizontal {
                // Spațiul e lat: rândul e o coloană la stânga.
                Rect::new(space.x, space.y + offset, thick, length)
            } else {
                // Spațiul e înalt: rândul e o linie sus.
                Rect::new(space.x + offset, space.y, length, thick)
            };
            out.push((items[i].0, r));
            offset += length;
        }
        space = if horizontal {
            Rect::new(
                space.x + thick,
                space.y,
                (space.w - thick).max(0.0),
                space.h,
            )
        } else {
            Rect::new(
                space.x,
                space.y + thick,
                space.w,
                (space.h - thick).max(0.0),
            )
        };
        start = end;
    }
    out
}

/// Cel mai rău raport dintre laturi (≥ 1) al dreptunghiurilor unui rând cu ariile `row`, care
/// însumează `sum` și stă pe o latură de lungime `side`.
fn worst(row: &[f64], sum: f64, side: f64) -> f64 {
    let (mut max, mut min) = (f64::MIN, f64::MAX);
    for &a in row {
        max = max.max(a);
        min = min.min(a);
    }
    if sum <= 0.0 || min <= 0.0 {
        return f64::INFINITY;
    }
    let (s2, w2) = (sum * sum, side * side);
    (w2 * max / s2).max(s2 / (w2 * min))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::space_map::{NO_PARENT, Node, NodeKind, ROOT};

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01 * b.abs().max(1.0)
    }

    #[test]
    fn areas_are_proportional_and_fill_the_rectangle() {
        let items: Vec<(NodeId, f64)> = [6.0, 6.0, 4.0, 3.0, 2.0, 2.0, 1.0]
            .into_iter()
            .enumerate()
            .map(|(i, v)| (i as NodeId, v))
            .collect();
        let bounds = Rect::new(0.0, 0.0, 600.0, 400.0);
        let out = squarify(&items, bounds);
        assert_eq!(out.len(), items.len());
        let total: f32 = out.iter().map(|(_, r)| r.area()).sum();
        assert!(close(total, bounds.area()), "{total}");
        for ((_, v), (_, r)) in items.iter().zip(&out) {
            assert!(close(r.area(), bounds.area() * (*v as f32) / 24.0));
            assert!(r.x >= -0.01 && r.y >= -0.01);
            assert!(r.x + r.w <= 600.01 && r.y + r.h <= 400.01);
        }
    }

    #[test]
    fn rectangles_stay_reasonably_square() {
        let items: Vec<(NodeId, f64)> = (0..50).map(|i| (i, 100.0 - f64::from(i))).collect();
        let out = squarify(&items, Rect::new(0.0, 0.0, 800.0, 500.0));
        let ratio = |r: &Rect| r.w.max(r.h) / r.w.min(r.h);
        let mut ratios: Vec<f32> = out.iter().map(|(_, r)| ratio(r)).collect();
        ratios.sort_by(f32::total_cmp);
        assert!(
            ratios[ratios.len() / 2] < 2.0,
            "median ratio {}",
            ratios[25]
        );
    }

    #[test]
    fn nothing_to_place() {
        assert!(squarify(&[], Rect::new(0.0, 0.0, 10.0, 10.0)).is_empty());
        assert!(squarify(&[(0, 0.0)], Rect::new(0.0, 0.0, 10.0, 10.0)).is_empty());
        assert!(squarify(&[(0, 5.0)], Rect::new(0.0, 0.0, 0.0, 10.0)).is_empty());
    }

    /// Rădăcina cu un folder (două fișiere) și un fișier.
    fn tree() -> SpaceTree {
        let mut nodes = vec![
            Node {
                name: "/r".into(),
                bytes: 0,
                parent: NO_PARENT,
                kind: NodeKind::Dir {
                    children: vec![1, 2],
                    partial: false,
                },
            },
            Node {
                name: "d".into(),
                bytes: 0,
                parent: 0,
                kind: NodeKind::Dir {
                    children: vec![3, 4],
                    partial: false,
                },
            },
            Node {
                name: "f".into(),
                bytes: 300,
                parent: 0,
                kind: NodeKind::File { ext: "bin".into() },
            },
            Node {
                name: "g".into(),
                bytes: 500,
                parent: 1,
                kind: NodeKind::File { ext: "mp4".into() },
            },
            Node {
                name: "h".into(),
                bytes: 200,
                parent: 1,
                kind: NodeKind::File { ext: "txt".into() },
            },
        ];
        nodes[1].bytes = 700;
        nodes[0].bytes = 1000;
        SpaceTree {
            root_path: "/r".into(),
            nodes,
            files: 3,
            folders: 1,
            unreadable: 0,
        }
    }

    #[test]
    fn folders_come_before_their_content_and_hits_find_the_deepest() {
        let t = tree();
        let tiles = layout(
            &t,
            ROOT,
            Rect::new(0.0, 0.0, 100.0, 100.0),
            Options::default(),
        );
        assert_eq!(tiles.len(), 4);
        let dir_at = tiles.iter().position(|t| t.node == 1).unwrap();
        let file_at = tiles.iter().position(|t| t.node == 3).unwrap();
        assert!(dir_at < file_at);
        // Folderul are 70% din arie, fișierul de 300 de octeți 30%.
        let dir = tiles[dir_at];
        assert!(close(dir.rect.area(), 7000.0));
        // Conținutul folderului e înăuntrul lui, cu marginea de 1 px.
        let inner = tiles[file_at].rect;
        assert!(inner.x >= dir.rect.x + 0.99 && inner.y >= dir.rect.y + 0.99);
        // Mouse-ul pe fișierul din folder îl găsește pe el, nu folderul.
        let (cx, cy) = (inner.x + inner.w / 2.0, inner.y + inner.h / 2.0);
        assert_eq!(hit(&tiles, cx, cy).map(|t| t.node), Some(3));
        // Marginea folderului (înafara conținutului) e folderul.
        assert_eq!(
            hit(&tiles, dir.rect.x + 0.5, dir.rect.y + 0.5).map(|t| t.node),
            Some(1)
        );
        assert!(hit(&tiles, 500.0, 500.0).is_none());
    }

    #[test]
    fn tiny_rectangles_are_left_out() {
        let t = tree();
        let tiles = layout(
            &t,
            ROOT,
            Rect::new(0.0, 0.0, 10.0, 10.0),
            Options {
                gap: 1.0,
                min_side: 4.0,
            },
        );
        assert!(tiles.iter().all(|t| t.rect.w >= 4.0 && t.rect.h >= 4.0));
        assert!(layout(&t, ROOT, Rect::new(0.0, 0.0, 0.0, 0.0), Options::default()).is_empty());
    }
}
