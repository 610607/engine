//! 见闻（#210）：谁知道了什么、从谁那里、几点、怎么知道的。不认识任何一个游戏：事实是游戏的
//! 类型（通常是一个枚举或编号），这里只管记、查、交换和上限。
//!
//! - 一个人知道一件事只记一条：最早知道的那一次（从谁、几点、怎么知道）。后来再听说不改它，
//!   这样“他是从谁那里知道的”只有一个答案，因果链能接上。
//! - 碰面交换（[`Lore::share`]）：两边取并集，新知道的那一条记“从对方那里、听说”。返回谁新
//!   知道了什么，游戏据此叫醒这个人。
//! - 上限（#246）：每人最多记 `cap` 条，满了丢最早的一条，丢了几条另记一个数。
//!
//! 谁看得见：[`Zones`] 把方格图按边长 `side` 切成区，每人登记在他所在的区；看见只查圆心周围几个
//! 区里的人（#202 实验的 R3 兴趣区），和“所有人两两比”的结果相同（测试里对照）。感知半径是游戏给
//! 的（写在它的内容数据里）。
//!
//! 存放按列（#213，[`crate::kernel::cols`]）：见闻是变长的，放旁表；丢了几条是一列。

use crate::kernel::cols::{Col, Row, Side};
use crate::kernel::geom::Grid;
use serde::{Deserialize, Serialize};

/// 怎么知道的。
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum How {
    /// 自己看见的。
    Saw,
    /// 听别人说的。
    Told,
}

/// 一条见闻。
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Heard<F> {
    pub fact: F,
    /// 从谁那里（自己看见的是 `None`）。
    pub from: Option<Row>,
    pub at: i64,
    pub how: How,
}

/// 所有人的见闻。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lore<F> {
    known: Side<Heard<F>>,
    dropped: Col<u32>,
    cap: usize,
}

impl<F: Copy + Eq> Lore<F> {
    /// 每人最多记 `cap` 条。
    pub fn new(cap: usize) -> Lore<F> {
        assert!(cap > 0, "a lore that keeps nothing");
        Lore {
            known: Side::default(),
            dropped: Col::default(),
            cap,
        }
    }

    /// 加一个人，返回他的行号（和游戏其余各列的行号对齐）。
    pub fn push(&mut self) -> Row {
        self.dropped.push(0);
        self.known.push()
    }

    /// `who` 知道的，按知道的先后。
    pub fn of(&self, who: Row) -> &[Heard<F>] {
        self.known.get(who)
    }

    /// `who` 知不知道 `fact`，知道的话是怎么知道的。
    pub fn knows(&self, who: Row, fact: F) -> Option<&Heard<F>> {
        self.known.get(who).iter().find(|h| h.fact == fact)
    }

    /// 因为上限丢了几条。
    pub fn dropped(&self, who: Row) -> u32 {
        self.dropped.get(who)
    }

    /// 记下一条；已经知道的不改，返回 `false`。
    pub fn learn(&mut self, who: Row, h: Heard<F>) -> bool {
        if self.knows(who, h.fact).is_some() {
            return false;
        }
        let list = self.known.get_mut(who);
        if list.len() == self.cap {
            list.remove(0);
            *self.dropped.get_mut(who) += 1;
        }
        list.push(h);
        true
    }

    /// 自己看见。
    pub fn see(&mut self, who: Row, fact: F, at: i64) -> bool {
        self.learn(
            who,
            Heard {
                fact,
                from: None,
                at,
                how: How::Saw,
            },
        )
    }

    /// `a` 和 `b` 碰面，互相说自己知道的（按各自知道的先后，先 `a` 说给 `b`、再 `b` 说给 `a`；
    /// `b` 刚从 `a` 那里听来的不会再说回去）。返回新知道的：（谁、什么），按发生的先后。
    pub fn share(&mut self, a: Row, b: Row, at: i64) -> Vec<(Row, F)> {
        let mut out = Vec::new();
        let from_a: Vec<F> = self.of(a).iter().map(|h| h.fact).collect();
        let from_b: Vec<F> = self.of(b).iter().map(|h| h.fact).collect();
        for (to, from, facts) in [(b, a, from_a), (a, b, from_b)] {
            for fact in facts {
                let told = Heard {
                    fact,
                    from: Some(from),
                    at,
                    how: How::Told,
                };
                if self.learn(to, told) {
                    out.push((to, fact));
                }
            }
        }
        out
    }
}

/// 兴趣区：方格图按边长 `side` 切成区，每人登记在他所在的区。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Zones {
    grid: Grid,
    side: i32,
    /// 每个区里的人，按行号排。
    members: Vec<Vec<Row>>,
    /// 每人在哪一格（不在图上的是 `None`）。
    at: Col<Option<u16>>,
}

