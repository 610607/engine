//! 回合小局的零件（重构第 9b 步）：一局里每个人手上的**点数**（行动点、被动点……，每轮补满）
//! 和**限次**（一局一次、一轮一次的技能）。回合骨架是 [`rules::turns`](super::turns)，两边
//! 碰上会怎样是 [`rules::react`](super::react)；这里只管“还剩几点、这一下还能不能用”。
//!
//! 战斗（`mech::battle`：行动点、被动点）和集市小游戏（`tests/market.rs`：出价的行动点、激将的
//! 被动点、一局一次的谈判技能）用的是同一套。不认识任何一个游戏。
//!
//! 可选的两件（卡牌这类游戏要的，别的游戏也能用）：
//!
//! - [`Pools`]：按名字的一组点数（费用、魔力、体力、金钱……），每种自己的补法（补满、每轮加几、
//!   不补）；一次付好几种，要么全付要么不付。
//! - [`Stack`]：响应。发动一件事以后，各方轮流可以响应（加一环），都不响应了再结算；每结算一环之前
//!   各方还能再响应（卡牌游戏叫“连锁”；这里叫响应，和自动引出的 `bus::Cascade` 分开）。结算顺序可选：后加的先结算、先加的先结算，或游戏自己排（比如按速度）。限次照
//!   [`Limit`] 算，由游戏在响应时问。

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

/// 一种点数怎么补（每轮开头）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Refill {
    /// 补满。
    #[default]
    Full,
    /// 加几点，不超过上限。
    Add(i32),
    /// 不补。
    Keep,
}

/// 按名字的一组点数。`K` 是游戏的（费用、魔力……）。按加进来的先后存。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pools<K> {
    pools: Vec<(K, Points, Refill)>,
}

impl<K> Default for Pools<K> {
    fn default() -> Self {
        Pools { pools: Vec::new() }
    }
}

impl<K: Copy + PartialEq> Pools<K> {
    /// 加一种（已经有的换成新的）。
    pub fn set(&mut self, k: K, p: Points, refill: Refill) {
        match self.pools.iter_mut().find(|(x, _, _)| *x == k) {
            Some(slot) => *slot = (k, p, refill),
            None => self.pools.push((k, p, refill)),
        }
    }

    /// 这一种（没有的是 `None`）。
    pub fn get(&self, k: K) -> Option<Points> {
        self.pools
            .iter()
            .find(|(x, _, _)| *x == k)
            .map(|&(_, p, _)| p)
    }

    pub fn get_mut(&mut self, k: K) -> Option<&mut Points> {
        self.pools
            .iter_mut()
            .find(|(x, _, _)| *x == k)
            .map(|(_, p, _)| p)
    }

    /// 每轮开头：每种按自己的补法补。
    pub fn refill(&mut self) {
        for (_, p, r) in &mut self.pools {
            match *r {
                Refill::Full => p.fill(),
                Refill::Add(n) => p.now = (p.now + n).min(p.max).max(p.now),
                Refill::Keep => {}
            }
        }
    }

    /// 付不付得起这一串（同一种写两次的加起来算；没有的那种付不起）。
    pub fn can_pay(&self, cost: &[(K, i32)]) -> bool {
        cost.iter().all(|&(k, _)| {
            let need: i32 = cost.iter().filter(|(x, _)| *x == k).map(|&(_, n)| n).sum();
            self.get(k).is_some_and(|p| p.can(need))
        })
    }

    /// 付得起就全付并返回 `true`，付不起一点不动。
    pub fn pay(&mut self, cost: &[(K, i32)]) -> bool {
        if !self.can_pay(cost) {
            return false;
        }
        for &(k, n) in cost {
            if let Some(p) = self.get_mut(k) {
                p.spend(n);
            }
        }
        true
    }

    /// 每种，按加进来的先后。
    pub fn iter(&self) -> impl Iterator<Item = (K, Points)> + '_ {
        self.pools.iter().map(|&(k, p, _)| (k, p))
    }
}

/// 响应里的结算顺序。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Resolve {
    /// 后加的先结算（卡牌的连锁）。
    #[default]
    LastFirst,
    /// 先加的先结算（排队）。
    FirstFirst,
    /// 游戏排：[`Links::rank`] 大的先结算，一样大的先加的先。
    Ranked,
}

/// 游戏给的：一叠响应里谁能响应、怎么排、结算时做什么。`L` 是一环（谁发动了什么、对着谁）。
pub trait Links<L> {
    /// 有几方能响应（轮流问，从 0 开始）。
    fn sides(&self) -> usize;
    /// 问第 `side` 方要不要响应：加一环就返回它（限次、费用由游戏在这里判和扣）。
    fn respond(&mut self, side: usize, chain: &[L]) -> Option<L>;
    /// `Resolve::Ranked` 时一环的先后（大的先）。
    fn rank(&self, _link: &L) -> i64 {
        0
    }
    /// 结算这一环。
    fn resolve(&mut self, link: L);
}

/// 响应（卡牌游戏叫“连锁”，这里叫响应，和 `rules::bus::Cascade` 的自动连锁分开）：还没结算的环，
/// 按加进来的先后。结算一环时，游戏在 [`Links::resolve`] 里跑一趟完整的自动连锁
/// （`Cascade::run_settled`），所以下一轮响应看到的是查过档的局面（docs/timing.md）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stack<L> {
    links: Vec<L>,
    order: Resolve,
}

impl<L> Stack<L> {
    pub fn new(order: Resolve) -> Self {
        Stack {
            links: Vec::new(),
            order,
        }
    }

    pub fn push(&mut self, link: L) {
        self.links.push(link);
    }

    pub fn len(&self) -> usize {
        self.links.len()
    }

    pub fn is_empty(&self) -> bool {
        self.links.is_empty()
    }

    /// 还没结算的环，按加进来的先后。
    pub fn links(&self) -> &[L] {
        &self.links
    }

    /// 取出下一个要结算的（`rank` 只在 `Resolve::Ranked` 时问）。
    pub fn next(&mut self, rank: impl Fn(&L) -> i64) -> Option<L> {
        if self.links.is_empty() {
            return None;
        }
        let i = match self.order {
            Resolve::LastFirst => self.links.len() - 1,
            Resolve::FirstFirst => 0,
            Resolve::Ranked => {
                let mut best = 0;
                for i in 1..self.links.len() {
                    if rank(&self.links[i]) > rank(&self.links[best]) {
                        best = i;
                    }
                }
                best
            }
        };
        Some(self.links.remove(i))
    }

    /// 响应的一轮：从 `first` 方起轮流问，有人加一环就从下一方接着问，所有方都连着不响应为止。
    /// 返回这一轮加了几环。
    pub fn window(&mut self, game: &mut impl Links<L>, first: usize) -> usize {
        let n = game.sides();
        if n == 0 {
            return 0;
        }
        let (mut who, mut passed, mut added) = (first % n, 0, 0);
        while passed < n {
            match game.respond(who, &self.links) {
                Some(l) => {
                    self.links.push(l);
                    added += 1;
                    passed = 0;
                }
                None => passed += 1,
            }
            who = (who + 1) % n;
        }
        added
    }

    /// 从这一环起跑完整条连锁：先响应一轮，然后每结算一环之前各方都能再响应。`first` 是先被问的
    /// 一方（通常是发动那一方的下一方）。返回结算的环数。
    pub fn run(&mut self, game: &mut impl Links<L>, first: usize) -> usize {
        let mut done = 0;
        loop {
            self.window(game, first);
            let Some(l) = self.next(|l| game.rank(l)) else {
                return done;
            };
            game.resolve(l);
            done += 1;
        }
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
