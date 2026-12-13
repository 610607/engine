//! 事件总线：谁在听、按什么顺序、发生了几次。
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
//!
//! 引出的事怎么排队、办到几层，在 [`crate::rules::chain`]。

use crate::data::grammar::{Hears, Kind};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;
use std::marker::PhantomData;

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

/// 这一轮每种事件发生了几次（只记条件式数的那几种）。按种类的下标一格一个数；存档里是
/// “种类 → 次数”，没发生过的不写。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Counts<K: Kind> {
    n: Vec<u32>,
    _k: PhantomData<K>,
}

impl<K: Kind> Default for Counts<K> {
    fn default() -> Self {
        Counts {
            n: vec![0; K::ALL.len()],
            _k: PhantomData,
        }
    }
}

impl<K: Kind> Counts<K> {
    pub fn new() -> Self {
        Self::default()
    }

    /// 这种事件发生了几次。
    #[inline]
    pub fn get(&self, k: K) -> u32 {
        self.n[k.index()]
    }

    /// 新的一轮：全部归零。
    pub fn clear(&mut self) {
        self.n.fill(0);
    }
}

impl<K: Kind> Serialize for Counts<K> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_map(
            K::ALL
                .iter()
                .zip(&self.n)
                .filter(|(_, &n)| n > 0)
                .map(|(k, n)| (*k, *n))
                .collect::<BTreeMap<K, u32>>(),
        )
    }
}

impl<'de, K: Kind> Deserialize<'de> for Counts<K> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let mut c = Counts::new();
        for (k, n) in BTreeMap::<K, u32>::deserialize(d)? {
            c.n[k.index()] = n;
        }
        Ok(c)
    }
}

/// 记一次：`counted` 是“有条件式数这种事件”（读内容时收的订阅）。
#[inline]
pub fn count<K: Kind>(done: &mut Counts<K>, counted: bool, k: K) {
    if counted {
        done.n[k.index()] += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    enum Ev {
        Zed,
        Hit,
        Miss,
    }
    impl Kind for Ev {
        const ALL: &'static [Ev] = &[Ev::Zed, Ev::Hit, Ev::Miss];
        type Slots = [u16; 5];
        const SLOTS: [u16; 5] = [0; 5];
        fn index(self) -> usize {
            self as usize
        }
    }

    /// 存下来和“种类 → 次数”的有序表一个样：没发生过的不写，按种类的先后。
    #[test]
    fn counts_save_like_a_map() {
        let mut c = Counts::new();
        let mut map = BTreeMap::new();
        for (on, k) in [
            (true, Ev::Miss),
            (true, Ev::Hit),
            (false, Ev::Zed),
            (true, Ev::Miss),
        ] {
            count(&mut c, on, k);
            if on {
                *map.entry(k).or_insert(0u32) += 1;
            }
        }
        assert_eq!((c.get(Ev::Zed), c.get(Ev::Hit), c.get(Ev::Miss)), (0, 1, 2));
        let text = serde_json::to_string(&c).unwrap();
        assert_eq!(text, serde_json::to_string(&map).unwrap());
        assert_eq!(serde_json::from_str::<Counts<Ev>>(&text).unwrap(), c);
        c.clear();
        assert_eq!(serde_json::to_string(&c).unwrap(), "{}");
    }
}
