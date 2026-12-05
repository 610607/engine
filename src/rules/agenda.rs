//! 承诺和行动优先表（#210）：NPC 不带 AI，手上只有一件承诺；闲下来或者有新的事叫醒他时，按
//! 优先表挑一行。不认识任何一个游戏：行、行动、对象都是游戏的。
//!
//! - 挑行用反应表的读法（[`crate::rules::react`]，和战斗里按标签挑技能同一个读法）：游戏给一个
//!   场合，行是优先表的行（按表里的先后），“那一边”是这个人能对着做的对象（伤者、守卫、一封信……），
//!   成立的第一行、第一个对象就是要做的事（[`Count::First`]）。
//! - 承诺做到底：手上有承诺时，只有比它急的行（[`Urgent::urgency`] 更大）才能打断；同样急的、
//!   不那么急的都等这件做完。
//! - 做完、做不成由游戏判断（[`Agenda::clear`]），然后再挑。
//!
//! 存放按列（#213）：每人一格，放他手上的承诺。

use crate::kernel::cols::{Col, Row};
use crate::rules::react::{self, Count, Hit, Scene};
use serde::{Deserialize, Serialize};

/// 优先表的一行有多急。
pub trait Urgent {
    fn urgency(&self) -> u8;
}

/// 手上的一件承诺。
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Commit<A, W> {
    /// 做什么（游戏的行动，通常是优先表的行号或行动的枚举）。
    pub act: A,
    /// 对着谁、什么。
    pub target: W,
    pub urgency: u8,
    /// 几点接下的。
    pub since: i64,
}

/// 挑一行：手上没有承诺（`current` 为 `None`）时取第一行成立的；有的话只看比它急的行。
/// 没有要换的返回 `None`。
pub fn pick<S>(s: &S, who: S::Who, current: Option<u8>) -> Option<Hit<S::Row, S::Who, S::With>>
where
    S: Scene,
    S::Row: Urgent,
{
    react::read(s, who, Count::First).find(|h| current.is_none_or(|u| h.row.urgency() > u))
}

/// 所有人手上的承诺，一人一格。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Agenda<A, W> {
    now: Col<Option<Commit<A, W>>>,
}

impl<A, W> Default for Agenda<A, W> {
    fn default() -> Self {
        Agenda {
            now: Col::default(),
        }
    }
}

impl<A: Copy, W: Copy> Agenda<A, W> {
    /// 加一个人（手上没事），返回他的行号。
    pub fn push(&mut self) -> Row {
        self.now.push(None)
    }

    pub fn of(&self, who: Row) -> Option<Commit<A, W>> {
        self.now.get(who)
    }

    /// 手上这件有多急（没事是 `None`）。
    pub fn urgency(&self, who: Row) -> Option<u8> {
        self.now.get(who).map(|c| c.urgency)
    }

    /// 接下一件（打断手上的，返回被打断的那件）。
    pub fn take(&mut self, who: Row, c: Commit<A, W>) -> Option<Commit<A, W>> {
        let old = self.now.get(who);
        self.now.set(who, Some(c));
        old
    }

    /// 做完或做不成：手上空了。
    pub fn clear(&mut self, who: Row) -> Option<Commit<A, W>> {
        let old = self.now.get(who);
        self.now.set(who, None);
        old
    }

    /// 手上有事的人，按行号。
    pub fn busy(&self) -> impl Iterator<Item = Row> + '_ {
        self.now.rows_where(|c| c.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::react::scene;

    #[derive(Copy, Clone, Debug, PartialEq, Eq)]
    struct Line {
        act: char,
        urgency: u8,
        /// 要对象身上有这个字母。
        needs: char,
    }

    impl Urgent for (usize, Line) {
        fn urgency(&self) -> u8 {
            self.1.urgency
        }
    }

    #[test]
    fn a_commitment_is_only_broken_by_something_more_urgent() {
        // 优先表：救人（急 3，对象要是伤者 h）、报信（急 2，对象要是守卫 g）、捡药草（急 1，对象 p）。
        let table = [
            Line {
                act: 'S',
                urgency: 3,
                needs: 'h',
            },
            Line {
                act: 'T',
                urgency: 2,
                needs: 'g',
            },
            Line {
                act: 'P',
                urgency: 1,
                needs: 'p',
            },
        ];
        // 对象：0 号是这个人自己，后面是他知道的东西。
        let run = |things: &'static str, current: Option<u8>| {
            let s = scene(
                || table.iter().copied().enumerate(),
                |_, _| true,
                move |_: usize| 1..things.len(),
                move |(_, l): (usize, Line), _, o: usize| {
                    (things.as_bytes()[o] as char == l.needs).then_some(())
                },
            );
            pick(&s, 0, current).map(|h| (h.row.1.act, h.other))
        };
        // 闲着：取第一行成立的。
        assert_eq!(run("_pg", None), Some(('T', 2)));
        assert_eq!(run("_p", None), Some(('P', 1)));
        // 在报信（急 2）：捡药草打断不了，救人可以。
        assert_eq!(run("_pg", Some(2)), None);
        assert_eq!(run("_pgh", Some(2)), Some(('S', 3)));

        let mut a: Agenda<char, usize> = Agenda::default();
        let who = a.push();
        let c = Commit {
            act: 'T',
            target: 2,
            urgency: 2,
            since: 10,
        };
        assert_eq!(a.take(who, c), None);
        assert_eq!(a.urgency(who), Some(2));
        assert_eq!(a.busy().collect::<Vec<_>>(), vec![who]);
        assert_eq!(a.clear(who), Some(c));
        assert_eq!(a.busy().count(), 0);
    }
}
