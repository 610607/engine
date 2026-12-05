//! 占地（#244）：一张方格图上的多格建筑，不认识任何一种建筑。
//!
//! 一块地（[`Lot`]）是一个不旋转的正方形：左上角一格、边长几格，可以带一个门（外面一圈里的
//! 一格）。[`Lots`] 记着哪块地占了哪几格，回答“谁挨着谁、谁在谁的范围里”：
//!
//! - [`Lots::place`]：放不放得下（出界、和谁重叠、门在不在外面一圈上），放下记一个编号；
//! - [`Lots::touching`]：边挨着边的每一对，每对只算一次（长边挨着也只算一次）；
//! - [`Lots::within`]：从外边缘量起，直线距离（曼哈顿或切比雪夫）在几格之内的；
//! - [`Lots::walk_within`]：从外面一圈出发，按游戏给的图（[`space::Graph`]）走到对方外面一圈
//!   花多少，在预算之内的；
//! - [`Lots::door`] 加上 [`space::components`]：门连没连到路上、两扇门是不是连着同一张路网。
//!
//! 具体加多少、什么挨着什么算数，是游戏的内容；这里只回答几何。结果都按编号排好，同一张图
//! 永远给出同一个答案。

use crate::kernel::geom::Grid;
use crate::rules::space::{self, Graph};

/// 一块地：左上角 `at`、边长 `size` 格的正方形；`door` 是外面一圈里的一格（游戏要入口时给）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lot {
    pub at: u16,
    pub size: u8,
    pub door: Option<u16>,
}

/// 量直线距离的办法。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Metric {
    /// 横竖走几步（斜角算两步）。
    Manhattan,
    /// 一圈一圈往外数（斜角算一步）。
    Chebyshev,
}

/// 放不下的原因。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Clash {
    /// 有一部分出了图。
    Outside,
    /// 和这几块地重叠（按编号）。
    Overlap(Vec<u32>),
    /// 门不在外面一圈上（出界、在地里面、在角上或离得太远），或者门那一格已经被别的地占了。
    Door,
}

/// 一张图上放着的地。
#[derive(Clone, Debug)]
pub struct Lots {
    grid: Grid,
    lots: Vec<Option<Lot>>,
    cell: Vec<Option<u32>>,
}

impl Lot {
    /// 一格大的地（没有门）：多格建筑来之前，每座建筑就是这样一块。
    pub fn cell(at: u16) -> Lot {
        Lot {
            at,
            size: 1,
            door: None,
        }
    }
}

/// 这块地的左上角和右下角（含），出界是 `None`。
fn corners(grid: Grid, lot: &Lot) -> Option<((i32, i32), (i32, i32))> {
    if lot.size == 0 || lot.at as usize >= grid.tiles() {
        return None;
    }
    let (x, y) = grid.xy(lot.at);
    let s = lot.size as i32 - 1;
    grid.idx(x + s, y + s)?;
    Some(((x, y), (x + s, y + s)))
}

/// 外面一圈，绕着走一圈的顺序：从上边左头起顺时针（上边从左到右、右边从上到下、下边从右到
/// 左、左边从下到上），不含四个角，只算图里的格。一格大的地正好是上、右、下、左，和
/// `Grid::neighbors` 一样。
pub fn ring(grid: Grid, lot: &Lot) -> Vec<u16> {
    let Some(((x0, y0), (x1, y1))) = corners(grid, lot) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    out.extend((x0..=x1).filter_map(|x| grid.idx(x, y0 - 1)));
    out.extend((y0..=y1).filter_map(|y| grid.idx(x1 + 1, y)));
    out.extend((x0..=x1).rev().filter_map(|x| grid.idx(x, y1 + 1)));
    out.extend((y0..=y1).rev().filter_map(|y| grid.idx(x0 - 1, y)));
    out
}

/// 从这块地的外边缘到一格隔几格：在地里面是 0，边挨着是 1；出界是 `None`。一格大的地就是
/// 两格之间的距离。
pub fn reach(grid: Grid, lot: &Lot, cell: u16, metric: Metric) -> Option<i32> {
    let ((x0, y0), (x1, y1)) = corners(grid, lot)?;
    if cell as usize >= grid.tiles() {
        return None;
    }
    let (x, y) = grid.xy(cell);
    let dx = (x0 - x).max(x - x1).max(0);
    let dy = (y0 - y).max(y - y1).max(0);
    Some(match metric {
        Metric::Manhattan => dx + dy,
        Metric::Chebyshev => dx.max(dy),
    })
}

impl Lots {
    pub fn new(grid: Grid) -> Self {
        Lots {
            grid,
            lots: Vec::new(),
            cell: vec![None; grid.tiles()],
        }
    }

    pub fn grid(&self) -> Grid {
        self.grid
    }

    /// 编号 `id` 的地（拆掉了是 `None`）。
    pub fn get(&self, id: u32) -> Option<Lot> {
        self.lots.get(id as usize).copied().flatten()
    }

    /// 占着这一格的地。
    pub fn at(&self, cell: u16) -> Option<u32> {
        self.cell.get(cell as usize).copied().flatten()
    }

