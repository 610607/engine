//! 待算名单和组合编号（#404）：批量重算时只算变了的，同样的组合只算一次。不认识任何规则。
//!
//! - [`Dirty`]：记下哪些行号要重算（记几次都只算一次），取出时从小到大，取完清空。
//! - [`Interner`]：一组整数（排好序、不重复）编成一个组合编号，按第一次见到的先后编号；同样的
//!   一组永远是同一个编号。游戏拿两个组合编号当键，把“这两种组合碰上的结果”记下来共用。
//!
//! 确定性：取出的先后只看行号，组合编号只看第一次见到的先后，和怎么存无关。

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// 要重算的行号。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dirty {
    marked: Vec<bool>,
    list: Vec<u32>,
}

impl Dirty {
    /// 记下 `row`（已经记过的不重复记）。
    pub fn mark(&mut self, row: u32) {
        let i = row as usize;
        if i >= self.marked.len() {
            self.marked.resize(i + 1, false);
        }
        if !self.marked[i] {
            self.marked[i] = true;
            self.list.push(row);
        }
    }

    pub fn is_marked(&self, row: u32) -> bool {
        self.marked.get(row as usize).copied().unwrap_or(false)
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// 取出全部，从小到大，名单清空。
    pub fn take(&mut self) -> Vec<u32> {
        let mut out = std::mem::take(&mut self.list);
        for &r in &out {
            self.marked[r as usize] = false;
        }
        out.sort_unstable();
        out
    }
}

/// 一组整数 → 组合编号。
#[derive(Clone, Debug, Default)]
pub struct Interner {
    ids: BTreeMap<Box<[u32]>, u32>,
    sets: Vec<Box<[u32]>>,
}

impl Interner {
    /// `set` 的组合编号（要排好序、不重复；第一次见到时编新号）。
    pub fn intern(&mut self, set: &[u32]) -> u32 {
        debug_assert!(set.windows(2).all(|w| w[0] < w[1]));
        if let Some(&id) = self.ids.get(set) {
            return id;
        }
        let id = self.sets.len() as u32;
        self.sets.push(set.into());
        self.ids.insert(set.into(), id);
        id
    }

    /// 已经编过号的话是几号。
    pub fn get(&self, set: &[u32]) -> Option<u32> {
        self.ids.get(set).copied()
    }

    /// 编号 `id` 的那一组。
    pub fn set(&self, id: u32) -> &[u32] {
        &self.sets[id as usize]
    }

    pub fn len(&self) -> usize {
        self.sets.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sets.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dirty_rows_come_out_once_and_in_order() {
        let mut d = Dirty::default();
        for r in [9, 2, 9, 0, 2, 5] {
            d.mark(r);
        }
        assert!(d.is_marked(5) && !d.is_marked(4) && !d.is_marked(100));
        assert_eq!(d.take(), vec![0, 2, 5, 9]);
        assert!(d.is_empty() && !d.is_marked(9));
        d.mark(9);
        assert_eq!(d.take(), vec![9]);
    }

    #[test]
    fn the_same_set_gets_the_same_number_in_first_seen_order() {
        let mut i = Interner::default();
        assert_eq!(i.intern(&[3, 7]), 0);
        assert_eq!(i.intern(&[]), 1);
        assert_eq!(i.intern(&[3, 7]), 0);
        assert_eq!(i.intern(&[1]), 2);
        assert_eq!(i.get(&[1]), Some(2));
        assert_eq!(i.get(&[2]), None);
        assert_eq!(i.set(0), &[3, 7]);
        assert_eq!(i.len(), 3);
    }
}
