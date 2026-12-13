//! 范围形状（空间的扩展件，可选）：一招打到哪些格。和视线互不依赖：要“墙后打不到”就把结果
//! 再用 [`sight::clear`](super::sight::clear) 筛一遍。
//!
//! 每种形状从“出手的格子”量起，要方向的（直线、扇形）朝着“瞄的那一格”。结果按格子编号排，
//! 不含出手的格子本身（打自己另说）。

use crate::rules::space::grid::{Cell, Grid, Metric};
use serde::{Deserialize, Serialize};

/// 一种范围。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "t")]
pub enum Area {
    /// 只有瞄的那一格。
    Cell,
    /// 以瞄的那一格为圆心、`r` 以内（爆炸、范围法术）。
    Burst { r: i32, metric: Metric },
    /// 自己周围、`r` 以内（横扫、光环）。
    Around { r: i32, metric: Metric },
    /// 自己周围恰好 `r` 那一圈。
    Ring { r: i32, metric: Metric },
    /// 朝瞄的那一格的直线，从身边起 `len` 格（穿透、吐息成一条）。
    Beam { len: i32 },
    /// 朝瞄的那一格张开的扇形（左右各四十五度以内），`r` 以内（吐息、霰弹）。
    Cone { r: i32, metric: Metric },
}

/// `from` 朝 `aim` 出手，`area` 打到的格子。
pub fn cells(grid: Grid, from: Cell, aim: Cell, area: Area) -> Vec<Cell> {
    let mut out: Vec<Cell> = match area {
        Area::Cell => vec![aim],
        Area::Burst { r, metric } => boxed(grid, aim, r)
            .filter(|&c| grid.dist(aim, c, metric) <= r)
            .collect(),
        Area::Around { r, metric } => boxed(grid, from, r)
            .filter(|&c| grid.dist(from, c, metric) <= r)
            .collect(),
        Area::Ring { r, metric } => boxed(grid, from, r)
            .filter(|&c| grid.dist(from, c, metric) == r)
            .collect(),
        Area::Beam { len } => {
            if aim == from {
                return Vec::new();
            }
            // 把方向延长到够长，再沿直线取前 len 格。
            let (fx, fy) = grid.xy(from);
            let (ax, ay) = grid.xy(aim);
            let (dx, dy) = (ax - fx, ay - fy);
            let k = len.max(1);
            let far = |p: i32, d: i32, lim: i32| (p + d * k).clamp(0, lim - 1);
            let end = grid
                .idx(far(fx, dx, grid.w), far(fy, dy, grid.h))
                .expect("clamped onto the grid");
            let mut l = grid.line(from, end);
            l.remove(0);
            l.truncate(len.max(0) as usize);
            l
        }
        Area::Cone { r, metric } => {
            let (fx, fy) = grid.xy(from);
            let (ax, ay) = grid.xy(aim);
            let (vx, vy) = ((ax - fx) as i64, (ay - fy) as i64);
            if (vx, vy) == (0, 0) {
                return Vec::new();
            }
            boxed(grid, from, r)
                .filter(|&c| {
                    let (cx, cy) = grid.xy(c);
                    let (dx, dy) = ((cx - fx) as i64, (cy - fy) as i64);
                    let dot = dx * vx + dy * vy;
                    // 夹角不超过四十五度：dot > 0 且 2·dot² ≥ |d|²·|v|²。
                    grid.dist(from, c, metric) <= r
                        && dot > 0
                        && 2 * dot * dot >= (dx * dx + dy * dy) * (vx * vx + vy * vy)
                })
                .collect()
        }
    };
    out.retain(|&c| c != from);
    out.sort_unstable();
    out
}

/// 离 `c` 横竖都不超过 `r` 的格子，按编号从小到大。两种距离尺下 `r` 以内的格子都在这个框里，
/// 所以各种形状只看框里的，不扫整张图。
fn boxed(grid: Grid, c: Cell, r: i32) -> impl Iterator<Item = Cell> {
    let (cx, cy) = grid.xy(c);
    let r = r.max(-1);
    let xs = (cx - r).max(0)..(cx + r + 1).min(grid.w);
    ((cy - r).max(0)..(cy + r + 1).min(grid.h))
        .flat_map(move |y| xs.clone().map(move |x| (y * grid.w + x) as Cell))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_cover_what_they_say() {
        let g = Grid { w: 9, h: 9 };
        let mid = g.idx(4, 4).unwrap();
        let east = g.idx(6, 4).unwrap();
        assert_eq!(cells(g, mid, east, Area::Cell), vec![east]);
        let ring = cells(
            g,
            mid,
            mid,
            Area::Ring {
                r: 1,
                metric: Metric::Chebyshev,
            },
        );
        assert_eq!(ring.len(), 8);
        let around = cells(
            g,
            mid,
            mid,
            Area::Around {
                r: 1,
                metric: Metric::Manhattan,
            },
        );
        assert_eq!(around.len(), 4);
        let burst = cells(
            g,
            mid,
            east,
            Area::Burst {
                r: 1,
                metric: Metric::Manhattan,
            },
        );
        assert_eq!(burst.len(), 5);
        let line = cells(g, mid, east, Area::Beam { len: 3 });
        assert_eq!(
            line,
            vec![
                g.idx(5, 4).unwrap(),
                g.idx(6, 4).unwrap(),
                g.idx(7, 4).unwrap()
            ]
        );
        // 往东的扇形：只在东边，正东那一列都在，正北不在。
        let cone = cells(
            g,
            mid,
            east,
            Area::Cone {
                r: 2,
                metric: Metric::Chebyshev,
            },
        );
        assert!(cone.contains(&g.idx(6, 4).unwrap()) && cone.contains(&g.idx(6, 6).unwrap()));
        assert!(!cone.contains(&g.idx(4, 2).unwrap()) && !cone.contains(&g.idx(3, 4).unwrap()));
        assert!(cone.iter().all(|&c| g.xy(c).0 > 4));
    }
}
