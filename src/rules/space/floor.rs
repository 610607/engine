//! 现成的方格图（空间的扩展件，可选）：把一张方格图接到 [`Graph`] 上，游戏只说每格能不能进、
//! 进去花多少。四方向或八方向；八方向时斜着走要两边的直格都进得去（不切墙角），斜走和直走花
//! 一样多（按切比雪夫量，和 [`Metric::Chebyshev`](crate::kernel::geom::Metric) 一致）。

use super::Graph;
use crate::kernel::geom::{Cell, Grid};

/// 走一步能去哪些格。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Steps {
    /// 上下左右。
    Four,
    /// 再加四个斜角。
    Eight,
}

/// 一张方格图：`enter(格)` 是走进这一格的花费，走不进是 `None`。
pub struct Floor<F> {
    pub grid: Grid,
    pub steps: Steps,
    pub enter: F,
}

impl<F: Fn(Cell) -> Option<u32>> Floor<F> {
    pub fn new(grid: Grid, steps: Steps, enter: F) -> Self {
        Floor { grid, steps, enter }
    }

    fn open(&self, c: Cell) -> bool {
        (self.enter)(c).is_some()
    }
}

impl<F: Fn(Cell) -> Option<u32>> Graph for Floor<F> {
    type Cost = u32;

    fn size(&self) -> usize {
        self.grid.tiles()
    }

    fn neighbors(&self, u: usize) -> impl Iterator<Item = usize> {
        let g = self.grid;
        let u = u as Cell;
        let (x, y) = g.xy(u);
        let eight = self.steps == Steps::Eight;
        g.neighbors8(u)
            .filter(move |&n| {
                let (nx, ny) = g.xy(n);
                eight || nx == x || ny == y
            })
            .filter(move |&n| {
                let (nx, ny) = g.xy(n);
                if nx == x || ny == y {
                    return true;
                }
                // 斜走：两边的直格都要进得去。
                let side_a = g.idx(nx, y).is_some_and(|c| self.open(c));
                let side_b = g.idx(x, ny).is_some_and(|c| self.open(c));
                side_a && side_b
            })
            .map(|c| c as usize)
    }

    fn enter(&self, v: usize) -> Option<u32> {
        (self.enter)(v as Cell)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::space::{reach, shortest};

    // 5×3，中间一列是墙，只在最下面开一个口：
    //   . . # . .
    //   . . # . .
    //   . . . . .
    fn wall(g: Grid) -> impl Fn(Cell) -> Option<u32> {
        move |c| {
            let (x, y) = g.xy(c);
            (x != 2 || y == 2).then_some(1)
        }
    }

    #[test]
    fn four_and_eight_steps_go_round_the_wall_without_cutting_corners() {
        let g = Grid { w: 5, h: 3 };
        let (a, b) = (g.idx(0, 0).unwrap(), g.idx(4, 0).unwrap());
        let four = Floor::new(g, Steps::Four, wall(g));
        assert_eq!(shortest(&four, &[a as usize], b as usize).unwrap().len(), 9);
        let eight = Floor::new(g, Steps::Eight, wall(g));
        let path = shortest(&eight, &[a as usize], b as usize).unwrap();
        assert_eq!(path.len(), 7);
        for w in path.windows(2) {
            let (p, q) = (w[0] as Cell, w[1] as Cell);
            let ((px, py), (qx, qy)) = (g.xy(p), g.xy(q));
            if px != qx && py != qy {
                assert!(wall(g)(g.idx(qx, py).unwrap()).is_some());
                assert!(wall(g)(g.idx(px, qy).unwrap()).is_some());
            }
        }
        // 墙挡着的“传播”：从左上角出发三步之内到不了墙那边。
        let near = reach(&four, &[a as usize], 3);
        assert!(near.iter().all(|&(c, _)| g.xy(c as Cell).0 < 2));
    }
}