impl Zones {
    pub fn new(grid: Grid, side: i32) -> Zones {
        assert!(side > 0, "zones of side {side}");
        let n = (Self::span(grid.w, side) * Self::span(grid.h, side)) as usize;
        Zones {
            grid,
            side,
            members: vec![Vec::new(); n],
            at: Col::default(),
        }
    }

    fn span(len: i32, side: i32) -> i32 {
        (len + side - 1) / side
    }

    fn zone_xy(&self, x: i32, y: i32) -> usize {
        ((y / self.side) * Self::span(self.grid.w, self.side) + x / self.side) as usize
    }

    fn zone(&self, cell: u16) -> usize {
        let (x, y) = self.grid.xy(cell);
        self.zone_xy(x, y)
    }

    /// 加一个人（还不在图上），返回他的行号。
    pub fn push(&mut self) -> Row {
        self.at.push(None)
    }

    /// `who` 在哪一格。
    pub fn at(&self, who: Row) -> Option<u16> {
        self.at.get(who)
    }

    /// `who` 走到 `cell`（`None` 是离开地图）。
    pub fn put(&mut self, who: Row, cell: Option<u16>) {
        if let Some(old) = self.at.get(who) {
            let z = self.zone(old);
            self.members[z].retain(|&r| r != who);
        }
        if let Some(c) = cell {
            let z = self.zone(c);
            let list = &mut self.members[z];
            let k = list.partition_point(|&r| r < who);
            list.insert(k, who);
        }
        self.at.set(who, cell);
    }

    /// 离 `cell` 不超过 `radius` 步（曼哈顿距离）的人，按行号排。
    pub fn near(&self, cell: u16, radius: i32) -> Vec<Row> {
        let (cx, cy) = self.grid.xy(cell);
        let lo = |v: i32| (v - radius).max(0) / self.side;
        let (zx0, zy0) = (lo(cx), lo(cy));
        let zx1 = (cx + radius).min(self.grid.w - 1) / self.side;
        let zy1 = (cy + radius).min(self.grid.h - 1) / self.side;
        let mut out = Vec::new();
        for zy in zy0..=zy1 {
            for zx in zx0..=zx1 {
                let z = self.zone_xy(zx * self.side, zy * self.side);
                out.extend(self.members[z].iter().copied().filter(|&r| {
                    self.at
                        .get(r)
                        .is_some_and(|c| self.grid.manhattan(c, cell) <= radius)
                }));
            }
        }
        out.sort_unstable();
        out
    }

    /// 和 [`Zones::near`] 同一个答案的笨办法：所有人逐个比（测试的参照）。
    pub fn near_by_scan(&self, cell: u16, radius: i32) -> Vec<Row> {
        self.at
            .iter()
            .filter(|&(_, c)| c.is_some_and(|c| self.grid.manhattan(c, cell) <= radius))
            .map(|(r, _)| r)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::rng::Rng;

    #[test]
    fn the_first_telling_is_kept_and_the_cap_drops_the_oldest() {
        let mut l: Lore<u8> = Lore::new(2);
        let (a, b, c) = (l.push(), l.push(), l.push());
        assert!(l.see(a, 1, 10));
        assert!(!l.see(a, 1, 20));
        assert_eq!(l.knows(a, 1).unwrap().at, 10);
        assert_eq!(l.share(a, b, 30), vec![(b, 1)]);
        assert_eq!(l.knows(b, 1).unwrap().from, Some(a));
        // c 从 b 那里听说，来源是 b（不是最早看见的 a）。
        assert!(l.see(c, 2, 31));
        assert_eq!(l.share(b, c, 40), vec![(c, 1), (b, 2)]);
        assert_eq!(l.knows(c, 1).unwrap().from, Some(b));
        // 上限 2：c 已经知道 2 和 1，再看见 3 就丢掉最早的 2。
        assert!(l.see(c, 3, 50));
        assert_eq!(
            l.of(c).iter().map(|h| h.fact).collect::<Vec<_>>(),
            vec![1, 3]
        );
        assert_eq!(l.dropped(c), 1);
    }

    #[test]
    fn zones_find_the_same_people_as_a_full_scan() {
        let grid = Grid { w: 37, h: 23 };
        let mut z = Zones::new(grid, 8);
        let mut rng = Rng::new(7);
        let rows: Vec<Row> = (0..200).map(|_| z.push()).collect();
        for step in 0..400 {
            let who = rows[rng.below(rows.len() as u32) as usize];
            let cell = (step % 13 != 0).then(|| rng.below(grid.tiles() as u32) as u16);
            z.put(who, cell);
            let probe = rng.below(grid.tiles() as u32) as u16;
            let r = rng.below(9) as i32;
            assert_eq!(z.near(probe, r), z.near_by_scan(probe, r), "step {step}");
        }
    }
}
