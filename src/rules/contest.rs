//! 回合小局的零件（重构第 9b 步）：一局里每个人手上的**点数**（行动点、被动点……，每轮补满）
//! 和**限次**（一局一次、一轮一次的技能）。回合骨架是 [`rules::turns`](super::turns)，两边
//! 碰上会怎样是 [`rules::react`](super::react)；这里只管“还剩几点、这一下还能不能用”。
//!
//! 战斗（`mech::battle`：行动点、被动点）和集市小游戏（`tests/market.rs`：出价的行动点、激将的
//! 被动点、一局一次的谈判技能）用的是同一套。不认识任何一个游戏。

/// 一种点数：现在几点、补满是几点。花之前先问够不够（[`Points::can`]）；有的效果能让它暂时
/// 超过上限（多给一次行动），补满时回到上限。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Points {
    pub now: i32,
    pub max: i32,
}

impl Points {
    /// 满的，上限 `max`。
    pub fn full(max: i32) -> Self {
        Points { now: max, max }
    }

    /// 补满（每轮开头）。
    pub fn fill(&mut self) {
        self.now = self.max;
    }

    /// 够不够花 `n` 点。
    pub fn can(&self, n: i32) -> bool {
        self.now >= n
    }

    /// 还有没有点（大于 0）。
    pub fn left(&self) -> bool {
        self.now > 0
    }

    /// 花 `n` 点（够不够调用的人先问过）。
    pub fn spend(&mut self, n: i32) {
        self.now -= n;
    }

    /// 够就花掉 `n` 点并返回 `true`，不够不动。
    pub fn pay(&mut self, n: i32) -> bool {
        let ok = self.can(n);
        if ok {
            self.spend(n);
        }
        ok
    }

    /// 多给 `n` 点（可以超过上限）。
    pub fn gain(&mut self, n: i32) {
        self.now += n;
    }
}

/// 限次：一段时间里（一局、一轮）每样东西各能用几次。`K` 是游戏的（技能、谁对谁）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Limit<K> {
    per: u32,
    used: Vec<(K, u32)>,
}

impl<K: PartialEq> Default for Limit<K> {
    fn default() -> Self {
        Limit::new(1)
    }
}

impl<K: PartialEq> Limit<K> {
    /// 每样各能用 `per` 次。
    pub fn new(per: u32) -> Self {
        Limit {
            per,
            used: Vec::new(),
        }
    }

    /// `k` 还能不能用。
    pub fn open(&self, k: &K) -> bool {
        self.count(k) < self.per
    }

    /// 用了几次。
    pub fn count(&self, k: &K) -> u32 {
        self.used
            .iter()
            .find(|(x, _)| x == k)
            .map_or(0, |&(_, n)| n)
    }

    /// 还能用就记一次并返回 `true`。
    pub fn take(&mut self, k: K) -> bool {
        if !self.open(&k) {
            return false;
        }
        match self.used.iter_mut().find(|(x, _)| *x == k) {
            Some((_, n)) => *n += 1,
            None => self.used.push((k, 1)),
        }
        true
    }

    /// 新的一段（一轮开头清掉一轮一次的）。
    pub fn clear(&mut self) {
        self.used.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_fill_spend_and_overflow() {
        let mut g = Points::full(2);
        assert!(g.pay(2));
        assert!(!g.pay(1));
        assert!(!g.left());
        g.gain(1);
        assert!(g.can(1));
        g.gain(2);
        assert_eq!(g.now, 3);
        g.fill();
        assert_eq!(g.now, 2);
    }

    #[test]
    fn limits_count_per_thing_and_clear() {
        let mut l = Limit::new(1);
        assert!(l.take('a'));
        assert!(!l.take('a'));
        assert!(l.take('b'));
        l.clear();
        assert!(l.open(&'a'));
        let mut two = Limit::new(2);
        assert!(two.take(1) && two.take(1) && !two.take(1));
    }
}
