//! 角色（重构第 4 步）：会自己过日子的人——队员、镇民、敌人都一样，不叫 NPC。把几个零件串成一个
//! 圈：**看见 → 碰面互相说 → 被叫醒的人按优先表挑事 → 去做 → 到了做那件事**。不认识任何一个游戏：
//! 事实、行动、对象、优先表、走法都是游戏的。
//!
//! 零件（都还能单独用）：站位和附近有谁（`rules::space::zones`）、见闻（`rules::lore`）、承诺和
//! 优先表（`rules::agenda`，挑行走 `rules::react`）、日程（`rules::sched`，什么时候再叫醒谁）、
//! 睡下醒来（`rules::dormant`，没人在的一块整块收起来）。
//!
//! 这里给的是：
//!
//! - [`Cast`]：一张按列存的角色表，三列行号对齐（站位、见闻、承诺），加一个人三列一起加；
//!   站位可选（[`Cast::unplaced`]：没有图的游戏不带）。
//! - [`Life`]：游戏实现的几件事——这件事往不往外说、新知道一件事时记什么（日志、因果）、优先表
//!   怎么挑、接下一件事时做什么。
//! - 圈上的三步：[`see`]（看见一件事，新的就叫醒他）、[`meet`]（两人碰面互相说，返回被叫醒的）、
//!   [`rethink`]（被叫醒的、手上空了的人挑事；只有更急的能打断手上的）。
//! - 两种推法都行：每一刻把所有人过一遍（`tests/bridge_letter.rs`），或者只在日程到点时叫醒
//!   某几个人（`tests/npc_town.rs`，人多时用这个）。走路和“到了做什么”是游戏的（走法用
//!   `rules::space` 和 `rules::walk`）。
//! - 参战条件（`rules::sides::joins`）在游戏的优先表里当一行用：“眼下该打”成立就接下“打”。

use crate::kernel::cols::Row;
use crate::kernel::geom::{Cell, Grid};
use crate::rules::agenda::{Agenda, Commit};
use crate::rules::lore::{Claim, Heard, How, Lore, Revised};
use crate::rules::space::zones::Zones;
use serde::{Deserialize, Serialize};

/// 角色表：站位、见闻、承诺三列，行号对齐。站位可选：没有图的游戏（卡牌、纯文字）不带站位，
/// 谁在哪由游戏自己的容器管，碰面也由游戏决定。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cast<F, A, W> {
    pub zones: Option<Zones>,
    pub lore: Lore<F>,
    pub agenda: Agenda<A, W>,
}

impl<F: Copy + Eq, A: Copy, W: Copy> Cast<F, A, W> {
    /// 一张 `grid` 的图，附近有谁按边长 `side` 分区查，每人最多记 `cap` 条见闻。
    pub fn new(grid: Grid, side: i32, cap: usize) -> Self {
        Cast {
            zones: Some(Zones::new(grid, side)),
            ..Cast::unplaced(cap)
        }
    }

    /// 不带站位的角色表（没有图），每人最多记 `cap` 条见闻。
    pub fn unplaced(cap: usize) -> Self {
        Cast {
            zones: None,
            lore: Lore::new(cap),
            agenda: Agenda::default(),
        }
    }

    pub fn len(&self) -> usize {
        self.lore.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// 加一个人，站在 `cell`（`None`：不在图上；没有站位的表只能是 `None`），返回他的行号。
    pub fn push(&mut self, cell: Option<Cell>) -> Row {
        let r = self.lore.push();
        assert_eq!(self.agenda.push(), r, "the cast's columns are out of step");
        match &mut self.zones {
            Some(z) => {
                assert_eq!(z.push(), r, "the cast's columns are out of step");
                z.put(r, cell);
            }
            None => assert!(cell.is_none(), "this cast has no map"),
        }
        r
    }

    pub fn at(&self, who: Row) -> Option<Cell> {
        self.zones.as_ref().and_then(|z| z.at(who))
    }

    /// 把 `who` 挪到 `cell`（`None`：离开图）。没有站位的表只能是 `None`。
    pub fn put(&mut self, who: Row, cell: Option<Cell>) {
        match &mut self.zones {
            Some(z) => z.put(who, cell),
            None => assert!(cell.is_none(), "this cast has no map"),
        }
    }

    /// 离 `cell` 不超过 `radius` 的人（没有站位的表没有人）。
    pub fn near(&self, cell: Cell, radius: i32) -> Vec<Row> {
        self.zones
            .as_ref()
            .map_or_else(Vec::new, |z| z.near(cell, radius))
    }

    pub fn knows(&self, who: Row, fact: F) -> bool {
        self.lore.knows(who, fact).is_some()
    }
}

/// 游戏给的：角色怎么过日子。
pub trait Life {
    /// 见闻：说同一件事（[`Claim::about`]）的两条矛盾时，听到新的问 [`Life::revises`] 改不改。
    /// 只是编号的事实不会矛盾（`u8`、`u16`、`u32` 都实现了）。
    type Fact: Claim;
    type Act: Copy;
    type Target: Copy;

    fn cast(&self) -> &Cast<Self::Fact, Self::Act, Self::Target>;
    fn cast_mut(&mut self) -> &mut Cast<Self::Fact, Self::Act, Self::Target>;

    /// `from` 把 `fact` 说给 `to` 吗（有的事不往外说、有人听不见）。默认都说。
    fn tells(&self, _from: Row, _to: Row, _fact: Self::Fact) -> bool {
        true
    }

    /// `who` 对一件事的说法是 `old`，又看见、听说了矛盾的 `new`：改成新的吗？默认改；
    /// 固执的人可以不改。
    fn revises(&self, _who: Row, _old: &Heard<Self::Fact>, _new: &Heard<Self::Fact>) -> bool {
        true
    }

