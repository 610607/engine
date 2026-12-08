//! Board geometry: a rectangular grid of square tiles, 4-neighbour adjacency. The grid does not
//! know its own size or where anything sits on it; the size is game data (`data::board`).

use serde::{Deserialize, Serialize};

/// 格子编号（一行一行从左上数）。全引擎统一用这一种（#440）。
pub type Cell = u32;

/// A `w`×`h` grid, tiles numbered row by row from the top-left (`y * w + x`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grid {
    pub w: i32,
    pub h: i32,
}

impl Grid {
    /// How many tiles.
    #[inline]
    pub fn tiles(self) -> usize {
        (self.w * self.h) as usize
    }

    /// Every tile index, in order.
    #[inline]
    pub fn all(self) -> std::ops::Range<Cell> {
        0..self.tiles() as Cell
    }

    #[inline]
    pub fn xy(self, i: Cell) -> (i32, i32) {
        let i = i as i32;
        (i % self.w, i / self.w)
    }

    #[inline]
    pub fn idx(self, x: i32, y: i32) -> Option<Cell> {
        if (0..self.w).contains(&x) && (0..self.h).contains(&y) {
            Some((y * self.w + x) as Cell)
        } else {
            None
        }
    }

    /// Chebyshev distance from `center`, in rings: 0 at `center`.
    #[inline]
    pub fn ring(self, center: Cell, i: Cell) -> i32 {
        let (cx, cy) = self.xy(center);
        let (x, y) = self.xy(i);
        (x - cx).abs().max((y - cy).abs())
    }

    /// The largest ring any tile is at, seen from `center`.
    pub fn max_ring(self, center: Cell) -> i32 {
        let (cx, cy) = self.xy(center);
        cx.max(self.w - 1 - cx).max(cy).max(self.h - 1 - cy)
    }

    pub fn neighbors(self, i: Cell) -> impl Iterator<Item = Cell> {
        let (x, y) = self.xy(i);
        [(0, -1), (1, 0), (0, 1), (-1, 0)]
            .into_iter()
            .filter_map(move |(dx, dy)| self.idx(x + dx, y + dy))
    }

    pub fn adjacent(self, a: Cell, b: Cell) -> bool {
        self.manhattan(a, b) == 1
    }

    pub fn manhattan(self, a: Cell, b: Cell) -> i32 {
        let (ax, ay) = self.xy(a);
        let (bx, by) = self.xy(b);
        (ax - bx).abs() + (ay - by).abs()
    }

    /// The eight cells around `i` (sides first, in the order of [`Grid::neighbors`], then the
    /// corners clockwise from the top right), cut at the edges.
    pub fn neighbors8(self, i: Cell) -> impl Iterator<Item = Cell> {
        let (x, y) = self.xy(i);
        [
            (0, -1),
            (1, 0),
            (0, 1),
            (-1, 0),
            (1, -1),
            (1, 1),
            (-1, 1),
            (-1, -1),
        ]
        .into_iter()
        .filter_map(move |(dx, dy)| self.idx(x + dx, y + dy))
    }

    /// Straight-line distance between two cells by `metric`.
    pub fn dist(self, a: Cell, b: Cell, metric: Metric) -> i32 {
        let (ax, ay) = self.xy(a);
        let (bx, by) = self.xy(b);
        let (dx, dy) = ((ax - bx).abs(), (ay - by).abs());
        match metric {
            Metric::Manhattan => dx + dy,
            Metric::Chebyshev => dx.max(dy),
        }
    }

    /// The cells on the straight line from `a` to `b`, both ends included, each step to one of
    /// the eight neighbours. The same cells whichever end it starts from (the line from `b` is
    /// this one reversed), so “`a` sees `b`” and “`b` sees `a`” always agree.
    pub fn line(self, a: Cell, b: Cell) -> Vec<Cell> {
        if a > b {
            let mut l = self.line(b, a);
            l.reverse();
            return l;
        }
        let (x0, y0) = self.xy(a);
        let (x1, y1) = self.xy(b);
        let n = (x1 - x0).abs().max((y1 - y0).abs());
        (0..=n)
            .map(|t| {
                // Rounded to the nearest cell, halves away from `a` (integer only).
                let at = |p0: i32, p1: i32| {
                    if n == 0 {
                        return p0;
                    }
                    let num = 2 * (p0 * n + (p1 - p0) * t) + n;
                    num.div_euclid(2 * n)
                };
                self.idx(at(x0, x1), at(y0, y1))
                    .expect("a line stays on the grid")
            })
            .collect()
    }

    /// Short human label like "E3" (column letter + row number), used in logs and UI.
    pub fn label(self, i: Cell) -> String {
        let (x, y) = self.xy(i);
        format!("{}{}", Grid::col(x), y + 1)
    }

    /// The letter of column `x`: `A`–`Z`, then `a`–`z` for wider grids.
    pub fn col(x: i32) -> char {
        match x {
            0..26 => (b'A' + x as u8) as char,
            26..52 => (b'a' + (x - 26) as u8) as char,
            _ => '?',
        }
    }
}

/// How a straight distance is counted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Metric {
    /// Steps across and down (a diagonal counts two).
    Manhattan,
    /// Rings outward (a diagonal counts one).
    Chebyshev,
}

#[cfg(test)]
mod tests {
    use super::*;

    const G: Grid = Grid { w: 5, h: 3 };

    /// 256×256 以上的图格子编号不会溢出（#440）。
    #[test]
    fn big_grids_number_every_tile() {
        let g = Grid { w: 300, h: 300 };
        assert_eq!(g.all().len(), 90_000);
        let last = g.all().last().unwrap();
        assert_eq!(g.xy(last), (299, 299));
        assert_eq!(g.idx(299, 299), Some(last));
    }

    #[test]
    fn index_round_trip() {
        for i in G.all() {
            let (x, y) = G.xy(i);
            assert_eq!(G.idx(x, y), Some(i));
        }
        assert_eq!(G.idx(5, 0), None);
        assert_eq!(G.idx(0, 3), None);
    }

    #[test]
    fn rings_and_neighbours() {
        let c = G.idx(2, 1).unwrap();
        assert_eq!(G.ring(c, c), 0);
        assert_eq!(G.ring(c, 0), 2);
        assert_eq!(G.max_ring(c), 2);
        assert_eq!(G.neighbors(0).count(), 2);
        assert_eq!(G.neighbors(c).count(), 4);
        assert!(G.adjacent(c, c + 1));
        assert!(!G.adjacent(c, c + G.w as Cell + 1));
    }

    #[test]
    fn lines_are_the_same_from_either_end_and_step_to_neighbours() {
        let g = Grid { w: 9, h: 7 };
        for a in g.all() {
            for b in g.all() {
                let l = g.line(a, b);
                assert_eq!((l[0], *l.last().unwrap()), (a, b));
                let mut back = g.line(b, a);
                back.reverse();
                assert_eq!(l, back, "{a} {b}");
                for w in l.windows(2) {
                    assert!(g.neighbors8(w[0]).any(|n| n == w[1]), "{a} {b}");
                }
                assert_eq!(l.len() as i32, g.dist(a, b, Metric::Chebyshev) + 1);
            }
        }
    }

    #[test]
    fn labels() {
        assert_eq!(G.label(0), "A1");
        assert_eq!(G.label(G.idx(4, 2).unwrap()), "E3");
    }
}
