//! 现成的方格图（空间的扩展件，可选）：把一张方格图接到 [`Graph`] 上，游戏只说每格能不能进、
//! 进去花多少。四方向或八方向；八方向时斜着走要两边的直格都进得去（不切墙角），斜走和直走花
//! 一样多（按切比雪夫量，和 [`Metric::Chebyshev`](crate::rules::space::grid::Metric) 一致）。

use super::Graph;
use crate::rules::space::grid::{Cell, Grid};

/// 走一步能去哪些格。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Steps {
    /// 上下左右。
    Four,
    /// 再加四个斜角。
    Eight,
}

/// 一张方格图：`enter(格)` 是走进这一格的花费，走不进是 `None`；`cross(甲, 乙)` 是相邻两格之间
/// 那条边能不能过（墙放在格子边上的游戏用，[`with_edges`](Floor::with_edges)），不给就是都能过。
pub struct Floor<F, E = fn(Cell, Cell) -> bool> {
    pub grid: Grid,
    pub steps: Steps,
    pub enter: F,
    pub cross: E,
}

fn open_edge(_: Cell, _: Cell) -> bool {
    true
}

impl<F: Fn(Cell) -> Option<u32>> Floor<F> {
    pub fn new(grid: Grid, steps: Steps, enter: F) -> Self {
        Floor {
            grid,
            steps,
            enter,
            cross: open_edge,
        }
    }
}

impl<F: Fn(Cell) -> Option<u32>, E> Floor<F, E> {
    /// 换上“两格之间那条边能不能过”（要对称：甲到乙能过，乙到甲也能过）。
    pub fn with_edges<E2: Fn(Cell, Cell) -> bool>(self, cross: E2) -> Floor<F, E2> {
        Floor {
            grid: self.grid,
            steps: self.steps,
            enter: self.enter,
            cross,
        }
    }

    fn open(&self, c: Cell) -> bool {
        (self.enter)(c).is_some()
    }
}

impl<F: Fn(Cell) -> Option<u32>, E: Fn(Cell, Cell) -> bool> Graph for Floor<F, E> {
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
                    return (self.cross)(u, n);
                }
                // 斜走：两边的直格都要进得去，绕过去的四条边也都要能过（不切墙角）。
                let (Some(a), Some(b)) = (g.idx(nx, y), g.idx(x, ny)) else {
                    return false;
                };
                self.open(a)
                    && self.open(b)
                    && (self.cross)(u, a)
                    && (self.cross)(a, n)
                    && (self.cross)(u, b)
                    && (self.cross)(b, n)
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

    #[test]
    fn walls_on_edges_block_steps_but_doors_do_not() {
        // 3×3 全是空地，中间一列和右边一列之间有一道竖墙（x=1 和 x=2 之间），只在最下面留门。
        let g = Grid { w: 3, h: 3 };
        let cross = move |a: Cell, b: Cell| {
            let ((ax, ay), (bx, by)) = (g.xy(a), g.xy(b));
            !(ay == by && ax.min(bx) == 1 && bx.max(ax) == 2 && ay != 2)
        };
        let open = |_: Cell| Some(1);
        let four = Floor::new(g, Steps::Four, open).with_edges(cross);
        let (a, b) = (g.idx(1, 0).unwrap(), g.idx(2, 0).unwrap());
        // 隔着墙一步不能过，要绕到下面的门：下、下、右、上、上。
        assert_eq!(shortest(&four, &[a as usize], b as usize).unwrap().len(), 6);
        let eight = Floor::new(g, Steps::Eight, open).with_edges(cross);
        // 斜着也切不过墙角。
        let path = shortest(&eight, &[a as usize], b as usize).unwrap();
        for w in path.windows(2) {
            assert!(
                cross(w[0] as Cell, w[1] as Cell) || {
                    let ((px, _), (qx, _)) = (g.xy(w[0] as Cell), g.xy(w[1] as Cell));
                    px == qx
                }
            );
        }
        assert!(path.len() > 2);
        // 不给边就是都能过，和以前一样。
        let plain = Floor::new(g, Steps::Four, open);
        assert_eq!(
            shortest(&plain, &[a as usize], b as usize).unwrap().len(),
            2
        );
    }
}
