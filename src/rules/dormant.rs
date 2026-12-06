//! 睡下和醒来（#210 第六步）：没人在玩的一块（一片区域、一张图）可以睡下：游戏把它的细节收成一份
//! 摘要放在这里，睡着的时候不进日程、不进感知、不花算力；醒来时取回摘要，按摘要规则一口气补上
//! 睡着那段时间，再把细节放回去。睡下、醒来是两个明确的动作，由游戏决定什么时候做。
//!
//! 这里只管“谁睡着、几点睡的、摘要是什么”，和“每隔多久一次的事，睡着期间错过几次”的算法
//! （[`missed`]）。摘要长什么样、怎么补，是游戏的。游戏要保证：睡下再醒来、中间什么都没发生，
//! 局面和没睡过一样（`engine/tests/npc_town.rs` 钉住）。

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// 一块睡着的：几点睡下的，和游戏收起来的摘要。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Nap<S> {
    pub since: i64,
    pub summary: S,
}

/// 睡着的那几块，按编号排（遍历顺序固定）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dormant<R: Ord, S> {
    asleep: BTreeMap<R, Nap<S>>,
}

impl<R: Ord, S> Default for Dormant<R, S> {
    fn default() -> Self {
        Dormant {
            asleep: BTreeMap::new(),
        }
    }
}

impl<R: Ord + Copy, S> Dormant<R, S> {
    /// 睡下。已经睡着的不再睡一次：摘要原样还给游戏（`Err`）。
    pub fn sleep(&mut self, r: R, at: i64, summary: S) -> Result<(), S> {
        if self.asleep.contains_key(&r) {
            return Err(summary);
        }
        self.asleep.insert(r, Nap { since: at, summary });
        Ok(())
    }

    /// 醒来：取回摘要（没睡着是 None）。
    pub fn wake(&mut self, r: R) -> Option<Nap<S>> {
        self.asleep.remove(&r)
    }

    pub fn is_asleep(&self, r: R) -> bool {
        self.asleep.contains_key(&r)
    }

    pub fn get(&self, r: R) -> Option<&Nap<S>> {
        self.asleep.get(&r)
    }

    /// 睡着的有几块。
    pub fn len(&self) -> usize {
        self.asleep.len()
    }

    pub fn is_empty(&self) -> bool {
        self.asleep.is_empty()
    }

    /// 睡着的，按编号。
    pub fn iter(&self) -> impl Iterator<Item = (R, &Nap<S>)> + '_ {
        self.asleep.iter().map(|(r, n)| (*r, n))
    }
}

/// 一件“从 `next` 起每隔 `every` 秒一次”的事，到 `to`（含）为止错过了几次，和错过以后的下一次。
/// `to` 早于 `next` 时是零次，下一次还是 `next`。
pub fn missed(next: i64, every: i64, to: i64) -> (u64, i64) {
    assert!(every > 0, "every must be positive");
    if to < next {
        return (0, next);
    }
    let n = (to - next) / every + 1;
    (n as u64, next + n * every)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missed_counts_like_stepping() {
        for (next, every, to) in [
            (10, 5, 9),
            (10, 5, 10),
            (10, 5, 14),
            (10, 5, 15),
            (0, 7, 100),
        ] {
            let (mut n, mut t) = (0u64, next);
            while t <= to {
                n += 1;
                t += every;
            }
            assert_eq!(missed(next, every, to), (n, t), "{next} {every} {to}");
        }
    }

    #[test]
    fn sleeping_twice_hands_the_summary_back() {
        let mut d: Dormant<u32, &str> = Dormant::default();
        assert_eq!(d.sleep(3, 100, "a"), Ok(()));
        assert_eq!(d.sleep(3, 200, "b"), Err("b"));
        assert!(d.is_asleep(3));
        assert_eq!(
            d.wake(3),
            Some(Nap {
                since: 100,
                summary: "a"
            })
        );
        assert!(d.is_empty());
        assert_eq!(d.wake(3), None);
    }
}
