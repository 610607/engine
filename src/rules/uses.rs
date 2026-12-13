//! 次数账：一样东西用过几次、还能不能再用。不认识任何一个游戏。
//!
//! “一样东西”是游戏的键（`K`）：一个技能、“谁用了哪一行”、“谁、哪一行、记在哪一本上（每回合的、
//! 每场的）”，都是一个键。上限不存在账里，问的时候给：同一本账里各样东西的上限可以不一样。
//! 一段时间过去（一轮、一场）由游戏清：全清（[`Uses::clear`]）或只留几样（[`Uses::retain`]）。
//!
//! 按键排好序存，查是二分；存档里是一列（键、次数），先后只看键。

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Uses<K> {
    rows: Vec<(K, u32)>,
}

impl<K> Default for Uses<K> {
    fn default() -> Self {
        Uses { rows: Vec::new() }
    }
}

impl<K: Copy + Ord> Uses<K> {
    fn find(&self, k: K) -> Result<usize, usize> {
        self.rows.binary_search_by(|(x, _)| x.cmp(&k))
    }

    /// `k` 用过几次。
    pub fn count(&self, k: K) -> u32 {
        self.find(k).map_or(0, |i| self.rows[i].1)
    }

    /// 记一次。
    pub fn note(&mut self, k: K) {
        match self.find(k) {
            Ok(i) => self.rows[i].1 += 1,
            Err(i) => self.rows.insert(i, (k, 1)),
        }
    }

    /// 还没到 `cap` 次（没有上限的总是没到）。
    pub fn under(&self, cap: Option<u32>, k: K) -> bool {
        cap.is_none_or(|n| self.count(k) < n)
    }

    /// 还没到 `cap` 次就记一次并返回 `true`。
    pub fn take(&mut self, cap: u32, k: K) -> bool {
        let open = self.count(k) < cap;
        if open {
            self.note(k);
        }
        open
    }

    /// 只留下 `keep` 说留的。
    pub fn retain(&mut self, keep: impl Fn(K) -> bool) {
        self.rows.retain(|&(k, _)| keep(k));
    }
}

impl<K> Uses<K> {
    /// 全清（新的一段开头）。
    pub fn clear(&mut self) {
        self.rows.clear();
    }

    /// 一笔都没记。
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_are_kept_per_key() {
        // 键是（谁、哪一行、哪一本）。
        let mut u: Uses<(usize, u32, bool)> = Uses::default();
        u.note((1, 7, false));
        u.note((2, 7, true));
        assert!(!u.under(Some(1), (1, 7, false)));
        assert!(u.under(Some(1), (1, 7, true)));
        assert!(u.under(None, (1, 7, false)));
        u.retain(|(_, _, per_target)| per_target);
        assert!(u.under(Some(1), (1, 7, false)));
        assert_eq!(u.count((2, 7, true)), 1);
    }

    #[test]
    fn take_stops_at_the_cap() {
        let mut u = Uses::default();
        assert!(u.take(1, 'a'));
        assert!(!u.take(1, 'a'), "一局一次");
        assert!(u.take(1, 'b'), "各记各的");
        u.clear();
        assert!(u.take(2, 'a') && u.take(2, 'a') && !u.take(2, 'a'));
        assert_eq!(u.count('a'), 2);
    }

    /// 和逐笔记、逐笔数的笨办法一样，存下来的先后只看键。
    #[test]
    fn matches_a_plain_list() {
        let mut rng = crate::kernel::rng::Rng::new(5);
        let (mut u, mut plain) = (Uses::default(), Vec::new());
        for _ in 0..400 {
            let k = (rng.below(6), rng.below(4) as u8);
            if rng.below(3) > 0 {
                u.note(k);
                plain.push(k);
            }
            assert_eq!(
                u.count(k) as usize,
                plain.iter().filter(|x| **x == k).count()
            );
        }
        assert!(u.rows.windows(2).all(|w| w[0].0 < w[1].0));
    }
}
