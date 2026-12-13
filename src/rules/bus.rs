//! 事件总线（docs/design-v2-decouple.md“第二阶段”R4，“R4 记录”；R8 起在规则层）。
//!
//! 游戏在事情发生的地方发事件（`data::grammar::Event`）；这里管“谁在听、按什么顺序”：
//!
//! - **订阅表**（[`Subs`]）：一张句式表按事件种类分好的下标（外加常驻那一格），表内按句式的
//!   先后，用计数排序建，不用哈希表。读内容时或一个听众出场时建一次，分发时不再按时机筛整张表。
//! - **分发**（[`heard`]）：一群按固定顺序站着的听众（[`Hall`]：一场战斗里的单位、地图上放着的
//!   东西……），每个带一张句式表和它的订阅表。事情发生在某一个听众身上时只有它听；否则按听众的
//!   顺序、每个听众按自己表里的先后，问游戏“这个听众这会儿听不听”“这条的条件成立没有”，成立的
//!   交回去由发事件的地方执行。
//! - **计数**（[`count`]）：条件式里有人数它（`{"count": …}`）的事件，这一轮发生了几次。
//! - **连锁**（[`Cascade`]）：引出的事先进先出排队，一层层往下，超过上限截断并记数；可以带查档点
//!   （[`Cascade::run_settled`]）：每办完一件事查一次档，跨档的事深一层（`rules::band`）。
//!
//! 这个游戏的地图上的分发在 `mech/bus.rs`，战斗里的在 `battle/listen.rs`。

use crate::data::grammar::{Hears, Kind};
use std::collections::BTreeMap;

/// 一张句式表的订阅表：每种事件由表里哪几条句式听（下标，按表里的先后），外加常驻的那几条。
/// 什么也不听的不进表。
#[derive(Clone, Debug)]
pub struct Subs<K: Kind> {
    /// 第 `k` 种事件的订阅者是 `idx[off[k]..off[k + 1]]`；倒数第二格起是常驻的。
    off: K::Slots,
    idx: Vec<u16>,
}

impl<K: Kind> Default for Subs<K> {
    fn default() -> Self {
        Subs {
            off: K::SLOTS,
            idx: Vec::new(),
        }
    }
}

impl<K: Kind> Subs<K> {
    /// 常驻那一格在 `off` 里的位置。
    const STANDING: usize = K::ALL.len();

    /// 按一张句式表建表（第 `i` 项是表里第 `i` 条在听什么）。
    pub fn build(hears: impl IntoIterator<Item = Hears<K>>) -> Subs<K> {
        let slots: Vec<(usize, u16)> = hears
            .into_iter()
            .enumerate()
            .filter_map(|(i, h)| {
                let slot = match h {
                    Hears::Nothing => return None,
                    Hears::Standing => Self::STANDING,
                    Hears::Event(k) => k.index(),
                };
                Some((slot, i as u16))
            })
            .collect();
        // Counting sort: stable, so each slot keeps table order.
        let mut off = K::SLOTS;
        {
            let off = off.as_mut();
            assert_eq!(
                off.len(),
                Self::STANDING + 2,
                "Kind::SLOTS is ALL.len() + 2 long"
            );
            for (slot, _) in &slots {
                off[slot + 1] += 1;
            }
            for k in 1..off.len() {
                off[k] += off[k - 1];
            }
        }
        let mut next = off.clone();
        let mut idx = vec![0u16; slots.len()];
        for (slot, i) in slots {
            let at = &mut next.as_mut()[slot];
            idx[*at as usize] = i;
            *at += 1;
        }
        Subs { off, idx }
    }

    /// 听这种事件的句式（下标），按表里的先后。
    #[inline]
    pub fn of(&self, k: K) -> &[u16] {
        self.slot(k.index())
    }

    /// 常驻的句式（下标），按表里的先后。
    #[inline]
    pub fn standing(&self) -> &[u16] {
        self.slot(Self::STANDING)
    }

    #[inline]
    fn slot(&self, k: usize) -> &[u16] {
        let off = self.off.as_ref();
        &self.idx[off[k] as usize..off[k + 1] as usize]
    }
}

/// 一群按固定顺序站着的听众（下标 `0..size()`），每个带一张句式表（`'a` 借的）和它的订阅表。
pub trait Hall<'a, K: Kind> {
    /// 表里的一条（比如“来源 + 句式”）。
    type Rule: 'a;
    fn size(&self) -> usize;
    fn subs(&self, who: usize) -> &Subs<K>;
    fn rules(&self, who: usize) -> &'a [Self::Rule];
}

