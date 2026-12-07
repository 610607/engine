//! 成对索引（#404）：从（甲, 乙）两个整数键查编号，不认识任何规则。
//!
//! 一条是“甲、乙 → 编号”，乙可以不写（“任意”：甲在就算）。编号就是条目在建表时的下标。表在建
//! 的时候排好，按甲一段一段放，段里按乙、再按编号排，不写乙的排在段尾。
//!
//! 查的时候给“这一边”的几个甲和“那一边”的几个乙（都排好序），得到所有对得上的编号，从小到大、
//! 不重复。每一段用哪种查法看段有多长（混合查法）：
//!
//! - 段短：逐条看，乙在不在那一边的乙里（二分）；
//! - 段长：拿那一边的每个乙在段里二分。
//!
//! 所以查一次的花费和表有多大、键有多少种基本无关，只跟这一边和那一边各有几个键、命中多少条
//! 有关（报告页的基准：6.5 万种键时和 16 种时只差几倍）。结果只按编号排，和建表时的先后一致，
//! 同样的输入永远给出同样的输出。

use serde::{Deserialize, Serialize};

/// 不写乙的条目在段里记成这个，排在段尾。
const ANY: u32 = u32::MAX;

/// 段长不超过“那一边的乙的个数 × 这个数”时逐条看，否则二分。
const SHORT: usize = 4;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairTable {
    /// 甲 = k 的段是 `[start[k], start[k + 1])`。
    start: Vec<u32>,
    /// 每条的乙（不写的是 `ANY`），按段排好。
    b: Vec<u32>,
    /// 每条的编号，和 `b` 同序。
    id: Vec<u32>,
}

impl PairTable {
    /// `keys` 种甲（甲在 `0..keys` 里），条目按下标编号。
    pub fn new(keys: u32, items: &[(u32, Option<u32>)]) -> PairTable {
        let mut order: Vec<(u32, u32, u32)> = items
            .iter()
            .enumerate()
            .map(|(i, &(a, b))| {
                assert!(a < keys, "key {a} is not below {keys}");
                assert!(b != Some(ANY), "key {ANY} is reserved");
                (a, b.unwrap_or(ANY), i as u32)
            })
            .collect();
        order.sort_unstable();
        let mut start = vec![0u32; keys as usize + 1];
        for &(a, _, _) in &order {
            start[a as usize + 1] += 1;
        }
        for k in 0..keys as usize {
            start[k + 1] += start[k];
        }
        PairTable {
            start,
            b: order.iter().map(|x| x.1).collect(),
            id: order.iter().map(|x| x.2).collect(),
        }
    }

    /// 甲有几种。
    pub fn keys(&self) -> u32 {
        self.start.len().saturating_sub(1) as u32
    }

    /// 一共几条。
    pub fn len(&self) -> usize {
        self.id.len()
    }

    pub fn is_empty(&self) -> bool {
        self.id.is_empty()
    }

    fn segment(&self, a: u32) -> std::ops::Range<usize> {
        match self.start.get(a as usize..a as usize + 2) {
            Some(s) => s[0] as usize..s[1] as usize,
            None => 0..0,
        }
    }

    /// 甲是 `triggers` 里的某一个、乙在 `partners` 里（或没写乙）的条目编号，从小到大、不重复，
    /// 写进 `out`（先清空）。`triggers`、`partners` 都要从小到大排好；表外的甲没有条目。
    pub fn find(&self, triggers: &[u32], partners: &[u32], out: &mut Vec<u32>) {
        debug_assert!(triggers.is_sorted() && partners.is_sorted());
        out.clear();
        for &a in triggers {
            let seg = self.segment(a);
            // 段尾不写乙的那几条总是算。
            let named = seg.start + self.b[seg.clone()].partition_point(|&b| b != ANY);
            out.extend_from_slice(&self.id[named..seg.end]);
            let bs = &self.b[seg.start..named];
            if bs.len() <= partners.len() * SHORT {
                for (j, b) in bs.iter().enumerate() {
                    if partners.binary_search(b).is_ok() {
                        out.push(self.id[seg.start + j]);
                    }
                }
            } else {
                for p in partners {
                    let lo = bs.partition_point(|b| b < p);
                    let hi = lo + bs[lo..].partition_point(|b| b == p);
                    out.extend_from_slice(&self.id[seg.start + lo..seg.start + hi]);
                }
            }
        }
        out.sort_unstable();
        out.dedup();
    }

    /// 甲是 `triggers` 里的某一个的全部条目编号（不看乙），从小到大、不重复。
    pub fn find_any(&self, triggers: &[u32], out: &mut Vec<u32>) {
        out.clear();
        for &a in triggers {
            out.extend_from_slice(&self.id[self.segment(a)]);
        }
        out.sort_unstable();
        out.dedup();
    }

    /// 编号为 `id` 的条目是哪一对（逐段找，只给检查和报告用）。
    pub fn pair(&self, id: u32) -> Option<(u32, Option<u32>)> {
        let j = self.id.iter().position(|&x| x == id)?;
        let a = self.start.partition_point(|&s| s as usize <= j) - 1;
        let b = self.b[j];
        Some((a as u32, (b != ANY).then_some(b)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::rng::Rng;

    /// 笨办法：逐条看。
    fn scan(items: &[(u32, Option<u32>)], tr: &[u32], pa: &[u32]) -> Vec<u32> {
        (0..items.len() as u32)
            .filter(|&i| {
                let (a, b) = items[i as usize];
                tr.contains(&a) && b.is_none_or(|b| pa.contains(&b))
            })
            .collect()
    }

    fn sorted_set(rng: &mut Rng, keys: u32, n: usize) -> Vec<u32> {
        let mut v: Vec<u32> = (0..n).map(|_| rng.below(keys + 2)).collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    #[test]
    fn finds_what_a_scan_finds_in_the_same_order() {
        let mut rng = Rng::new(7);
        for round in 0..300 {
            let keys = 1 + rng.below(if round % 3 == 0 { 4 } else { 200 });
            // 偏向少数几个甲，让有的段很长、走二分。
            let n = rng.below(400) as usize;
            let items: Vec<(u32, Option<u32>)> = (0..n)
                .map(|_| {
                    let a = if rng.below(2) == 0 {
                        rng.below(keys.min(3))
                    } else {
                        rng.below(keys)
                    };
                    let b = (rng.below(5) != 0).then(|| rng.below(keys));
                    (a, b)
                })
                .collect();
            let t = PairTable::new(keys, &items);
            assert_eq!(t.len(), n);
            let mut out = Vec::new();
            for _ in 0..20 {
                let k = 1 + rng.below(6) as usize;
                let tr = sorted_set(&mut rng, keys, k);
                let k = rng.below(10) as usize;
                let pa = sorted_set(&mut rng, keys, k);
                t.find(&tr, &pa, &mut out);
                assert_eq!(out, scan(&items, &tr, &pa));
                t.find_any(&tr, &mut out);
                let all: Vec<u32> = (0..n as u32)
                    .filter(|&i| tr.contains(&items[i as usize].0))
                    .collect();
                assert_eq!(out, all);
            }
            for (i, &it) in items.iter().enumerate() {
                assert_eq!(t.pair(i as u32), Some(it));
            }
        }
    }

    #[test]
    fn an_empty_table_finds_nothing() {
        let t = PairTable::new(0, &[]);
        let mut out = vec![9];
        t.find(&[0, 3], &[1], &mut out);
        assert!(out.is_empty());
        assert_eq!(t.keys(), 0);
    }
}
