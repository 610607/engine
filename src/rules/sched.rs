//! 日程（重构第 3 步，合并了原来的“每隔多久” `timed`、睡下醒来里的补算 `missed`，和小游戏里各自
//! 手写的日程堆）：什么事在什么时刻发生，不认识任何一个游戏。
//!
//! 两种排法，一个模块：
//!
//! - **按时刻排的一件件事**（[`Schedule`]）：把“某一刻做某件事”放进去，按（时刻、放进去的先后）
//!   取出来。同一时刻先放的先做，所以同样的输入永远同样的先后。NPC 的下一步、街区的下一件事、
//!   回合制小地图里“到点的人”都放这里。一件事作废（换了承诺）不用去堆里找：事里带一个代数，
//!   取出来时游戏比一下就跳过（见 `tests/npc_town.rs`）。一块地方睡下时把它的事整批拿出来
//!   （[`Schedule::take`]），醒来时原样放回（[`Schedule::put_back`]，时刻和先后都不变）。
//! - **“每隔多久”的格子**（[`next_after`]、[`due`]、[`missed`]）：按时钟的整倍数，什么也不用存，
//!   离线一次跳过和逐秒推进经过的是同样的几刻；睡着期间错过了几次一次算出来。
//!
//! - **读秒**（[`Countdown`]）：每人一个倒数，推进时减，到零出手再上弦（攻速、每隔几秒的技能）。
//!   推进是游戏的事（比如只在有对手时推）；上弦分两种：从头数（多出的作废，攻击）和接着数
//!   （多出的算进下一次，定时技能）。变速只改下一次上弦的间隔，正在数的不动。
//!
//! 时钟本身（`kernel::clock`）只问“下一刻是什么时候、这一刻做什么”；游戏把这里的两种排法接到
//! 它上面（[`Schedule::next`] 和 [`next_after`] 取最早的）。

use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// 按时刻排的事。`J` 是游戏的事（一个小枚举，带上要的编号）。
#[derive(Clone, Debug)]
pub struct Schedule<J: Ord> {
    heap: BinaryHeap<Reverse<(i64, u64, J)>>,
    seq: u64,
}

impl<J: Ord> Default for Schedule<J> {
    fn default() -> Self {
        Schedule {
            heap: BinaryHeap::new(),
            seq: 0,
        }
    }
}

impl<J: Ord + Copy> Schedule<J> {
    /// 在 `at` 这一刻做 `job`，排在这一刻已经放进去的后面。
    pub fn at(&mut self, at: i64, job: J) {
        self.seq += 1;
        self.heap.push(Reverse((at, self.seq, job)));
    }

    /// 最早一件事的时刻。
    pub fn next(&self) -> Option<i64> {
        self.heap.peek().map(|Reverse((t, _, _))| *t)
    }

    /// 取出最早一件不晚于 `until` 的事（时刻和事）；没有就 `None`。
    pub fn pop_until(&mut self, until: i64) -> Option<(i64, J)> {
        let &Reverse((t, _, _)) = self.heap.peek()?;
        if t > until {
            return None;
        }
        self.heap.pop().map(|Reverse((t, _, j))| (t, j))
    }

    /// 拿出所有 `pick` 选中的事（连同先后号），剩下的照旧排着。
    pub fn take(&mut self, mut pick: impl FnMut(&J) -> bool) -> Vec<(i64, u64, J)> {
        let mut out = Vec::new();
        let mut rest = Vec::with_capacity(self.heap.len());
        for Reverse(e) in std::mem::take(&mut self.heap).into_vec() {
            if pick(&e.2) {
                out.push(e);
            } else {
                rest.push(Reverse(e));
            }
        }
        out.sort_unstable();
        self.heap = BinaryHeap::from(rest);
        out
    }

    /// 把 [`take`](Schedule::take) 拿出来的一件原样放回（时刻和先后号都不变）。
    pub fn put_back(&mut self, at: i64, seq: u64, job: J) {
        self.heap.push(Reverse((at, seq, job)));
    }

    /// 只留 `keep` 选中的事。
    pub fn retain(&mut self, mut keep: impl FnMut(&J) -> bool) {
        self.heap.retain(|Reverse((_, _, j))| keep(j));
    }