    /// `who` 新知道了 `fact`，或者改了说法（`from`：听谁说的；`None`：自己看见的）。记日志、
    /// 接因果链的地方。
    fn noted(&mut self, _t: i64, _who: Row, _fact: Self::Fact, _from: Option<Row>) {}

    /// 在 `t` 按优先表给 `who` 挑一件事。`current` 是手上那件有多急（空手是 `None`）：只返回比它急的。
    fn choose(
        &self,
        t: i64,
        who: Row,
        current: Option<u8>,
    ) -> Option<Commit<Self::Act, Self::Target>>;

    /// `who` 接下了 `took`（`dropped`：被打断的那件）。
    fn took(
        &mut self,
        _t: i64,
        _who: Row,
        _took: Commit<Self::Act, Self::Target>,
        _dropped: Option<Commit<Self::Act, Self::Target>>,
    ) {
    }
}

/// `who` 在 `t` 看见 `fact`。新知道的、改了说法的返回 `true`（该叫醒他）。
pub fn see<L: Life>(life: &mut L, t: i64, who: Row, fact: L::Fact) -> bool {
    let h = Heard {
        fact,
        from: None,
        at: t,
        how: How::Saw,
    };
    let keep = life
        .cast()
        .lore
        .on(who, fact.about())
        .is_some_and(|old| old.fact != fact && !life.revises(who, old, &h));
    let r = life.cast_mut().lore.revise(who, h, |_, _| !keep);
    let new = matches!(r, Revised::Learned | Revised::Changed { .. });
    if new {
        life.noted(t, who, fact, None);
    }
    new
}

/// `a` 和 `b` 在 `t` 碰面，先 `a` 说给 `b`、再 `b` 说给 `a`（只说 [`Life::tells`] 放行的）。
/// 返回新知道了事的人（按发生的先后，可能重复）。
pub fn meet<L: Life>(life: &mut L, t: i64, a: Row, b: Row) -> Vec<Row> {
    // 先问好谁说什么（说的规则只读局面），再一起记。
    let lore = &life.cast().lore;
    let mut said: Vec<(Row, Row, L::Fact)> = Vec::new();
    for (from, to) in [(a, b), (b, a)] {
        for h in lore.of(from) {
            if life.tells(from, to, h.fact) {
                said.push((from, to, h.fact));
            }
        }
    }
    // 矛盾的说法改不改，也先问好（按碰面前的见闻问）。
    let mut keeps: Vec<(Row, L::Fact)> = Vec::new();
    for &(from, to, f) in &said {
        if let Some(old) = lore.on(to, f.about()) {
            let h = Heard {
                fact: f,
                from: Some(from),
                at: t,
                how: How::Told,
            };
            if old.fact != f && !life.revises(to, old, &h) {
                keeps.push((to, f));
            }
        }
    }
    let new = life.cast_mut().lore.tell_claims(
        a,
        b,
        t,
        |from, to, f| said.contains(&(from, to, f)),
        |to, _, n| !keeps.contains(&(to, n.fact)),
    );
    let mut woke = Vec::with_capacity(new.len());
    for (to, fact, r) in new {
        if r == Revised::Kept {
            continue;
        }
        let from = if to == b { a } else { b };
        life.noted(t, to, fact, Some(from));
        woke.push(to);
    }
    woke
}

/// `who` 在 `t` 重新想想做什么：按优先表挑，挑到就接下（打断手上不那么急的）。接下了返回 `true`。
pub fn rethink<L: Life>(life: &mut L, t: i64, who: Row) -> bool {
    let current = life.cast().agenda.urgency(who);
    let Some(c) = life.choose(t, who, current) else {
        return false;
    };
    let dropped = life.cast_mut().agenda.take(who, c);
    life.took(t, who, c, dropped);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 两个人：甲看见“着火”，碰到乙告诉他；乙知道着火就去报信（承诺）。
    struct Two {
        cast: Cast<u8, char, u8>,
        log: Vec<String>,
    }

    impl Life for Two {
        type Fact = u8;
        type Act = char;
        type Target = u8;
        fn cast(&self) -> &Cast<u8, char, u8> {
            &self.cast
        }
        fn cast_mut(&mut self) -> &mut Cast<u8, char, u8> {
            &mut self.cast
        }
        fn noted(&mut self, t: i64, who: Row, fact: u8, from: Option<Row>) {
            self.log
                .push(format!("{t}:{}:{fact}:{:?}", who.0, from.map(|r| r.0)));
        }
        fn choose(&self, t: i64, who: Row, current: Option<u8>) -> Option<Commit<char, u8>> {
            (current.is_none() && who.0 == 1 && self.cast.knows(who, 7)).then_some(Commit {
                act: 'r',
                target: 0,
                urgency: 1,
                since: t,
            })
        }
    }

    #[test]
    fn seeing_telling_and_taking_up() {
        let g = Grid { w: 4, h: 1 };
        let mut w = Two {
            cast: Cast::new(g, 2, 8),
            log: vec![],
        };
        let (a, b) = (w.cast.push(Some(0)), w.cast.push(Some(1)));
        assert!(see(&mut w, 1, a, 7));
        assert!(!see(&mut w, 2, a, 7));
        assert!(!rethink(&mut w, 2, b));
        assert_eq!(meet(&mut w, 3, a, b), vec![b]);
        assert!(rethink(&mut w, 3, b));
        assert!(
            !rethink(&mut w, 4, b),
            "the same urgency does not interrupt"
        );
        assert_eq!(w.log, vec!["1:0:7:None", "3:1:7:Some(0)"]);
    }
}