    /// 还在的地，按编号。
    pub fn ids(&self) -> impl Iterator<Item = u32> + '_ {
        (0..self.lots.len() as u32).filter(|&i| self.lots[i as usize].is_some())
    }

    fn corners(&self, lot: &Lot) -> Option<((i32, i32), (i32, i32))> {
        corners(self.grid, lot)
    }

    /// 这块地占的格，按下标。
    pub fn cells(&self, lot: &Lot) -> Vec<u16> {
        let Some(((x0, y0), (x1, y1))) = self.corners(lot) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for y in y0..=y1 {
            for x in x0..=x1 {
                out.extend(self.grid.idx(x, y));
            }
        }
        out
    }

    /// 外面一圈：边挨着这块地、不在地里面的格（不含四个角），在图里的，按下标。
    pub fn rim_of(&self, lot: &Lot) -> Vec<u16> {
        let Some(((x0, y0), (x1, y1))) = self.corners(lot) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for x in x0..=x1 {
            out.extend(self.grid.idx(x, y0 - 1));
            out.extend(self.grid.idx(x, y1 + 1));
        }
        for y in y0..=y1 {
            out.extend(self.grid.idx(x0 - 1, y));
            out.extend(self.grid.idx(x1 + 1, y));
        }
        out.sort_unstable();
        out
    }

    /// 编号 `id` 的地的外面一圈。
    pub fn rim(&self, id: u32) -> Vec<u16> {
        self.get(id).map_or_else(Vec::new, |l| self.rim_of(&l))
    }

    /// 编号 `id` 的地的门。
    pub fn door(&self, id: u32) -> Option<u16> {
        self.get(id)?.door
    }

    /// 放得下吗（不改什么）。
    pub fn check(&self, lot: &Lot) -> Result<(), Clash> {
        if self.corners(lot).is_none() {
            return Err(Clash::Outside);
        }
        let mut with: Vec<u32> = self.cells(lot).iter().filter_map(|&c| self.at(c)).collect();
        with.sort_unstable();
        with.dedup();
        if !with.is_empty() {
            return Err(Clash::Overlap(with));
        }
        if let Some(d) = lot.door {
            if !self.rim_of(lot).contains(&d) || self.at(d).is_some() {
                return Err(Clash::Door);
            }
        }
        Ok(())
    }

    /// 放下，返回编号（编号只增不复用）。
    pub fn place(&mut self, lot: Lot) -> Result<u32, Clash> {
        self.check(&lot)?;
        let id = self.lots.len() as u32;
        for c in self.cells(&lot) {
            self.cell[c as usize] = Some(id);
        }
        self.lots.push(Some(lot));
        Ok(id)
    }

    /// 拆掉，返回拆掉的地。
    pub fn remove(&mut self, id: u32) -> Option<Lot> {
        let lot = self.lots.get_mut(id as usize)?.take()?;
        for c in self.cells(&lot) {
            self.cell[c as usize] = None;
        }
        Some(lot)
    }

    /// 边挨着 `id` 的别的地，按绕外面一圈（[`ring`]）先碰到的先后，每块一次。
    pub fn next_to(&self, id: u32) -> Vec<u32> {
        let mut out = Vec::new();
        if let Some(l) = self.get(id) {
            for c in ring(self.grid, &l) {
                if let Some(b) = self.at(c).filter(|&b| b != id && !out.contains(&b)) {
                    out.push(b);
                }
            }
        }
        out
    }

    /// 边挨着边的每一对 `(小编号, 大编号)`，每对一次，按编号排。
    pub fn touching(&self) -> Vec<(u32, u32)> {
        let mut out = Vec::new();
        for a in self.ids() {
            for c in self.rim(a) {
                if let Some(b) = self.at(c) {
                    if a < b {
                        out.push((a, b));
                    }
                }
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// 两块地之间隔几格（从外边缘量起：边挨着是 1，曼哈顿下斜角挨着是 2、切比雪夫下是 1）。
    pub fn gap(&self, a: u32, b: u32, metric: Metric) -> Option<i32> {
        let ((ax0, ay0), (ax1, ay1)) = self.corners(&self.get(a)?)?;
        let ((bx0, by0), (bx1, by1)) = self.corners(&self.get(b)?)?;
        let dx = (bx0 - ax1).max(ax0 - bx1).max(0);
        let dy = (by0 - ay1).max(ay0 - by1).max(0);
        Some(match metric {
            Metric::Manhattan => dx + dy,
            Metric::Chebyshev => dx.max(dy),
        })
    }

    /// 从 `id` 的外边缘量起，直线距离不超过 `range` 的别的地，按编号。
    pub fn within(&self, id: u32, range: i32, metric: Metric) -> Vec<u32> {
        self.ids()
            .filter(|&b| b != id && self.gap(id, b, metric).is_some_and(|d| d <= range))
            .collect()
    }

    /// 从 `id` 外面一圈出发（这一圈不花，走不进去的格不算起点），按 `g` 走到别的地外面一圈，
    /// 花费不超过 `budget` 的地和最少花多少，按编号。边挨着的地花 0（站在一圈上就到了它）。
    pub fn walk_within<G: Graph>(&self, g: &G, id: u32, budget: G::Cost) -> Vec<(u32, G::Cost)> {
        let start: Vec<usize> = self
            .rim(id)
            .into_iter()
            .map(usize::from)
            .filter(|&c| g.enter(c).is_some())
            .collect();
        let mut best: Vec<Option<G::Cost>> = vec![None; self.lots.len()];
        for (c, cost) in space::reach(g, &start, budget) {
            for n in self.grid.neighbors(c as u16) {
                if let Some(b) = self.at(n).filter(|&b| b != id) {
                    let slot = &mut best[b as usize];
                    if slot.is_none_or(|x| cost < x) {
                        *slot = Some(cost);
                    }
                }
            }
        }
        // 边挨着的地：起点那一圈就挨着它。
        for c in self.rim(id) {
            if let Some(b) = self.at(c).filter(|&b| b != id) {
                best[b as usize] = Some(G::Cost::default());
            }
        }
        best.into_iter()
            .enumerate()
            .filter_map(|(b, c)| Some((b as u32, c?)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const G: Grid = Grid { w: 8, h: 8 };

    fn lot(x: i32, y: i32, size: u8) -> Lot {
        Lot {
            at: G.idx(x, y).unwrap(),
            size,
            door: None,
        }
    }

    #[test]
    fn a_lot_covers_a_square_and_its_rim_skips_the_corners() {
        let l = Lots::new(G);
        let two = lot(1, 1, 2);
        assert_eq!(
            l.cells(&two),
            [(1, 1), (2, 1), (1, 2), (2, 2)].map(|(x, y)| G.idx(x, y).unwrap())
        );
        let rim = l.rim_of(&two);
        assert_eq!(rim.len(), 8);
        assert!(
            !rim.contains(&G.idx(0, 0).unwrap()),
            "corners are not on the rim"
        );
        // 贴边的地：外面一圈只算图里的格。
        assert_eq!(l.rim_of(&lot(0, 0, 1)).len(), 2);
    }

    #[test]
    fn placing_refuses_overlaps_the_edge_and_a_bad_door() {
        let mut l = Lots::new(G);
        let a = l.place(lot(0, 0, 3)).unwrap();
        assert_eq!(l.check(&lot(2, 2, 2)), Err(Clash::Overlap(vec![a])));
        assert_eq!(l.check(&lot(7, 7, 2)), Err(Clash::Outside));
        let mut d = lot(4, 0, 2);
        d.door = Some(G.idx(6, 0).unwrap());
        assert!(l.check(&d).is_ok());
        d.door = Some(G.idx(6, 2).unwrap());
        assert_eq!(l.check(&d), Err(Clash::Door), "a corner is not a door");
        d.door = Some(G.idx(3, 0).unwrap());
        assert!(l.check(&d).is_ok());
        let mut e = lot(3, 2, 1);
        e.door = Some(G.idx(2, 2).unwrap());
        assert_eq!(l.check(&e), Err(Clash::Door), "the door cell is taken");
        l.remove(a);
        assert!(l.check(&lot(2, 2, 2)).is_ok());
    }

    #[test]
    fn the_ring_goes_round_clockwise_and_a_cell_matches_the_grid() {
        for i in G.all() {
            let ring = ring(G, &Lot::cell(i));
            assert_eq!(ring, G.neighbors(i).collect::<Vec<_>>());
            for j in G.all() {
                assert_eq!(
                    reach(G, &Lot::cell(i), j, Metric::Manhattan),
                    Some(G.manhattan(i, j))
                );
            }
        }
        let two = lot(1, 1, 2);
        let at = |x, y| G.idx(x, y).unwrap();
        assert_eq!(
            ring(G, &two),
            vec![
                at(1, 0),
                at(2, 0),
                at(3, 1),
                at(3, 2),
                at(2, 3),
                at(1, 3),
                at(0, 2),
                at(0, 1)
            ]
        );
        assert_eq!(reach(G, &two, at(2, 2), Metric::Manhattan), Some(0));
        assert_eq!(reach(G, &two, at(4, 4), Metric::Chebyshev), Some(2));
    }

    #[test]
    fn gaps_are_measured_from_the_outer_edge() {
        let mut l = Lots::new(G);
        let core = l.place(lot(0, 0, 3)).unwrap();
        let side = l.place(lot(3, 0, 2)).unwrap();
        let diag = l.place(lot(3, 3, 1)).unwrap();
        let far = l.place(lot(6, 6, 2)).unwrap();
        assert_eq!(l.gap(core, side, Metric::Manhattan), Some(1));
        assert_eq!(l.gap(core, diag, Metric::Manhattan), Some(2));
        assert_eq!(l.gap(core, diag, Metric::Chebyshev), Some(1));
        assert_eq!(l.within(core, 1, Metric::Chebyshev), vec![side, diag]);
        assert_eq!(l.within(core, 1, Metric::Manhattan), vec![side]);
        assert!(!l.within(core, 2, Metric::Chebyshev).contains(&far));
    }
}
