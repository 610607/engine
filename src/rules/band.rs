//! 档位（#1 E3，门②）：一个量画几条线，落在哪一档由线定；过线换档位标签，办完一件事再按净变化
//! 报跨档。不认识任何一个游戏、任何一个量。
//!
//! 时序（docs/timing.md）：
//!
//! 1. **写时判档、换标签。** 游戏写一个带档位的量（唯一的写入口）：算数量 → 改数、夹取 →
//!    [`Scale::band`] 判档 → 档变了就换掉互斥的档位标签（[`swap`]）→ [`Bands::wrote`] 记一笔。
//!    这一步不发事件、不调反应，所以任何时刻档位标签都等于数值所在的档。
//! 2. **办完一件事查档。** 连锁（[`crate::rules::chain::Cascade`]）每办完一件事叫 [`Bands::settle`]：
//!    只看这件事里写过的量，写之前的档和现在的档不同才交出一件 [`Crossed`]。一件事里跳几档只报
//!    最后一档，过去又回来不报。交出的跨档由游戏发进连锁，比刚办完的那件深一层。
//! 3. **截断只丢反应，不丢状态。** 跨档事件被连锁的上限丢掉时，标签已经换了，以后不补发。
//!
//! 线可以是绝对值，也可以是“上限的几成”（[`At::Part`]，交叉相乘比，不做除法）。线上的值算上一档
//! 还是下一档写在线上（[`Line::incl`]）。可选的迟滞（[`Line::back`]）：在线上面的要掉过回线才算
//! 下来，数值在两条线之间来回不换档。

use crate::kernel::ratio::Ratio;
use crate::rules::tags::{Bag, TagRules};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

/// 一条线在哪。
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum At {
    /// 一个数。
    Abs(i64),
    /// 上限的几成。
    Part(Ratio),
}

impl At {
    /// `v` 和这条线比（`max` 是上限，只有 [`At::Part`] 用）。
    pub fn cmp(self, v: i64, max: i64) -> Ordering {
        match self {
            At::Abs(n) => v.cmp(&n),
            At::Part(x) => x.cmp_part(v, max),
        }
    }
}

/// 一条线。
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    pub at: At,
    /// 正好在线上算上一档（true）还是下一档（false）。“生命不超过一半算重伤”是 false，
    /// “层数到上限算满”是 true。
    #[serde(default)]
    pub incl: bool,
    /// 迟滞的回线（不高于 `at`）：已经在线上面的，要掉过回线才算下来。默认没有。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub back: Option<At>,
}

impl Line {
    fn above(self, at: At, v: i64, max: i64) -> bool {
        match at.cmp(v, max) {
            Ordering::Greater => true,
            Ordering::Equal => self.incl,
            Ordering::Less => false,
        }
    }
}

/// 一个量的几条线，从低到高。档位是 0（在所有线下面）到线数（在所有线上面）。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Scale {
    pub lines: Vec<Line>,
}

impl Scale {
    /// `v`（上限 `max`）落在哪一档。`was` 是原来的档，只有带回线的线用它。
    pub fn band(&self, v: i64, max: i64, was: u8) -> u8 {
        let mut b = 0u8;
        for (k, l) in self.lines.iter().enumerate() {
            let up = match l.back {
                Some(back) if (was as usize) > k => l.above(back, v, max),
                _ => l.above(l.at, v, max),
            };
            if up {
                b = k as u8 + 1;
            }
        }
        b
    }
}

/// 一件跨档：谁的哪个量（游戏的键）从哪档到哪档。
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Crossed<K> {
    pub key: K,
    pub from: u8,
    pub to: u8,
}

/// 这件事里写过的量：键、写之前的档、现在的档。办完一件事交出跨档以后清空（不存档：两件事之间
/// 总是空的）。
#[derive(Clone, Debug)]
pub struct Bands<K> {
    touched: Vec<(K, u8, u8)>,
}

impl<K> Default for Bands<K> {
    fn default() -> Self {
        Bands {
            touched: Vec::new(),
        }
    }
}

impl<K: Copy + Ord> Bands<K> {
    pub fn new() -> Bands<K> {
        Bands::default()
    }

    /// 写完一个量后叫它：`was` 是这次写之前的档，`now` 是写之后的（[`Scale::band`]）。
    /// 返回档变了没有（变了游戏要换标签，[`swap`]）。这件事里第一次写这个键时记下写之前的档。
    pub fn wrote(&mut self, key: K, was: u8, now: u8) -> bool {
        match self.touched.iter_mut().find(|t| t.0 == key) {
            Some(t) => t.2 = now,
            None => self.touched.push((key, was, now)),
        }
        was != now
    }

    /// 这件事里有没有写过带档位的量。
    pub fn pending(&self) -> bool {
        !self.touched.is_empty()
    }

    /// 查档：这件事里写过的，写之前的档和现在的档不同的，按键的先后各交出一件。交完清空。
    pub fn settle(&mut self, mut emit: impl FnMut(Crossed<K>)) {
        if self.touched.is_empty() {
            return;
        }
        self.touched.sort_unstable_by_key(|t| t.0);
        for &(key, from, to) in &self.touched {
            if from != to {
                emit(Crossed { key, from, to });
            }
        }
        self.touched.clear();
    }
}

/// 换档位标签：`tags[b]` 是第 `b` 档的标签（`None`：这一档不带标签，比如“正常”）。摘掉原来那档的，
/// 挂上现在这档的。几档的标签最好在同一个互斥组里（[`TagRules::group`]），挂新的时旧的自动摘。
pub fn swap(bag: &mut Bag, r: &impl TagRules, tags: &[Option<u32>], was: u8, now: u8) {
    if was == now {
        return;
    }
    if let Some(Some(t)) = tags.get(was as usize) {
        bag.drain(*t);
    }
    if let Some(Some(t)) = tags.get(now as usize) {
        bag.add(r, *t, 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn half() -> Scale {
        // 生命不超过一半是重伤（档 0），以上正常（档 1）。
        Scale {
            lines: vec![Line {
                at: At::Part(Ratio(5_000)),
                incl: false,
                back: None,
            }],
        }
    }

    #[test]
    fn lines_split_bands() {
        let s = half();
        assert_eq!(s.band(50, 100, 1), 0);
        assert_eq!(s.band(51, 100, 0), 1);
        let full = Scale {
            lines: vec![Line {
                at: At::Abs(10),
                incl: true,
                back: None,
            }],
        };
        assert_eq!(full.band(10, 0, 0), 1);
        assert_eq!(full.band(9, 0, 1), 0);
    }

    #[test]
    fn hysteresis_holds_until_the_back_line() {
        let s = Scale {
            lines: vec![Line {
                at: At::Part(Ratio(6_000)),
                incl: true,
                back: Some(At::Part(Ratio(5_000))),
            }],
        };
        assert_eq!(s.band(55, 100, 0), 0, "below 60 from below stays down");
        assert_eq!(s.band(55, 100, 1), 1, "above 50 from above stays up");
        assert_eq!(s.band(49, 100, 1), 0);
    }

    #[test]
    fn settle_reports_the_net_change_once() {
        let mut b = Bands::new();
        b.wrote(7u32, 2, 1);
        b.wrote(7, 1, 0);
        b.wrote(3, 1, 0);
        b.wrote(3, 0, 1);
        let mut got = Vec::new();
        b.settle(|c| got.push(c));
        assert_eq!(
            got,
            [Crossed {
                key: 7,
                from: 2,
                to: 0
            }]
        );
        assert!(!b.pending());
    }
}
