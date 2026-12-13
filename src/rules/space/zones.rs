//! 站位（空间的扩展件，可选）：谁站在哪一格、这一格上有谁、附近有谁、一格站得下几人。
//!
//! - 按列存（#213）：每人一行（`kernel::cols::Row`），格子是一列；不在图上的是 `None`。
//! - 附近有谁：方格图按边长 `side` 切成区，每人登记在他所在的区；只查圆心周围几个区（#202 实验的
//!   R3 兴趣区），和“所有人逐个比”的结果相同（测试里对照）。
//! - 占格：可选的一格上限（[`Zones::with_cap`]）；[`Zones::try_put`] 站不下就不挪。
//! - 没登记格子的东西（背包里的剑、跟着领头走的队员）：[`cell_up`] 沿容器链往上，用第一个
//!   有格子的主人的格子。所以“全队一起走”只要小队（或领头）有格子，拆开走再给队员登记。
//!
//! 一张图一份：离开时整张图连同站位一起存起来（睡下醒来）。

use crate::kernel::cols::{Col, Row};
use crate::kernel::entity::{EntityId, Store};
use crate::rules::place;
use crate::rules::space::grid::{Cell, Grid, Metric};
use serde::{Deserialize, Serialize};

/// `id` 站在哪一格：自己登记了就是自己的（`own`），没有就沿容器链往上，用第一个登记了的主人的。
pub fn cell_up<S: Clone>(
    store: &Store<S>,
    id: EntityId,
    own: impl Fn(EntityId) -> Option<Cell>,
) -> Option<Cell> {
    own(id).or_else(|| {
        place::up(store, id, None)
            .into_iter()
            .find_map(|(e, _)| own(e))
    })
}

/// 兴趣区：方格图按边长 `side` 切成区，每人登记在他所在的区。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Zones {
    grid: Grid,
    side: i32,
    /// 一格最多站几人；`None` 不限。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cap: Option<u16>,
    /// 每个区里的人，按行号排。
    members: Vec<Vec<Row>>,
    /// 每人在哪一格（不在图上的是 `None`）。
    at: Col<Option<Cell>>,
}

impl Zones {
    pub fn new(grid: Grid, side: i32) -> Zones {
        assert!(side > 0, "zones of side {side}");
        let n = (Self::span(grid.w, side) * Self::span(grid.h, side)) as usize;
        Zones {
            grid,
            side,
            cap: None,
            members: vec![Vec::new(); n],
            at: Col::default(),
        }
    }

    /// 一格最多站 `cap` 人（占格）。不调用就是不限。
    pub fn with_cap(mut self, cap: u16) -> Zones {
        self.cap = Some(cap);
        self
    }

    pub fn grid(&self) -> Grid {
        self.grid
    }

    fn span(len: i32, side: i32) -> i32 {
        (len + side - 1) / side
    }

    fn zone_xy(&self, x: i32, y: i32) -> usize {
        ((y / self.side) * Self::span(self.grid.w, self.side) + x / self.side) as usize
    }

    fn zone(&self, cell: Cell) -> usize {
        let (x, y) = self.grid.xy(cell);
        self.zone_xy(x, y)
    }

    /// 加一个人（还不在图上），返回他的行号。
    pub fn push(&mut self) -> Row {
        self.at.push(None)
    }

    /// `who` 在哪一格。
    pub fn at(&self, who: Row) -> Option<Cell> {
        self.at.get(who)
    }

