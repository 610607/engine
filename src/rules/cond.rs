//! 条件式在局面上怎么读（docs/design-v2-decouple.md“R5 记录”“R8 记录”）。
//!
//! 条件式的写法在数据层的通用部分（`data::grammar::cond`）。读的时候分三样：`read` 一个量
//! （游戏登记的，每个游戏自己写“怎么读”——一个没有兜底分支的 `match`，漏写编译不过）；`count`
//! 某种事件这一轮几次（事件总线记的，[`crate::rules::bus::Counts`]，这里直接读）；`event`
//! 眼前这件事（只有发事件的地方知道，地图上没有）。游戏给出 [`World`]，这里负责组合、比较和进度。

use crate::data::grammar::{Condition, Leaf, Reading, Vocab};
use crate::rules::bus::Counts;

/// 一个能读条件式的局面。
pub trait World<V: Vocab> {
    /// 读一个量（`None`：读不到，比如读一群人而一个人也没有）。
    fn read(&self, r: &Reading<V>) -> Option<i64>;
    /// 用 `r` 的参数（`of`、`tag`、`tile`、`id`）读另一个量 `q`：比较的右边是“另一个量的几成”时用。
    /// 默认抄一份 `r` 换掉量再读；热的地方游戏可以自己写，省掉这一份。
    fn read_as(&self, r: &Reading<V>, q: V::Qty) -> Option<i64> {
        self.read(&Reading { q, ..r.clone() })
    }
    /// 这一轮各种事件的次数（事件总线记的）。
    fn counts(&self) -> &Counts<V::Kind>;
    /// 眼前这件事合不合（1/0）；默认没有眼前的事。
    fn at_hand(&self, _f: &V::Filter) -> Option<i64> {
        None
    }
}

/// 底下一样的读数。
pub fn value<V: Vocab, W: World<V> + ?Sized>(w: &W, leaf: Leaf<V>) -> Option<i64> {
    match leaf {
        Leaf::Read(r) => w.read(r),
        Leaf::Other(r, q) => w.read_as(r, q),
        Leaf::Count(c) => Some(w.counts().get(&c.event).copied().unwrap_or(0) as i64),
        Leaf::Event(f) => w.at_hand(f),
    }
}

/// 条件成立没有。
pub fn holds<V: Vocab, W: World<V> + ?Sized>(w: &W, c: &Condition<V>) -> bool {
    c.holds(&mut |l| value(w, l))
}

/// 进度 (有, 要)，“有”不超过“要”；`never` 是 None（`Condition::progress`）。
pub fn progress<V: Vocab, W: World<V> + ?Sized>(w: &W, c: &Condition<V>) -> Option<(i64, i64)> {
    c.progress(&mut |l| value(w, l))
}
