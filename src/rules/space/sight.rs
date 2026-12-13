//! 视线和视野（空间的扩展件，可选）。游戏说每格挡不挡视线（墙、关着的门、浓雾）；要高低的
//! 游戏再说每格多高，不说就是一马平川。
//!
//! - [`clear`]：两格之间看不看得见。看的是两格之间的直线（`Grid::line`，从哪头画都是同一条），
//!   所以“甲看得见乙”和“乙看得见甲”永远一致。两头自己挡不挡不算（站在门口的人看得见、也被看见）。
//! - 高度：视线从“这一格的高度 + 眼睛高”连到“那一格的高度 + 眼睛高”，中间哪一格比视线高就挡住。
//!   平地上（都是 0）什么都不挡；高台上的人越过矮墙看得见下面，矮墙后面蹲着的看不见远处。
//! - [`view`]：从一格看出去，某个距离之内看得见的格子（视野）。按格子编号排好。

use crate::rules::space::grid::{Cell, Grid, Metric};

/// 游戏给的：哪些格挡视线，可选地每格多高。
pub trait Opaque {
    /// 这一格挡不挡视线（不论高低）。
    fn blocks(&self, cell: Cell) -> bool;
    /// 这一格多高（地面、台子、矮墙）。不给就是平地。
    fn height(&self, _cell: Cell) -> i32 {
        0
    }
    /// 眼睛比脚下高多少。
    fn eye(&self) -> i32 {
        1
    }
    /// 相邻两格（直的）之间那条边挡不挡视线（墙放在格子边上的游戏）。不给就是都不挡。
    fn between(&self, _a: Cell, _b: Cell) -> bool {
        false
    }
}

/// 视线从 `a` 走一步到相邻（含斜角）的 `b` 时有没有被边挡住：直走看两格之间的边；斜走要两条
/// 拐角路线都被挡才算挡（从墙角缝里看得过去）。
fn step_blocked(grid: Grid, a: Cell, b: Cell, o: &impl Opaque) -> bool {
    let ((ax, ay), (bx, by)) = (grid.xy(a), grid.xy(b));
    if ax == bx || ay == by {
        return o.between(a, b);
    }
    let route = |m: Option<Cell>| m.is_none_or(|m| o.between(a, m) || o.between(m, b));
    route(grid.idx(bx, ay)) && route(grid.idx(ax, by))
}

/// 只挡墙、没有高低的现成写法：`blocks` 一个函数就够。
pub struct Walls<F>(pub F);

impl<F: Fn(Cell) -> bool> Opaque for Walls<F> {
    fn blocks(&self, cell: Cell) -> bool {
        (self.0)(cell)
    }
}

/// `a` 和 `b` 之间看不看得见。
pub fn clear(grid: Grid, a: Cell, b: Cell, o: &impl Opaque) -> bool {
    // 直线总从编号小的一头画（`Grid::line` 的画法），逐格算，不先存成一串。视线高度是一条直线，
    // 从哪头算都一样。
    let (p, q) = if a <= b { (a, b) } else { (b, a) };
    let (x0, y0) = grid.xy(p);
    let (x1, y1) = grid.xy(q);
    let n = (x1 - x0).abs().max((y1 - y0).abs());
    if n == 0 {
        return true;
    }
    if n == 1 {
        return !step_blocked(grid, p, q, o);
    }
    let ep = (o.height(p) + o.eye()) as i64;
    let eq = (o.height(q) + o.eye()) as i64;
    let at = |p0: i32, p1: i32, t: i32| (2 * (p0 * n + (p1 - p0) * t) + n).div_euclid(2 * n);
    let n64 = n as i64;
    let cell = |t: i32| {
        grid.idx(at(x0, x1, t), at(y0, y1, t))
            .expect("a line stays on the grid")
    };
    (1..n).all(|t| {
        let c = cell(t);
        // 视线在这一格的高度是 ep + (eq - ep) * t / n；乘过去比，不用除法。
        !o.blocks(c) && (o.height(c) as i64) * n64 <= ep * n64 + (eq - ep) * t as i64
    }) && (0..n).all(|t| !step_blocked(grid, cell(t), cell(t + 1), o))
}

