//! 数量怎么读（#1 E4，门④）：写法在 `data::grammar::amount`，这里按写法读。游戏给出 [`Source`]：
//! 读一个量、读一个标签的层数、消耗一个标签的全部层数、眼前这件事带的数。
//!
//! 时序（docs/timing.md）：数量在轮到这个动词时现读；“消耗全部层数”读和清是一步；倍率落到量上只
//! 取整一次（向下）。

use crate::data::grammar::amount::Amount;
use crate::data::grammar::Vocab;

/// 数量从哪里读（对谁读、哪件事，由游戏在造它的时候定）。
pub trait Source<V: Vocab> {
    /// 一个量现在是多少。
    fn qty(&self, q: V::Qty) -> i64;
    /// 一个标签现在几层。
    fn stacks(&self, t: V::Tag) -> i64;
    /// 消耗一个标签的全部层数，返回原来几层。
    fn drain(&mut self, t: V::Tag) -> i64;
    /// 眼前这件事带的数（没有事是 0）。
    fn event(&self) -> i64 {
        0
    }
}

/// 读一个数量。`Drain` 会改局面。
pub fn value<V: Vocab>(a: &Amount<V>, s: &mut impl Source<V>) -> i64 {
    match *a {
        Amount::Flat(n) => n,
        Amount::Times { of, x } => x.of(s.qty(of)),
        Amount::PerStack { tag, each } => s.stacks(tag).saturating_mul(each),
        Amount::Drain { tag, each } => s.drain(tag).saturating_mul(each),
        Amount::OfEvent { x } => x.of(s.event()),
    }
}
