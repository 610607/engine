//! 事件（docs/design-v2-decouple.md“第二阶段”R4；R8 起是数据层的通用部分）。
//!
//! 事件是“某件事发生了”：哪一种（游戏登记的 [`Kind`]）、发生在谁身上、谁引起的、和哪个标签
//! 有关、和哪个量有关、多少。游戏层在事情发生的地方发事件；规则层（`rules::bus`）找出订阅它的
//! 句式和计数，按固定的顺序交出去。事件不进存档。

use super::Vocab;
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::fmt::Debug;
use std::hash::Hash;

/// 事件种类：一个游戏自己的一张封闭清单（通常是一个枚举），按下标排。订阅表按下标开格，所以
/// 还要给一张“种类数 + 2”格、全是 0 的表（[`Kind::SLOTS`]），订阅表直接存在里面，不另外分配。
pub trait Kind: Copy + Eq + Ord + Hash + Debug + Serialize + DeserializeOwned + 'static {
    /// 全部种类，按下标的顺序。
    const ALL: &'static [Self];
    /// 订阅表的格子：长 `ALL.len() + 2`，全是 0。
    type Slots: AsRef<[u16]> + AsMut<[u16]> + Clone + Debug;
    const SLOTS: Self::Slots;
    /// 在 [`Kind::ALL`] 里的位置。
    fn index(self) -> usize;
}

/// 一条句式在听什么（订阅表按它建）：什么也不听（由别的东西挑，比如指令挑的主动技能）、
/// 常驻（不是事件，一直在，由用到它的规则去读）、或者一种事件。
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Hears<K> {
    Nothing,
    Standing,
    Event(K),
}

/// 一件发生了的事。`U` 是游戏给“谁”的编号（一场战斗里的单位下标、地图上的实体编号……）。
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Event<V: Vocab, U> {
    pub kind: V::Kind,
    /// 发生在谁身上。
    pub on: Option<U>,
    /// 谁引起的。
    pub by: Option<U>,
    /// 和哪个标签有关。
    pub tag: Option<V::Tag>,
    /// 和哪个量有关：`n` 数的是什么。
    pub q: Option<V::Qty>,
    /// 多少（层数、格数、次数；时钟是这一刻）。
    pub n: i64,
}

impl<V: Vocab, U> Event<V, U> {
    pub fn new(kind: V::Kind) -> Self {
        Event {
            kind,
            on: None,
            by: None,
            tag: None,
            q: None,
            n: 0,
        }
    }
    pub fn on(self, u: U) -> Self {
        Event {
            on: Some(u),
            ..self
        }
    }
    pub fn by(self, u: U) -> Self {
        Event {
            by: Some(u),
            ..self
        }
    }
    /// 和这个标签有关；数的是它的层数（[`Vocab::STACKS`]）。
    pub fn tag(self, t: V::Tag) -> Self {
        Event {
            tag: Some(t),
            q: V::STACKS,
            ..self
        }
    }
    /// 和哪个量有关，有多少。
    pub fn about(self, q: V::Qty, n: i64) -> Self {
        Event {
            q: Some(q),
            n,
            ..self
        }
    }
    pub fn n(self, n: i64) -> Self {
        Event { n, ..self }
    }
}