/// 从 `from` 看出去，距离 `radius` 以内（按 `metric` 量）看得见的格子，按编号排。只看以 `from`
/// 为中心、边长 `2 * radius + 1` 的方块里的格子。
pub fn view(grid: Grid, from: Cell, radius: i32, metric: Metric, o: &impl Opaque) -> Vec<Cell> {
    let (cx, cy) = grid.xy(from);
    let r = radius.max(-1);
    let mut out = Vec::new();
    for y in (cy - r).max(0)..=(cy + r).min(grid.h - 1) {
        for x in (cx - r).max(0)..=(cx + r).min(grid.w - 1) {
            let c = grid.idx(x, y).expect("inside the grid");
            if grid.dist(from, c, metric) <= radius && clear(grid, from, c, o) {
                out.push(c);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Map {
        g: Grid,
        wall: Vec<Cell>,
        high: Vec<(Cell, i32)>,
    }

    impl Opaque for Map {
        fn blocks(&self, c: Cell) -> bool {
            self.wall.contains(&c)
        }
        fn height(&self, c: Cell) -> i32 {
            self.high.iter().find(|h| h.0 == c).map_or(0, |h| h.1)
        }
    }

    #[test]
    fn sight_is_mutual_and_walls_hide() {
        let g = Grid { w: 7, h: 5 };
        let m = Map {
            g,
            wall: vec![
                g.idx(3, 1).unwrap(),
                g.idx(3, 2).unwrap(),
                g.idx(3, 3).unwrap(),
            ],
            high: vec![],
        };
        for a in g.all() {
            for b in g.all() {
                assert_eq!(clear(g, a, b, &m), clear(g, b, a, &m), "{a} {b}");
            }
        }
        let left = g.idx(1, 2).unwrap();
        assert!(!clear(m.g, left, g.idx(5, 2).unwrap(), &m));
        assert!(clear(m.g, left, g.idx(1, 4).unwrap(), &m));
        let seen = view(g, left, 6, Metric::Chebyshev, &m);
        assert!(seen.contains(&left) && !seen.contains(&g.idx(5, 2).unwrap()));
        // 没有墙的图上，视野就是范围。
        let open = Walls(|_| false);
        let all = view(g, left, 2, Metric::Manhattan, &open);
        assert_eq!(
            all.len(),
            g.all().filter(|&c| g.manhattan(left, c) <= 2).count()
        );
    }

    #[test]
    fn height_lets_you_look_over_a_low_wall() {
        // 一排：高台(0) . 矮墙(2) . 平地(4)
        let g = Grid { w: 5, h: 1 };
        let low_wall = (2u32, 1);
        let flat = Map {
            g,
            wall: vec![],
            high: vec![low_wall],
        };
        // 平地上两人隔着矮墙看不见（矮墙高 1，视线高 1……等高不挡，再高一点就挡）。
        let taller = Map {
            g,
            wall: vec![],
            high: vec![(2, 2)],
        };
        assert!(clear(g, 0, 4, &flat));
        assert!(!clear(g, 0, 4, &taller));
        // 站上高台（高 2）就越过去了。
        let up = Map {
            g,
            wall: vec![],
            high: vec![(2, 2), (0, 2)],
        };
        assert!(clear(g, 0, 4, &up) && clear(g, 4, 0, &up));
    }

    struct Fence {
        g: Grid,
    }

    impl Opaque for Fence {
        fn blocks(&self, _: Cell) -> bool {
            false
        }
        // x=1 和 x=2 之间一道竖墙，整列。
        fn between(&self, a: Cell, b: Cell) -> bool {
            let ((ax, _), (bx, _)) = (self.g.xy(a), self.g.xy(b));
            ax.min(bx) == 1 && ax.max(bx) == 2
        }
    }

    #[test]
    fn walls_on_edges_hide_both_ways() {
        let g = Grid { w: 4, h: 3 };
        let f = Fence { g };
        let (a, b) = (g.idx(1, 1).unwrap(), g.idx(2, 1).unwrap());
        assert!(!clear(g, a, b, &f) && !clear(g, b, a, &f));
        assert!(!clear(g, g.idx(0, 0).unwrap(), g.idx(3, 2).unwrap(), &f));
        assert!(clear(g, g.idx(0, 0).unwrap(), g.idx(1, 2).unwrap(), &f));
        for p in g.all() {
            for q in g.all() {
                assert_eq!(clear(g, p, q, &f), clear(g, q, p, &f));
            }
        }
    }
}
