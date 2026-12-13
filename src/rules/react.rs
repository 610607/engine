//! 反应表的读法（#207）：一张表、一种读法，不认识任何一个游戏。
//!
//! 反应表的每一行说“在这种场合，这一边和那一边碰上了，就怎样”。场合不同，碰面的办法不同：
//! 有的是一个标签落在一个人身上（事件总线给），有的是同一格、边挨着、在范围里（空间模块给），
//! 或者同在一块区域里。读法只有一种，游戏给一个场合（[`Scene`]）：
//!
//! - [`Scene::rows`]：这个场合的行，按表里的先后（行是游戏的，通常是行号连同它的内容）；
//! - [`Scene::open`]：这一行对这一边开着没有（默认不开的行、后来才打开的、限次用完的）；
//! - [`Scene::others`]：这一边碰面的那一边，按场合定的先后；
//! - [`Scene::meets`]：这一行在这两边之间成不成立，成立的话带出游戏要的东西（碰上的是哪个
//!   标签、条件里读到的数）。
//!
//! [`read`] 按行的先后逐行看：[`Count::First`] 一行只取第一个成立的那一边（同一种联动在同一个
//! 东西上不叠加），[`Count::Every`] 每个成立的那一边各算一次（给的每一份各算一份）。结果按行、
//! 再按那一边的先后，同一个场合永远给出同一个答案。
//!
//! 限次（同一个出手的人每轮几次、对同一个目标每局几次）记在 [`Uses`] 里：读法不改它，游戏
//! 在行真的发生时记一笔，在 [`Scene::open`] 里问它，在轮、局、重算的边界上清掉。
//!
//! 结果是什么（产出的修正、一句要执行的句式）由游戏执行，这里不管。

/// 一行算几次。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Count {
    /// 一行只取第一个成立的那一边。
    First,
    /// 每个成立的那一边各算一次。
    Every,
}

/// 一个场合：这一边是谁、和谁碰面、哪几行、成不成立，都由游戏说。
pub trait Scene {
    /// 碰面的两边（单位、格子、建筑的编号……）。
    type Who: Copy + Eq;
    /// 游戏的一行（通常是行号连同它的内容的引用）。
    type Row: Copy;
    /// 成立时带出的东西。
    type With;

    /// 这个场合的行，按表里的先后。
    fn rows(&self) -> impl Iterator<Item = Self::Row>;
    /// 这一行对 `holder` 开着没有。
    fn open(&self, r: Self::Row, holder: Self::Who) -> bool;
    /// `holder` 碰面的那一边，按先后。
    fn others(&self, holder: Self::Who) -> impl Iterator<Item = Self::Who>;
    /// 这一行在 `holder` 和 `other` 之间成不成立。
    fn meets(&self, r: Self::Row, holder: Self::Who, other: Self::Who) -> Option<Self::With>;
}

/// 成立的一行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit<R, W, X> {
    pub row: R,
    pub other: W,
    pub with: X,
}

/// `holder` 在这个场合里成立的行，按行的先后、再按那一边的先后。
pub fn read<'s, S: Scene>(
    s: &'s S,
    holder: S::Who,
    count: Count,
) -> impl Iterator<Item = Hit<S::Row, S::Who, S::With>> + 's {
    let take = match count {
        Count::First => 1,
        Count::Every => usize::MAX,
    };
    s.rows()
        .filter(move |&r| s.open(r, holder))
        .flat_map(move |row| {
            s.others(holder)
                .filter_map(move |other| {
                    s.meets(row, holder, other)
                        .map(|with| Hit { row, other, with })
                })
                .take(take)
        })
}

/// 用四个函数拼一个场合（游戏里一次性的场合不必另写结构体）：行、开没开、碰面的那一边、
/// 成不成立，意思同 [`Scene`] 的四个方法。
pub fn scene<W, R, X, IR, IN>(
    rows: impl Fn() -> IR,
    open: impl Fn(R, W) -> bool,
    others: impl Fn(W) -> IN,
    meets: impl Fn(R, W, W) -> Option<X>,
) -> impl Scene<Who = W, Row = R, With = X>
where
    W: Copy + Eq,
    R: Copy,
    IR: Iterator<Item = R>,
    IN: Iterator<Item = W>,
{
    By {
        rows,
        open,
        others,
        meets,
        _p: std::marker::PhantomData,
    }
}

struct By<FR, FO, FN, FM, W, R, X> {
    rows: FR,
    open: FO,
    others: FN,
    meets: FM,
    _p: std::marker::PhantomData<fn(W, R) -> X>,
}

