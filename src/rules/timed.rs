//! “每隔多久”（docs/design-v2-decouple.md“R8 记录”）：句式的时机 `every`，按游戏时钟的整倍数算。
//!
//! 一条“每隔 N 秒”的句式，在局面里放着至少一个带它的定义的实体时生效，在时钟走到 N 的整倍数的
//! 那几刻发生。和结算用的是同一种格子，所以什么也不用存，离线一次跳过和逐秒推进经过的是同样的
//! 几刻。时钟（游戏的 `kernel::clock::Timeline` 实现）问 [`next_after`] 下一刻是什么时候，每一刻
//! 发时钟事件；这一刻轮到谁按 [`due`] 定。做什么由游戏执行（这个游戏在 `mech/timed.rs`）。

use crate::kernel::entity::{DefId, Store};

/// 局面里放着（在某个容器里）至少一个实体的定义，按 `ids` 的顺序，同一个定义只算一次。
pub fn placed<'s, 'i: 's, S: Clone>(
    store: &'s Store<S>,
    ids: &'i [DefId],
) -> impl Iterator<Item = &'i DefId> + 's {
    ids.iter()
        .filter(move |id| store.iter().any(|e| e.def == **id && e.at.is_some()))
}

/// 这些间隔（秒，都大于 0）里最早一个严格晚于 `t` 的整倍数；一个也没有就 None。
pub fn next_after(periods: impl Iterator<Item = i64>, t: i64) -> Option<i64> {
    periods.map(|secs| (t.div_euclid(secs) + 1) * secs).min()
}

/// `t` 这一刻是不是“每隔 `secs` 秒”的一刻。
#[inline]
pub fn due(secs: i64, t: i64) -> bool {
    t.rem_euclid(secs) == 0
}
