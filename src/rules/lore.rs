//! 见闻（#210）：谁知道了什么、从谁那里、几点、怎么知道的。不认识任何一个游戏：事实是游戏的
//! 类型（通常是一个枚举或编号），这里只管记、查、交换和上限。
//!
//! - 一个人知道一件事只记一条：最早知道的那一次（从谁、几点、怎么知道）。后来再听说不改它，
//!   这样“他是从谁那里知道的”只有一个答案，因果链能接上。
//! - 碰面交换（[`Lore::share`]）：两边取并集，新知道的那一条记“从对方那里、听说”。返回谁新
//!   知道了什么，游戏据此叫醒这个人。
//! - 上限（#246）：每人最多记 `cap` 条，满了丢最早的一条，丢了几条另记一个数。
//!
//! 谁看得见、谁挨着谁：用空间的站位扩展件（`rules::space::zones`）问，感知半径是游戏给的。
//!
//! 存放按列（#213，[`crate::kernel::cols`]）：见闻是变长的，放旁表；丢了几条是一列。

use crate::kernel::cols::{Col, Row, Side};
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

    /// 有几个人。
    pub fn len(&self) -> usize {
        self.known.len()
    }

    pub fn is_empty(&self) -> bool {
        self.known.is_empty()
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
        self.share_if(a, b, at, |_, _, _| true)
    }

    /// 像 [`Lore::share`]，但只说 `tell(说的人, 听的人, 事)` 放行的（有的事不往外说、有人听不见）。
    pub fn share_if(
        &mut self,
        a: Row,
        b: Row,
        at: i64,
        mut tell: impl FnMut(Row, Row, F) -> bool,
    ) -> Vec<(Row, F)> {
        let mut out = Vec::new();
        let from_a: Vec<F> = self.of(a).iter().map(|h| h.fact).collect();
        let from_b: Vec<F> = self.of(b).iter().map(|h| h.fact).collect();
        for (to, from, facts) in [(b, a, from_a), (a, b, from_b)] {
            for fact in facts {
                if !tell(from, to, fact) {
                    continue;
                }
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
