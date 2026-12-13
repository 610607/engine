//! 标签袋（#1 E2）：一个载体身上的标签和层数。不认识任何一个游戏，也不认识载体是什么：实体、
//! 容器、整局各放一个都行（“标签是一等公民，实体和容器只是载体”）。
//!
//! - 标签是游戏给的编号（`u32`，和反应表 [`crate::rules::react::Tree`] 的键是同一套）。
//! - 每个标签有层数，至少 1 层才算“带着”。只有“有没有”的标签上限是 1；层数上限、互斥组、
//!   翻页抄给谁由游戏答（[`TagRules`]）。
//! - [`Bag::add`] 加层数：压到上限，超出的数交回去（溢出由游戏处理，比如转成一件事），
//!   同一互斥组里原来那个摘掉，也交回去。
//! - [`Bag::take`] 拿走几层，[`Bag::drain`] 读并清空（“消耗全部层数”是一步，中间没人能插）。
//! - [`Bag::page`] 翻页：到边界时（一拍、离层、一回合……，边界是游戏的）把甲的层数抄给乙
//!   （“上一步挨过打”）。
//!
//! 存法是按编号排好的 `(标签, 层数)` 小数组：一个人身上通常只有几个到十几个标签，二分查找比
//! 哈希表快，也不用为每个人开一张表。按编号升序遍历，结果和顺序都固定。

use serde::{Deserialize, Serialize};

/// 游戏对标签的规矩。
pub trait TagRules {
    /// 层数上限（至少 1）；只有“有没有”的是 1。
    fn cap(&self, tag: u32) -> i32;
    /// 互斥组：同一组里一个载体最多带一个（档位、姿态）。
    fn group(&self, _tag: u32) -> Option<u32> {
        None
    }
    /// 翻页时这个标签的层数抄给谁（`hurt` → `hurt_prev`）。
    fn prev(&self, _tag: u32) -> Option<u32> {
        None
    }
}

/// 加层数的结果。
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Added {
    /// 加完以后几层。
    pub now: i32,
    /// 超出上限没加上的。
    pub over: i32,
    /// 同一互斥组里被摘掉的（标签、原来几层）。
    pub out: Option<(u32, i32)>,
}

/// 一个载体身上的标签：按编号升序的 `(标签, 层数)`，层数至少 1。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Bag {
    items: Vec<(u32, i32)>,
}

impl Bag {
    pub fn new() -> Bag {
        Bag::default()
    }

    fn at(&self, tag: u32) -> Result<usize, usize> {
        self.items.binary_search_by_key(&tag, |&(t, _)| t)
    }

    /// 几层（不带是 0）。
    pub fn n(&self, tag: u32) -> i32 {
        self.at(tag).map_or(0, |i| self.items[i].1)
    }

    /// 带着没有（至少 1 层）。
    pub fn has(&self, tag: u32) -> bool {
        self.at(tag).is_ok()
    }

    /// 一个标签都没有。
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// 带着几种标签。
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// 加 `n` 层（`n` 不大于 0 什么也不做）：压到上限，超出的交回去；同一互斥组里原来那个摘掉。
    pub fn add(&mut self, r: &impl TagRules, tag: u32, n: i32) -> Added {
        if n <= 0 {
            return Added {
                now: self.n(tag),
                ..Added::default()
            };
        }
        let mut out = None;
        if let Some(g) = r.group(tag) {
            if let Some(i) = self
                .items
                .iter()
                .position(|&(t, _)| t != tag && r.group(t) == Some(g))
            {
                out = Some(self.items.remove(i));
            }
        }
        let cap = r.cap(tag).max(1);
        match self.at(tag) {
            Ok(i) => {
                let was = self.items[i].1;
                let now = (was as i64 + n as i64).min(cap as i64) as i32;
                self.items[i].1 = now;
                Added {
                    now,
                    over: (was as i64 + n as i64 - now as i64) as i32,
                    out,
                }
            }
            Err(i) => {
                let now = n.min(cap);
                self.items.insert(i, (tag, now));
                Added {
                    now,
                    over: n - now,
                    out,
                }
            }
        }
    }

    /// 设成正好 `n` 层（压到 0 和上限之间；0 是摘掉）。互斥组照 [`Bag::add`]。返回原来几层。
    pub fn set(&mut self, r: &impl TagRules, tag: u32, n: i32) -> i32 {
        let Ok(i) = self.at(tag) else {
            if n > 0 {
                self.add(r, tag, n);
            }
            return 0;
        };
        let was = self.items[i].1;
        if n <= 0 {
            self.items.remove(i);
        } else if r.group(tag).is_none() {
            // 已经带着、又不在互斥组里：原地改层数，不用先摘再插。
            self.items[i].1 = n.min(r.cap(tag).max(1));
        } else {
            self.items.remove(i);
            self.add(r, tag, n);
        }
        was
    }