    /// 排着的事（时刻、先后号、事），按先后排好：比较两份日程、存档用。
    pub fn entries(&self) -> Vec<(i64, u64, J)> {
        let mut v: Vec<_> = self.heap.iter().map(|Reverse(e)| *e).collect();
        v.sort_unstable();
        v
    }

    /// 一共放进去过几件（下一件的先后号就是它加一）。
    pub fn issued(&self) -> u64 {
        self.seq
    }

    pub fn len(&self) -> usize {
        self.heap.len()
    }

    pub fn is_empty(&self) -> bool {
        self.heap.is_empty()
    }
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

/// 读秒（tower #653 写回）：一个倒数，单位由游戏定（比如毫秒）。见模块说明。
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Countdown {
    /// 还剩多久；不大于 0 就是到了。
    pub left: i64,
}

impl Countdown {
    /// 过 `first` 以后第一次到。
    pub fn new(first: i64) -> Countdown {
        Countdown { left: first }
    }

    /// 推进 `dt`，到了返回 true（到了以后不上弦就一直是到了）。
    pub fn run(&mut self, dt: i64) -> bool {
        self.left -= dt;
        self.left <= 0
    }

    /// 从头数：下一次在 `every` 以后，这一次多出的作废。
    pub fn reload(&mut self, every: i64) {
        self.left = every;
    }

    /// 接着数：下一次在这一次该到的那刻再过 `every`，多出的算进去。
    pub fn carry(&mut self, every: i64) {
        self.left += every;
    }

    /// 推进 `dt`，接着数，这段时间里到了几次（`every` 大于 0）。一次推进一大段和一小段一小段推进
    /// 到的次数一样、剩下的一样。
    pub fn run_carry(&mut self, dt: i64, every: i64) -> u64 {
        assert!(every > 0, "every must be positive");
        self.left -= dt;
        if self.left > 0 {
            return 0;
        }
        let n = (-self.left) / every + 1;
        self.left += n * every;
        n as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_instant_keeps_the_order_things_were_put_in() {
        let mut s: Schedule<u8> = Schedule::default();
        s.at(5, 3);
        s.at(2, 9);
        s.at(5, 1);
        assert_eq!(s.next(), Some(2));
        assert_eq!(s.pop_until(4), Some((2, 9)));
        assert_eq!(s.pop_until(4), None);
        let away = s.take(|&j| j == 3);
        assert_eq!(away.len(), 1);
        assert_eq!(s.pop_until(9), Some((5, 1)));
        let (t, q, j) = away[0];
        s.put_back(t, q, j);
        s.at(5, 7);
        assert_eq!(s.pop_until(9), Some((5, 3)));
        assert_eq!(s.pop_until(9), Some((5, 7)));
        assert!(s.is_empty());
    }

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
            let mut stepped = 0;
            for t in next..=to.max(next) {
                if t <= to && (t - next).rem_euclid(every) == 0 {
                    stepped += 1;
                }
            }
            assert_eq!(missed(next, every, to).0, stepped);
        }
    }

    #[test]
    fn every_lands_on_multiples() {
        assert_eq!(next_after([60, 45].into_iter(), 50), Some(60));
        assert_eq!(next_after([60, 45].into_iter(), 60), Some(90));
        assert!(due(45, 90) && !due(45, 100));
    }

    #[test]
    fn countdown_reload_drops_the_overshoot_and_carry_keeps_it() {
        let mut a = Countdown::new(5);
        assert!(!a.run(3));
        assert!(a.run(3)); // 多出 1
        a.reload(5);
        assert_eq!(a.left, 5);
        let mut b = Countdown::new(5);
        b.run(6);
        b.carry(5);
        assert_eq!(b.left, 4);
    }

    #[test]
    fn run_carry_in_one_go_or_in_steps_agrees() {
        for (first, every, dt, steps) in [(5, 3, 1, 20), (1, 4, 3, 9), (7, 7, 2, 30), (0, 2, 5, 4)]
        {
            let mut one = Countdown::new(first);
            let n1 = one.run_carry(dt * steps, every);
            let mut many = Countdown::new(first);
            let n2: u64 = (0..steps).map(|_| many.run_carry(dt, every)).sum();
            assert_eq!((n1, one), (n2, many), "{first} {every} {dt} {steps}");
            assert!(one.left > 0 && one.left <= every);
        }
    }
}
