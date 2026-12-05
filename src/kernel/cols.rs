//! 列式存放（#213）：同一种量排成一列，实体的行号就是下标。
//!
//! 不是每个实体一个结构体、里面放它的所有量，而是每种量一列：所有人的饥饿一列、所有人的恐惧
//! 一列、所有人的位置一列。齐步的大批更新（每晚恐惧减半、整点人人变饿）就是对一整列套同一个
//! 算子（[`Col::map`]、[`Col::map_with`]），写的列不重叠的两组更新可以并行，离线补算也是对整列套
//! 公式。
//!
//! 什么进列：数值、标记、位置、编号这类定长、可复制的量（`T: Copy`）。什么不进列：变长的东西
//! （见闻、容器里的东西）放旁表 [`Side`]，同样按行号排。
//!
//! 游戏自己写一个结构体，每个字段一列（或一张旁表），加一行就给每一列各加一格（[`Col::push`]、
//! [`Side::push`]）。行号只增不减：不再用的行由游戏另记一列标记，不挪位，所以行号一直有效。
//!
//! 确定性：遍历一律按行号升序；存档时结构体的字段顺序就是列序，每列按行号顺序写（`serde` 的
//! `Vec`），同一个局面永远写出同样的字节。

use serde::{Deserialize, Serialize};

/// 一行（一个实体）的行号：从 0 起，紧凑。
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Row(pub u32);

impl Row {
    pub fn idx(self) -> usize {
        self.0 as usize
    }
}

/// 一列：第 `i` 格是行 `i` 的值。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Col<T>(Vec<T>);

impl<T> Default for Col<T> {
    fn default() -> Self {
        Col(Vec::new())
    }
}

impl<T: Copy> Col<T> {
    /// `n` 行，都是 `v`。
    pub fn filled(n: usize, v: T) -> Col<T> {
        Col(vec![v; n])
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// 加一行，返回它的行号。
    pub fn push(&mut self, v: T) -> Row {
        self.0.push(v);
        Row(self.0.len() as u32 - 1)
    }

    pub fn get(&self, r: Row) -> T {
        self.0[r.idx()]
    }

    pub fn set(&mut self, r: Row, v: T) {
        self.0[r.idx()] = v;
    }

    pub fn get_mut(&mut self, r: Row) -> &mut T {
        &mut self.0[r.idx()]
    }

    /// 按行号升序。
    pub fn iter(&self) -> impl Iterator<Item = (Row, T)> + '_ {
        self.0.iter().enumerate().map(|(i, &v)| (Row(i as u32), v))
    }

    pub fn as_slice(&self) -> &[T] {
        &self.0
    }

    /// 整列套一个算子。
    pub fn map(&mut self, f: impl Fn(T) -> T) {
        for v in &mut self.0 {
            *v = f(*v);
        }
    }

    /// 整列套一个还读另一列的算子（同一行对同一行）。两列一样长。
    pub fn map_with<U: Copy>(&mut self, other: &Col<U>, f: impl Fn(T, U) -> T) {
        assert_eq!(self.0.len(), other.0.len(), "columns of different length");
        for (v, &u) in self.0.iter_mut().zip(&other.0) {
            *v = f(*v, u);
        }
    }

    /// 满足条件的行，按行号升序。
    pub fn rows_where<'a>(
        &'a self,
        keep: impl Fn(T) -> bool + 'a,
    ) -> impl Iterator<Item = Row> + 'a {
        self.iter().filter(move |&(_, v)| keep(v)).map(|(r, _)| r)
    }
}

/// 旁表：每行一串变长的东西，按行号排。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Side<T>(Vec<Vec<T>>);

impl<T> Default for Side<T> {
    fn default() -> Self {
        Side(Vec::new())
    }
}

impl<T> Side<T> {
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// 加一行（空的），返回它的行号。
    pub fn push(&mut self) -> Row {
        self.0.push(Vec::new());
        Row(self.0.len() as u32 - 1)
    }

    pub fn get(&self, r: Row) -> &[T] {
        &self.0[r.idx()]
    }

    pub fn get_mut(&mut self, r: Row) -> &mut Vec<T> {
        &mut self.0[r.idx()]
    }

    /// 按行号升序。
    pub fn iter(&self) -> impl Iterator<Item = (Row, &[T])> + '_ {
        self.0
            .iter()
            .enumerate()
            .map(|(i, v)| (Row(i as u32), v.as_slice()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 一个小镇的三列：恐惧、上次吃饭的时刻、在哪一格；一张旁表：见闻。
    #[derive(Default, Serialize, Deserialize, PartialEq, Debug)]
    struct Town {
        fear: Col<u8>,
        ate_at: Col<i64>,
        at: Col<u16>,
        heard: Side<u32>,
    }

    impl Town {
        fn add(&mut self, fear: u8, ate_at: i64, at: u16) -> Row {
            let r = self.fear.push(fear);
            self.ate_at.push(ate_at);
            self.at.push(at);
            self.heard.push();
            r
        }
    }

    fn town() -> Town {
        let mut t = Town::default();
        for i in 0..50u32 {
            let r = t.add((i * 7 % 9) as u8, i as i64 * 600, (i * 13 % 25) as u16);
            for k in 0..i % 3 {
                t.heard.get_mut(r).push(i * 10 + k);
            }
        }
        t
    }

    #[test]
    fn a_whole_column_operator_matches_one_row_at_a_time() {
        let mut a = town();
        let mut b = town();
        // 每晚恐惧减半；上次吃饭早于 6 点钟的，恐惧再加一层。
        a.fear.map(|f| f / 2);
        a.fear
            .map_with(&a.ate_at.clone(), |f, t| f + (t < 6 * 3600) as u8);
        for i in 0..b.fear.len() {
            let r = Row(i as u32);
            let f = b.fear.get(r) / 2;
            b.fear.set(r, f + (b.ate_at.get(r) < 6 * 3600) as u8);
        }
        assert_eq!(a, b);
        assert_eq!(
            a.fear.rows_where(|f| f >= 4).collect::<Vec<_>>(),
            b.fear
                .iter()
                .filter(|&(_, f)| f >= 4)
                .map(|(r, _)| r)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_save_writes_columns_in_order_and_reads_back_the_same() {
        let t = town();
        let s = serde_json::to_string(&t).unwrap();
        // 列序就是字段序，每列按行号写。
        assert!(s.starts_with("{\"fear\":[0,7,5,3,"), "{}", &s[..40]);
        let back: Town = serde_json::from_str(&s).unwrap();
        assert_eq!(back, t);
        assert_eq!(serde_json::to_string(&back).unwrap(), s);
    }
}