    /// 拿走至多 `n` 层，返回实际拿走的；拿光了就不带了。
    pub fn take(&mut self, tag: u32, n: i32) -> i32 {
        let Ok(i) = self.at(tag) else { return 0 };
        if n <= 0 {
            return 0;
        }
        let got = n.min(self.items[i].1);
        self.items[i].1 -= got;
        if self.items[i].1 == 0 {
            self.items.remove(i);
        }
        got
    }

    /// 读并清空：返回原来几层。
    pub fn drain(&mut self, tag: u32) -> i32 {
        match self.at(tag) {
            Ok(i) => self.items.remove(i).1,
            Err(_) => 0,
        }
    }

    /// 带着的标签，按编号升序、不重复。
    pub fn keys(&self) -> impl Iterator<Item = u32> + '_ {
        self.items.iter().map(|&(t, _)| t)
    }

    /// 带着的标签和层数，按编号升序。
    pub fn iter(&self) -> impl Iterator<Item = (u32, i32)> + '_ {
        self.items.iter().copied()
    }

    /// 翻页：`tags` 里每个声明了 [`TagRules::prev`] 的，把现在的层数抄给它（没带就让它也不带）。
    /// 按 `tags` 的先后抄，抄的是翻页前的层数。
    pub fn page(&mut self, r: &impl TagRules, tags: &[u32]) {
        let before: Vec<(u32, i32)> = tags
            .iter()
            .filter_map(|&t| r.prev(t).map(|p| (p, self.n(t))))
            .collect();
        for (p, n) in before {
            self.set(r, p, n);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 0 是有没有；1 叠到 3；2、3 同一组；4 翻页抄给 5。
    struct R;
    impl TagRules for R {
        fn cap(&self, t: u32) -> i32 {
            if t == 1 {
                3
            } else {
                1
            }
        }
        fn group(&self, t: u32) -> Option<u32> {
            (t == 2 || t == 3).then_some(0)
        }
        fn prev(&self, t: u32) -> Option<u32> {
            (t == 4).then_some(5)
        }
    }

    #[test]
    fn layers_cap_and_overflow() {
        let mut b = Bag::new();
        assert_eq!(b.add(&R, 1, 2).now, 2);
        let a = b.add(&R, 1, 4);
        assert_eq!((a.now, a.over), (3, 3));
        assert_eq!(b.take(1, 1), 1);
        assert_eq!(b.drain(1), 2);
        assert!(!b.has(1));
        assert_eq!(
            b.add(&R, 0, 5),
            Added {
                now: 1,
                over: 4,
                out: None
            }
        );
    }

    #[test]
    fn a_group_holds_one() {
        let mut b = Bag::new();
        b.add(&R, 2, 1);
        assert_eq!(b.add(&R, 3, 1).out, Some((2, 1)));
        assert_eq!(b.keys().collect::<Vec<_>>(), vec![3]);
        // 再加同一个不摘自己。
        assert_eq!(b.add(&R, 3, 1).out, None);
    }

    #[test]
    fn page_copies_this_to_prev() {
        let mut b = Bag::new();
        b.add(&R, 4, 1);
        b.page(&R, &[4]);
        assert!(b.has(5) && b.has(4));
        b.drain(4);
        b.page(&R, &[4]);
        assert!(!b.has(5));
        let s = serde_json::to_string(&b).unwrap();
        assert_eq!(serde_json::from_str::<Bag>(&s).unwrap(), b);
    }

    /// 设层数和“先摘掉再加”一样（原地改只是快）。
    #[test]
    fn set_matches_drain_then_add() {
        struct Odd;
        impl TagRules for Odd {
            fn cap(&self, tag: u32) -> i32 {
                1 + tag as i32 % 4
            }
            fn group(&self, tag: u32) -> Option<u32> {
                (tag % 3 == 0).then_some(0)
            }
        }
        let mut rng = crate::kernel::rng::Rng::new(3);
        let (mut a, mut b) = (Bag::new(), Bag::new());
        for _ in 0..5_000 {
            let (tag, n) = (rng.below(9), rng.range(-1, 7));
            let was = a.set(&Odd, tag, n);
            let old = b.drain(tag);
            if n > 0 {
                b.add(&Odd, tag, n);
            }
            assert_eq!((was, &a), (old, &b));
        }
    }
}
