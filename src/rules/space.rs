//! 空间（#203）：在一张图上找路，不认识任何一张地图。
//!
//! 游戏只回答三件事（[`Graph`]）：一共几个点、一个点挨着哪些点、走进一个点花多少（走不进去
//! 就是 `None`，迷雾、屏障、别人占着的路都在这里说）。这里给两种查询：
//!
//! - [`shortest`]：从几个起点之一走到目标，花得最少的一条路；
//! - [`reach`]：从起点出发，花费不超过预算能到哪些点（战棋问“四点移动力能走到哪”）。
//!
//! 花费是游戏自己的类型，只要能相加、能比大小（比如“先少打仗，再少走”是一对数，按字典序比）。
//! 花得一样时取下标小的点先定下来，所以同一张图永远找出同一条路。

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::ops::Add;

/// 一张图：点用 `0..size()` 的下标。
pub trait Graph {
    /// 走一步的花费，加起来是一条路的花费；先比大小的放前面（派生的 `Ord` 按字段顺序比）。
    type Cost: Copy + Ord + Add<Output = Self::Cost> + Default;

    /// 点的个数。
    fn size(&self) -> usize;

    /// 挨着 `u` 的点。
    fn neighbors(&self, u: usize) -> impl Iterator<Item = usize>;

    /// 走进 `v` 的花费；走不进去是 `None`。
    fn enter(&self, v: usize) -> Option<Self::Cost>;
}

/// 从起点出发，按花费由小到大定下每个能到的点（花费一样，下标小的先定）。`start` 是每个起点
/// 和到它为止已经花了多少；`stop` 在定下某个点时返回 true 就停。返回每个点的花费和上一个点。
fn settle<G: Graph>(
    g: &G,
    start: impl IntoIterator<Item = (usize, G::Cost)>,
    mut stop: impl FnMut(usize, G::Cost) -> bool,
) -> (Vec<Option<G::Cost>>, Vec<Option<usize>>) {
    let n = g.size();
    let mut best: Vec<Option<G::Cost>> = vec![None; n];
    let mut prev: Vec<Option<usize>> = vec![None; n];
    let mut heap = BinaryHeap::new();
    for (v, cost) in start {
        if best[v].is_none_or(|b| cost < b) {
            best[v] = Some(cost);
            prev[v] = None;
            heap.push(Reverse((cost, v)));
        }
    }
    while let Some(Reverse((cost, u))) = heap.pop() {
        if best[u] != Some(cost) {
            continue;
        }
        if stop(u, cost) {
            break;
        }
        for v in g.neighbors(u) {
            let Some(step) = g.enter(v) else { continue };
            let c = cost + step;
            if best[v].is_none_or(|b| c < b) {
                best[v] = Some(c);
                prev[v] = Some(u);
                heap.push(Reverse((c, v)));
            }
        }
    }
    (best, prev)
}

/// 从 `sources` 之一走到 `target` 花得最少的路：每个起点算已经走进去了一步（花费是走进它的
/// 花费，走不进去的起点不算），路上的点按顺序，第一个是起点，最后一个是 `target`。到不了是
/// `None`。
pub fn shortest<G: Graph>(g: &G, sources: &[usize], target: usize) -> Option<Vec<usize>> {
    let start = sources.iter().filter_map(|&v| Some((v, g.enter(v)?)));
    let (best, prev) = settle(g, start, |u, _| u == target);
    best[target]?;
    let mut out = vec![target];
    let mut at = target;
    while let Some(p) = prev[at] {
        out.push(p);
        at = p;
    }
    out.reverse();
    Some(out)
}

/// 从 `from` 出发（站着的点不花），花费不超过 `budget` 能到的点和到那里的花费，按定下的先后
/// （花费由小到大，一样时下标小的先）。起点自己在最前面。
pub fn reach<G: Graph>(g: &G, from: &[usize], budget: G::Cost) -> Vec<(usize, G::Cost)> {
    let mut out = Vec::new();
    settle(g, from.iter().map(|&v| (v, G::Cost::default())), |u, c| {
        if c > budget {
            return true;
        }
        out.push((u, c));
        false
    });
    out
}

/// 连通分量：走得进去的点（`enter` 不是 `None`）按“挨着就连着”分组，组号从 0 起按组里最小的
/// 下标排；走不进去的点是 `None`。两个点组号相同就互相走得到（不管花多少），所以问“门连没
/// 连到路网”“两处是不是一张路网”只要比组号。图不变时可以算一次存着。
pub fn components<G: Graph>(g: &G) -> Vec<Option<u32>> {
    let n = g.size();
    let mut out: Vec<Option<u32>> = vec![None; n];
    let mut next = 0u32;
    let mut stack = Vec::new();
    for s in 0..n {
        if out[s].is_some() || g.enter(s).is_none() {
            continue;
        }
        out[s] = Some(next);
        stack.push(s);
        while let Some(u) = stack.pop() {
            for v in g.neighbors(u) {
                if out[v].is_none() && g.enter(v).is_some() {
                    out[v] = Some(next);
                    stack.push(v);
                }
            }
        }
        next += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 一行五格的小路，`wall` 走不进去，`mud` 走进去花两步。
    struct Line {
        wall: Option<usize>,
        mud: Option<usize>,
    }

    impl Graph for Line {
        type Cost = u32;
        fn size(&self) -> usize {
            5
        }
        fn neighbors(&self, u: usize) -> impl Iterator<Item = usize> {
            [u.checked_sub(1), Some(u + 1).filter(|&v| v < 5)]
                .into_iter()
                .flatten()
        }
        fn enter(&self, v: usize) -> Option<u32> {
            if Some(v) == self.wall {
                None
            } else if Some(v) == self.mud {
                Some(2)
            } else {
                Some(1)
            }
        }
    }

    #[test]
    fn finds_the_way_and_stops_at_walls() {
        let open = Line {
            wall: None,
            mud: None,
        };
        assert_eq!(shortest(&open, &[1], 4), Some(vec![1, 2, 3, 4]));
        let walled = Line {
            wall: Some(2),
            mud: None,
        };
        assert_eq!(shortest(&walled, &[1], 4), None);
        assert_eq!(shortest(&walled, &[3, 1], 4), Some(vec![3, 4]));
    }

    #[test]
    fn reach_keeps_to_the_budget() {
        let g = Line {
            wall: None,
            mud: Some(2),
        };
        // 0 起步：1 花 1，2 是泥地再花 2（共 3），3 共 4。
        assert_eq!(reach(&g, &[0], 3), vec![(0, 0), (1, 1), (2, 3)]);
        assert_eq!(reach(&g, &[0], 0), vec![(0, 0)]);
    }
}
