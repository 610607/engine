//! 空间（#203）：在一张图上找路，不认识任何一张地图。
//!
//! 游戏只回答三件事（[`Graph`]）：一共几个点、一个点挨着哪些点、走进一个点花多少（走不进去
//! 就是 `None`，迷雾、屏障、别人占着的路都在这里说）。这里给两种查询：
//!
//! - [`shortest`]：从几个起点之一走到目标，花得最少的一条路；
//! - [`reach`]：从起点出发，花费不超过预算能到哪些点（战棋问“四点移动力能走到哪”）；
//! - [`breadth`]：不看花费、一层层往外找，找到第一个满足条件的点就停（“朝最近的暗格走一步”
//!   “隔着墙走过来要几步”）。
//!
//! 花费是游戏自己的类型，只要能相加、能比大小（比如“先少打仗，再少走”是一对数，按字典序比）。
//! 花得一样时取下标小的点先定下来，所以同一张图永远找出同一条路。
//!
//! **扩展件**都是可选的：只用找路的游戏一个也不用拿，要哪样拿哪样，互相不依赖（只依赖上面的
//! 核心和方格 [`grid`]）。都只对方格图（[`grid::Grid`]）：
//!
//! | 扩展件 | 管什么 | 游戏要给什么 |
//! |---|---|---|
//! | [`floor`] | 现成的方格图：四方向或八方向走（斜走不切墙角），接上面的找路 | 每格能不能进、花多少 |
//! | [`sight`] | 视线和视野：两格之间看不看得见、从一格看出去看得见哪些格；高度可选 | 每格挡不挡视线；要高度时每格多高 |
//! | [`shape`] | 范围形状：一格、圆、一圈、直线、扇形，按距离尺算 | 起点、朝哪、形状 |
//! | [`zones`] | 站位：谁站在哪格（按列存）、这一格上有谁、附近有谁（分区查，和逐个比一样）、一格站几人；没登记格子的东西沿容器链用主人的格子 | 一格最多几人（不限可以不给） |
//!
//! 传播（声音、气味、光穿门）不另写：拿 [`floor`] 给一张“墙进不去”的图，用 [`reach`] 按预算扩散。

pub mod floor;
pub mod grid;
pub mod shape;
pub mod sight;
pub mod zones;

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

/// 找路的草稿：每个点的花费、上一个点和待办的堆。留着反复用（[`Search::reach`]、
/// [`Search::shortest`]），每次查只碰走到的点，不按整张图的大小重新分配。图大、查得勤时用它；
/// 偶尔查一次直接用 [`reach`]、[`shortest`]。结果和它们一样。
#[derive(Clone, Debug)]
pub struct Search<C> {
    /// 第几次查。`seen[v] == round` 才说明 `best[v]`、`prev[v]` 是这一次的。
    round: u32,
    seen: Vec<u32>,
    best: Vec<C>,
    prev: Vec<u32>,
    heap: BinaryHeap<Reverse<(C, usize)>>,
    out: Vec<(usize, C)>,
}

/// 没有上一个点（起点）。
const NONE: u32 = u32::MAX;

impl<C: Copy + Ord + Add<Output = C> + Default> Default for Search<C> {
    fn default() -> Self {
        Search {
            round: 0,
            seen: Vec::new(),
            best: Vec::new(),
            prev: Vec::new(),
            heap: BinaryHeap::new(),
            out: Vec::new(),
        }
    }
}

impl<C: Copy + Ord + Add<Output = C> + Default> Search<C> {
    pub fn new() -> Self {
        Self::default()
    }

    fn best(&self, v: usize) -> Option<C> {
        (self.seen[v] == self.round).then(|| self.best[v])
    }

    /// 从起点出发，按花费由小到大定下每个能到的点（花费一样，下标小的先定）。`start` 是每个起点
    /// 和到它为止已经花了多少；`stop` 在定下某个点时返回 true 就停。
    fn settle<G: Graph<Cost = C>>(
        &mut self,
        g: &G,
        start: impl IntoIterator<Item = (usize, C)>,
        mut stop: impl FnMut(usize, C) -> bool,
    ) {
        let n = g.size();
        if self.seen.len() != n || self.round == u32::MAX {
            self.seen.clear();
            self.seen.resize(n, 0);
            self.best.resize(n, C::default());
            self.prev.resize(n, NONE);
            self.round = 0;
        }
        self.round += 1;
        self.heap.clear();
        for (v, cost) in start {
            if self.best(v).is_none_or(|b| cost < b) {
                self.seen[v] = self.round;
                self.best[v] = cost;
                self.prev[v] = NONE;
                self.heap.push(Reverse((cost, v)));
            }
        }
        while let Some(Reverse((cost, u))) = self.heap.pop() {
            if self.best(u) != Some(cost) {
                continue;
            }
            if stop(u, cost) {
                break;
            }
            for v in g.neighbors(u) {
                let Some(step) = g.enter(v) else { continue };
                let c = cost + step;
                if self.best(v).is_none_or(|b| c < b) {
                    self.seen[v] = self.round;
                    self.best[v] = c;
                    self.prev[v] = u as u32;
                    self.heap.push(Reverse((c, v)));
                }
            }
        }
    }

