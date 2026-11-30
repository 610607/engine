//! Board geometry: a rectangular grid of square tiles, 4-neighbour adjacency. The grid does not
//! know its own size or where anything sits on it; the size is game data (`data::board`).

use serde::{Deserialize, Serialize};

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
    pub fn all(self) -> std::ops::Range<u16> {
        0..self.tiles() as u16
    }

    #[inline]
    pub fn xy(self, i: u16) -> (i32, i32) {
        let i = i as i32;
        (i % self.w, i / self.w)
    }

    #[inline]
    pub fn idx(self, x: i32, y: i32) -> Option<u16> {
        if (0..self.w).contains(&x) && (0..self.h).contains(&y) {
            Some((y * self.w + x) as u16)
        } else {
            None
        }
    }

    /// Chebyshev distance from `center`, in rings: 0 at `center`.
    #[inline]
    pub fn ring(self, center: u16, i: u16) -> i32 {
        let (cx, cy) = self.xy(center);
        let (x, y) = self.xy(i);
        (x - cx).abs().max((y - cy).abs())
    }

    /// The largest ring any tile is at, seen from `center`.
    pub fn max_ring(self, center: u16) -> i32 {
        let (cx, cy) = self.xy(center);
        cx.max(self.w - 1 - cx).max(cy).max(self.h - 1 - cy)
    }

    pub fn neighbors(self, i: u16) -> impl Iterator<Item = u16> {
        let (x, y) = self.xy(i);
        [(0, -1), (1, 0), (0, 1), (-1, 0)]
            .into_iter()
            .filter_map(move |(dx, dy)| self.idx(x + dx, y + dy))
    }

    pub fn adjacent(self, a: u16, b: u16) -> bool {
        self.manhattan(a, b) == 1
    }

    pub fn manhattan(self, a: u16, b: u16) -> i32 {
        let (ax, ay) = self.xy(a);
        let (bx, by) = self.xy(b);
        (ax - bx).abs() + (ay - by).abs()
    }

    /// Short human label like "E3" (column letter + row number), used in logs and UI.
    pub fn label(self, i: u16) -> String {
        let (x, y) = self.xy(i);
        let col = (b'A' + x as u8) as char;
        format!("{}{}", col, y + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const G: Grid = Grid { w: 5, h: 3 };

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
        assert!(!G.adjacent(c, c + G.w as u16 + 1));
    }

    #[test]
    fn labels() {
        assert_eq!(G.label(0), "A1");
        assert_eq!(G.label(G.idx(4, 2).unwrap()), "E3");
    }
}