/// 分发一个事件：`only` 是事情发生在的那一个听众（只有它听），None 是全体按顺序听，其中
/// `listens` 说不的跳过。每个听众按自己表里的先后，`holds` 成立的交出来：(听众, 那一条)。
pub fn heard<'s, 'a, K, H, L, C>(
    hall: &'s H,
    kind: K,
    only: Option<usize>,
    listens: L,
    holds: C,
) -> Heard<'s, 'a, K, H, L, C>
where
    K: Kind,
    H: Hall<'a, K>,
    L: FnMut(usize) -> bool,
    C: FnMut(usize, &'a H::Rule) -> bool,
{
    let (crowd, u) = match only {
        Some(u) => (false, u),
        None => (true, 0),
    };
    Heard {
        hall,
        kind,
        crowd,
        u,
        k: 0,
        listens,
        holds,
        _a: std::marker::PhantomData,
    }
}

/// [`heard`] 的结果。
pub struct Heard<'s, 'a, K, H, L, C> {
    hall: &'s H,
    kind: K,
    /// 全体按顺序听（false：只有 `u` 这一个）。
    crowd: bool,
    u: usize,
    k: usize,
    listens: L,
    holds: C,
    _a: std::marker::PhantomData<&'a ()>,
}

impl<'s, 'a, K, H, L, C> Iterator for Heard<'s, 'a, K, H, L, C>
where
    K: Kind,
    H: Hall<'a, K>,
    L: FnMut(usize) -> bool,
    C: FnMut(usize, &'a H::Rule) -> bool,
{
    type Item = (usize, &'a H::Rule);

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        let n = self.hall.size();
        while self.u < n {
            if !self.crowd || (self.listens)(self.u) {
                let rules = self.hall.rules(self.u);
                let subs = self.hall.subs(self.u).of(self.kind);
                while self.k < subs.len() {
                    let r = &rules[subs[self.k] as usize];
                    self.k += 1;
                    if (self.holds)(self.u, r) {
                        return Some((self.u, r));
                    }
                }
            }
            if !self.crowd {
                break;
            }
            self.u += 1;
            self.k = 0;
        }
        self.u = n;
        None
    }
}

/// 这一轮每种事件发生了几次（只记条件式数的那几种）。
pub type Counts<K> = BTreeMap<K, u32>;

/// 记一次：`counted` 是“有条件式数这种事件”（读内容时收的订阅）。
#[inline]
pub fn count<K: Kind>(done: &mut Counts<K>, counted: bool, k: K) {
    if counted {
        *done.entry(k).or_insert(0) += 1;
    }
}

/// 连锁：一件事引出的事排在后面先进先出地办，引出的比引它的深一层；超过上限的不再引出，记一笔截断。
///
/// 用法：游戏在事情发生的地方 [`emit`](Cascade::emit)；不在办事的时候（[`busy`](Cascade::busy) 为假），
/// 接着 `while let Some(e) = c.next() { 办 e（办的时候可以再 emit） }`，办完 [`done`](Cascade::done)。
/// 顶层发的事是第 1 层；办第 `d` 层时发的事是第 `d + 1` 层；层数超过 `cap` 的丢掉。
/// 不存在局面里：办完一串就空了，截断数由游戏自己记。
#[derive(Clone, Debug, Default)]
pub struct Cascade<E> {
    queue: std::collections::VecDeque<(E, u32)>,
    /// 正在办的那件的层数（0：没在办）。
    depth: u32,
    cap: u32,
    cut: u32,
}

impl<E> Cascade<E> {
    /// 层数上限 `cap`（1：只办顶层发的事，不引出任何事）。
    pub fn new(cap: u32) -> Cascade<E> {
        Cascade {
            queue: std::collections::VecDeque::new(),
            depth: 0,
            cap,
            cut: 0,
        }
    }

    /// 改上限（比如天赋加了连锁层数），下一件 emit 起生效。
    pub fn set_cap(&mut self, cap: u32) {
        self.cap = cap;
    }

    pub fn cap(&self) -> u32 {
        self.cap
    }

    /// 发一件事。排上了返回它的层数；超过上限返回 None，截断数加一。
    pub fn emit(&mut self, e: E) -> Option<u32> {
        let d = self.depth + 1;
        if d > self.cap {
            self.cut += 1;
            return None;
        }
        self.queue.push_back((e, d));
        Some(d)
    }

    /// 取下一件来办，从这时起“正在办”的层数是它的。
    pub fn next(&mut self) -> Option<E> {
        let (e, d) = self.queue.pop_front()?;
        self.depth = d;
        Some(e)
    }

    /// 正在办一串（取出过一件，还没 [`done`](Cascade::done)）。
    pub fn busy(&self) -> bool {
        self.depth > 0
    }

    /// 正在办的那件的层数，0 是没在办。
    pub fn depth(&self) -> u32 {
        self.depth
    }

    /// 一串办完：层数归零，没办的扔掉。
    pub fn done(&mut self) {
        self.depth = 0;
        self.queue.clear();
    }

    /// 到现在一共截断了几件。
    pub fn cut(&self) -> u32 {
        self.cut
    }

    /// 发一件事，没在办就连着把整串办完：`handle` 办一件，办的时候可以往同一个连锁里再发。
    /// 已经在办（`handle` 里又调了它）时只排队。返回这件排上没有。
    pub fn run(&mut self, e: E, mut handle: impl FnMut(&mut Cascade<E>, E)) -> bool {
        let ok = self.emit(e).is_some();
        if self.busy() {
            return ok;
        }
        while let Some(x) = self.next() {
            handle(self, x);
        }
        self.done();
        ok
    }

    /// 发一件事，没在办就连着办完，带查档点（时序见 `rules::band`、docs/timing.md）：
    /// 先在第 0 层查一次（顶层那一段写过的量，查出的跨档排在刚发的事后面，第 1 层），之后每办完
    /// 一件查一次（查出的比它深一层）。已经在办时只排队。返回这件排上没有。
    pub fn run_settled(&mut self, e: E, g: &mut impl Settle<E>) -> bool {
        let ok = self.emit(e).is_some();
        if !self.busy() {
            self.drain_settled(g);
        }
        ok
    }

    /// 把已经排着的事带查档点办完（见 [`Cascade::run_settled`]）：顶层那一段写完、发完事以后叫它。
    /// 已经在办时什么也不做。
    pub fn drain_settled(&mut self, g: &mut impl Settle<E>) {
        if self.busy() {
            return;
        }
        g.settle(self);
        while let Some(x) = self.next() {
            g.handle(self, x);
            g.settle(self);
        }
        self.done();
    }
}

/// 带查档点的连锁要游戏做的两件事。
pub trait Settle<E> {
    /// 办一件事（办的时候可以往连锁里再发）。
    fn handle(&mut self, c: &mut Cascade<E>, e: E);
    /// 查档点：刚办完一件事（或顶层那一段），把这期间写过的量里跨了档的发进连锁
    /// （`rules::band::Bands::settle`）。没写过带档位的量时什么也不做。
    fn settle(&mut self, c: &mut Cascade<E>);
}

#[cfg(test)]
mod tests {
    use super::Cascade;

    /// 事件 n 引出 2n 和 2n+1（n < 8 时）：办的顺序一层层，第 3 层以下截断。
    #[test]
    fn cascade_goes_level_by_level_and_cuts_past_the_cap() {
        let mut c = Cascade::new(3);
        let mut seen = Vec::new();
        assert!(c.run(1u32, |c, n| {
            seen.push((n, c.depth()));
            if n < 8 {
                c.emit(2 * n);
                c.emit(2 * n + 1);
            }
        }));
        assert_eq!(
            seen,
            [(1, 1), (2, 2), (3, 2), (4, 3), (5, 3), (6, 3), (7, 3)]
        );
        assert_eq!(c.cut(), 8);
        assert!(!c.busy());
        assert_eq!(c.depth(), 0);
    }

    #[test]
    fn emitting_while_busy_only_queues() {
        let mut c = Cascade::new(2);
        let mut seen = Vec::new();
        c.run(0u32, |c, n| {
            seen.push(n);
            if n == 0 {
                // 办事时又从“顶层入口”发：只排队，不重入。
                assert!(c.run(1, |_, _| panic!("re-entered")));
            }
        });
        assert_eq!(seen, [0, 1]);
    }

    #[test]
    fn cap_one_never_chains() {
        let mut c = Cascade::new(1);
        let mut n = 0;
        c.run((), |c, ()| {
            n += 1;
            assert_eq!(c.emit(()), None);
        });
        assert_eq!((n, c.cut()), (1, 1));
    }
}