    /// `who` 走到 `cell`（`None` 是离开地图）。
    pub fn put(&mut self, who: Row, cell: Option<Cell>) {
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

    /// 站在 `cell` 上的人，按行号排。
    pub fn on(&self, cell: Cell) -> Vec<Row> {
        self.members[self.zone(cell)]
            .iter()
            .copied()
            .filter(|&r| self.at.get(r) == Some(cell))
            .collect()
    }

    /// `cell` 还站不站得下一个人（没设上限时总站得下）。
    pub fn room(&self, cell: Cell) -> bool {
        self.cap
            .is_none_or(|cap| self.on(cell).len() < cap as usize)
    }

    /// 像 [`Zones::put`]，但站不下就不挪，返回挪没挪。
    pub fn try_put(&mut self, who: Row, cell: Cell) -> bool {
        if self.at.get(who) == Some(cell) {
            return true;
        }
        if !self.room(cell) {
            return false;
        }
        self.put(who, Some(cell));
        true
    }

    /// 离 `cell` 不超过 `radius` 步（曼哈顿距离）的人，按行号排。
    pub fn near(&self, cell: Cell, radius: i32) -> Vec<Row> {
        self.near_by(cell, radius, Metric::Manhattan)
    }

    /// 离 `cell` 不超过 `radius`（按 `metric` 量）的人，按行号排。
    pub fn near_by(&self, cell: Cell, radius: i32, metric: Metric) -> Vec<Row> {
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
                        .is_some_and(|c| self.grid.dist(c, cell, metric) <= radius)
                }));
            }
        }
        out.sort_unstable();
        out
    }

    /// 和 [`Zones::near`] 同一个答案的笨办法：所有人逐个比（测试的参照）。
    pub fn near_by_scan(&self, cell: Cell, radius: i32) -> Vec<Row> {
        self.at
            .iter()
            .filter(|&(_, c)| c.is_some_and(|c| self.grid.manhattan(c, cell) <= radius))
            .map(|(r, _)| r)
            .collect()
    }
}

#[cfg(feature = "actor")]
impl crate::rules::actor::Stand for Zones {
    fn push(&mut self, row: Row) {
        assert_eq!(Zones::push(self), row, "the cast's columns are out of step");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::rng::Rng;

    #[test]
    fn zones_find_the_same_people_as_a_full_scan() {
        let grid = Grid { w: 37, h: 23 };
        let mut z = Zones::new(grid, 8);
        let mut rng = Rng::new(7);
        let rows: Vec<Row> = (0..200).map(|_| z.push()).collect();
        for step in 0..400 {
            let who = rows[rng.below(rows.len() as u32) as usize];
            let cell = (step % 13 != 0).then(|| rng.below(grid.tiles() as u32) as Cell);
            z.put(who, cell);
            let probe = rng.below(grid.tiles() as u32) as Cell;
            let r = rng.below(9) as i32;
            assert_eq!(z.near(probe, r), z.near_by_scan(probe, r), "step {step}");
        }
    }

    #[test]
    fn a_full_cell_turns_people_away_and_metrics_differ() {
        let grid = Grid { w: 5, h: 5 };
        let mut z = Zones::new(grid, 2).with_cap(1);
        let (a, b) = (z.push(), z.push());
        assert!(z.try_put(a, 12));
        assert!(!z.try_put(b, 12));
        assert_eq!(z.on(12), vec![a]);
        assert!(z.try_put(b, 18));
        // (3,3) 离 (2,2)：曼哈顿 2，切比雪夫 1。
        assert_eq!(z.near(12, 1), vec![a]);
        assert_eq!(z.near_by(12, 1, Metric::Chebyshev), vec![a, b]);
    }

    #[test]
    fn things_without_a_cell_stand_where_their_owner_stands() {
        use crate::kernel::entity::{Entity, Place, Shape};
        let mut store: Store<()> = Store::default();
        let (squad, member, sword) = (EntityId(1), EntityId(2), EntityId(3));
        for id in [squad, member, sword] {
            store.insert(Entity::new(id, "x", ()));
        }
        let line = store.open(Some(squad), 0, Shape::Bag);
        let bag = store.open(Some(member), 1, Shape::Bag);
        store.place(
            member,
            Place {
                container: line,
                slot: None,
            },
        );
        store.place(
            sword,
            Place {
                container: bag,
                slot: None,
            },
        );
        let own = |e: EntityId| (e == squad).then_some(7u32);
        assert_eq!(cell_up(&store, sword, own), Some(7));
        let split = |e: EntityId| match e.0 {
            1 => Some(7),
            2 => Some(9),
            _ => None,
        };
        assert_eq!(cell_up(&store, sword, split), Some(9));
    }
}