    /// 同 [`shortest`]。
    pub fn shortest<G: Graph<Cost = C>>(
        &mut self,
        g: &G,
        sources: &[usize],
        target: usize,
    ) -> Option<Vec<usize>> {
        let start = sources.iter().filter_map(|&v| Some((v, g.enter(v)?)));
        self.settle(g, start, |u, _| u == target);
        self.best(target)?;
        let mut out = vec![target];
        let mut at = target;
        while self.prev[at] != NONE {
            at = self.prev[at] as usize;
            out.push(at);
        }
        out.reverse();
        Some(out)
    }

    /// 同 [`reach`]，结果借到下一次查之前。
    pub fn reach<G: Graph<Cost = C>>(&mut self, g: &G, from: &[usize], budget: C) -> &[(usize, C)] {
        let mut out = std::mem::take(&mut self.out);
        out.clear();
        self.settle(g, from.iter().map(|&v| (v, C::default())), |u, c| {
            if c > budget {
                return true;
            }
            out.push((u, c));
            false
        });
        self.out = out;
        &self.out
    }
}

/// 从 `sources` 之一走到 `target` 花得最少的路：每个起点算已经走进去了一步（花费是走进它的
/// 花费，走不进去的起点不算），路上的点按顺序，第一个是起点，最后一个是 `target`。到不了是
/// `None`。
pub fn shortest<G: Graph>(g: &G, sources: &[usize], target: usize) -> Option<Vec<usize>> {
    Search::new().shortest(g, sources, target)
}

/// 从 `from` 出发（站着的点不花），花费不超过 `budget` 能到的点和到那里的花费，按定下的先后
/// （花费由小到大，一样时下标小的先）。起点自己在最前面。
pub fn reach<G: Graph>(g: &G, from: &[usize], budget: G::Cost) -> Vec<(usize, G::Cost)> {
    let mut s = Search::new();
    s.reach(g, from, budget);
    s.out
}

/// 一层一层往外找的结果（[`breadth`]）：每个找到的点是从哪个点走过去的、在第几层。
#[derive(Clone, Debug)]
pub struct Breadth {
    from: usize,
    prev: Vec<Option<u32>>,
    depth: Vec<Option<u32>>,
}

impl Breadth {
    /// `v` 在第几层（起点是 0）；没找到是 `None`。
    pub fn depth(&self, v: usize) -> Option<u32> {
        self.depth[v]
    }

    /// 从起点去 `v` 走的第一步；`v` 是起点或没找到时是 `None`。
    pub fn first_step(&self, v: usize) -> Option<usize> {
        self.depth[v]?;
        let mut c = v;
        loop {
            let p = self.prev[c]? as usize;
            if p == self.from {
                return Some(c);
            }
            c = p;
        }
    }
}

/// 从 `from` 一层一层往外找（每走一步算一层，不看花费，只看进不进得去；同一层按图给邻点的
/// 先后）：每找到一个新点调 `found(点, 第几层)`，返回 `true` 就停下，返回这个点。起点自己不问
/// （要问的话游戏先问）。“走到最近的满足条件的格子的第一步”“隔着墙走过来要几步”都是它。
pub fn breadth<G: Graph>(
    g: &G,
    from: usize,
    mut found: impl FnMut(usize, u32) -> bool,
) -> (Breadth, Option<usize>) {
    let n = g.size();
    let mut b = Breadth {
        from,
        prev: vec![None; n],
        depth: vec![None; n],
    };
    b.depth[from] = Some(0);
    let mut queue = std::collections::VecDeque::from([from]);
    while let Some(u) = queue.pop_front() {
        let d = b.depth[u].unwrap_or(0) + 1;
        for v in g.neighbors(u) {
            if b.depth[v].is_some() || g.enter(v).is_none() {
                continue;
            }
            b.depth[v] = Some(d);
            b.prev[v] = Some(u as u32);
            if found(v, d) {
                return (b, Some(v));
            }
            queue.push_back(v);
        }
    }
    (b, None)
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

    /// 一块草稿反复用，和每次新开一块查出来的一样（换了图的大小也行）。
    #[test]
    fn a_reused_search_matches_a_fresh_one() {
        struct Walls {
            w: usize,
            cost: Vec<Option<u32>>,
        }
        impl Graph for Walls {
            type Cost = u32;
            fn size(&self) -> usize {
                self.cost.len()
            }
            fn neighbors(&self, u: usize) -> impl Iterator<Item = usize> {
                let (w, n) = (self.w, self.cost.len());
                [
                    (u % w > 0).then(|| u - 1),
                    (u % w + 1 < w).then(|| u + 1),
                    u.checked_sub(w),
                    (u + w < n).then_some(u + w),
                ]
                .into_iter()
                .flatten()
            }
            fn enter(&self, v: usize) -> Option<u32> {
                self.cost[v]
            }
        }
        let mut rng = crate::kernel::rng::Rng::new(41);
        let mut s = Search::new();
        for round in 0..300 {
            let w = 3 + rng.below(8) as usize;
            let n = w * (2 + rng.below(8) as usize);
            let g = Walls {
                w,
                cost: (0..n)
                    .map(|_| (rng.below(4) > 0).then(|| 1 + rng.below(3)))
                    .collect(),
            };
            for _ in 0..4 {
                let (a, b) = (rng.below(n as u32) as usize, rng.below(n as u32) as usize);
                let budget = rng.below(12);
                assert_eq!(
                    s.reach(&g, &[a], budget),
                    reach(&g, &[a], budget),
                    "{round}"
                );
                assert_eq!(s.shortest(&g, &[a], b), shortest(&g, &[a], b), "{round}");
            }
        }
    }
}