impl<FR, FO, FN, FM, W, R, X, IR, IN> Scene for By<FR, FO, FN, FM, W, R, X>
where
    W: Copy + Eq,
    R: Copy,
    FR: Fn() -> IR,
    FO: Fn(R, W) -> bool,
    FN: Fn(W) -> IN,
    FM: Fn(R, W, W) -> Option<X>,
    IR: Iterator<Item = R>,
    IN: Iterator<Item = W>,
{
    type Who = W;
    type Row = R;
    type With = X;
    fn rows(&self) -> impl Iterator<Item = R> {
        (self.rows)()
    }
    fn open(&self, r: R, holder: W) -> bool {
        (self.open)(r, holder)
    }
    fn others(&self, holder: W) -> impl Iterator<Item = W> {
        (self.others)(holder)
    }
    fn meets(&self, r: R, holder: W, other: W) -> Option<X> {
        (self.meets)(r, holder, other)
    }
}

/// 限次的账：谁、哪一行、记在哪一本上（游戏的：每回合的、每场的……）。存档里就是一列
/// （谁、哪一行、哪一本）。
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct Uses<W, R, B> {
    marks: Vec<(W, R, B)>,
}

impl<W, R, B> Default for Uses<W, R, B> {
    fn default() -> Self {
        Uses { marks: Vec::new() }
    }
}

impl<W: Copy + Eq, R: Copy + Eq, B: Copy + Eq> Uses<W, R, B> {
    /// 记一笔。
    pub fn note(&mut self, who: W, row: R, book: B) {
        self.marks.push((who, row, book));
    }

    /// `who` 在 `book` 上用过这一行几次。
    pub fn count(&self, who: W, row: R, book: B) -> usize {
        self.marks
            .iter()
            .filter(|x| **x == (who, row, book))
            .count()
    }

    /// 还没到 `cap` 次（没有上限的总是没到）。
    pub fn under(&self, cap: Option<u32>, who: W, row: R, book: B) -> bool {
        cap.is_none_or(|n| self.count(who, row, book) < n as usize)
    }

    /// 只留下 `keep` 说留的几本。
    pub fn retain(&mut self, keep: impl Fn(B) -> bool) {
        self.marks.retain(|x| keep(x.2));
    }

    /// 全清。
    pub fn clear(&mut self) {
        self.marks.clear();
    }
}

impl<W, R, B> Uses<W, R, B> {
    /// 一笔都没记。
    pub fn is_empty(&self) -> bool {
        self.marks.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 一排格子，每格一个字母；行是“我是甲、旁边有乙”。
    struct Row {
        mine: char,
        theirs: char,
        asleep: bool,
    }

    struct Strip {
        cells: Vec<char>,
        rows: &'static [Row],
    }

    impl Scene for Strip {
        type Who = usize;
        type Row = (u32, &'static Row);
        type With = char;
        fn rows(&self) -> impl Iterator<Item = (u32, &'static Row)> {
            self.rows.iter().enumerate().map(|(i, r)| (i as u32, r))
        }
        fn open(&self, (_, r): (u32, &Row), _: usize) -> bool {
            !r.asleep
        }
        fn others(&self, at: usize) -> impl Iterator<Item = usize> {
            [at.wrapping_sub(1), at + 1]
                .into_iter()
                .filter(|&i| i < self.cells.len())
        }
        fn meets(&self, (_, r): (u32, &Row), me: usize, other: usize) -> Option<char> {
            (self.cells[me] == r.mine && self.cells[other] == r.theirs).then_some(r.theirs)
        }
    }

    #[test]
    fn a_row_counts_once_or_for_every_neighbour() {
        let row = |mine, theirs, asleep| Row {
            mine,
            theirs,
            asleep,
        };
        let s = Strip {
            cells: vec!['b', 'a', 'b'],
            rows: Vec::leak(vec![
                row('a', 'b', false),
                row('a', 'a', false),
                row('a', 'b', true),
            ]),
        };
        let first: Vec<_> = read(&s, 1, Count::First)
            .map(|h| (h.row.0, h.other, h.with))
            .collect();
        assert_eq!(first, vec![(0, 0, 'b')]);
        let every: Vec<_> = read(&s, 1, Count::Every)
            .map(|h| (h.row.0, h.other))
            .collect();
        assert_eq!(every, vec![(0, 0), (0, 2)]);
        assert_eq!(read(&s, 0, Count::Every).count(), 0);
    }

    #[test]
    fn uses_are_kept_per_book() {
        let mut u: Uses<usize, u32, bool> = Uses::default();
        u.note(1, 7, false);
        u.note(2, 7, true);
        assert!(!u.under(Some(1), 1, 7, false));
        assert!(u.under(Some(1), 1, 7, true));
        assert!(u.under(None, 1, 7, false));
        u.retain(|per_target| per_target);
        assert!(u.under(Some(1), 1, 7, false));
        assert_eq!(u.count(2, 7, true), 1);
    }
}
