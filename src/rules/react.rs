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
//!
//! 行多了以后按键查（[`Table`]、[`read_keyed`]，#404）：每行声明在哪一对键上碰面，查的时候
//! 只看对得上的几行；写在族上的行建表时展开，同一对上具体的盖过族的。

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

// ---- 按键查表（#404） ----
//
// 行多了以后不再逐行看：每行声明它在哪一对键上碰面（“这一边有甲、那一边有乙”，乙可以不写），
// 建表时交给引擎层的成对索引（`kernel::pairs`），读的时候只看对得上的那几行。键是整数，键的
// 上下级（族）由游戏给（[`Tree`]）：写在族上的行，建表时展开到族里的每一个键。
//
// 同一对键上，族的行和具体的行都成立时，只算最具体的（设计者 2026-12-07）。“最具体”只在条件
// 真成立的行里比：具体的行条件不成立，族的行照样算。具体程度 = 写的键在上下级里的深度（自己算
// 一层，每有一个上级加一层），甲乙相加；没写乙的不加。没写乙的行和写了乙的行不在同一对上，
// 互不盖过。上下级都平的时候没有谁盖过谁，[`read_keyed`] 的结果和 [`read`] 一样。

use crate::kernel::pairs::PairTable;

/// 键的上下级：游戏给。键在 `0..keys()` 里。
pub trait Tree {
    fn keys(&self) -> u32;
    /// `k` 的上级（没有是 `None`）。
    fn parent(&self, k: u32) -> Option<u32>;
}

/// 没有上下级：`n` 种键各管各的。
#[derive(Clone, Copy, Debug)]
pub struct Flat(pub u32);

impl Tree for Flat {
    fn keys(&self) -> u32 {
        self.0
    }
    fn parent(&self, _: u32) -> Option<u32> {
        None
    }
}

/// 一行在哪一对键上碰面：这一边的键（触发）、那一边的键（不写是谁都行）。
pub type Pair = (u32, Option<u32>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Ent {
    row: u32,
    a: u32,
    b: Option<u32>,
    rank: u16,
}

/// 按键建好的表。行号就是建表时给的先后。
#[derive(Clone, Debug)]
pub struct Table {
    pairs: PairTable,
    /// 条目编号 → 哪一行、展开后的哪一对、多具体；按行号排。
    ents: Vec<Ent>,
    /// 没声明键的行：每次都要看。
    always: Vec<u32>,
    rows: u32,
    /// 有没有上下级（没有的话不用比谁更具体）。
    ranked: bool,
}

impl Table {
    /// `rows[i]` 是第 `i` 行声明的几对（空的是“每次都要看”）。
    pub fn new(tree: &impl Tree, rows: &[Vec<Pair>]) -> Table {
        let n = tree.keys();
        // 每个键的深度，和“自己连同下面所有的键”。
        let mut depth = vec![0u16; n as usize];
        let mut below: Vec<Vec<u32>> = vec![Vec::new(); n as usize];
        for k in 0..n {
            let mut at = Some(k);
            let mut steps = 0;
            while let Some(x) = at {
                assert!(x < n, "parent {x} is not a key");
                assert!(steps < n, "keys {k} has a loop in its parents");
                below[x as usize].push(k);
                at = tree.parent(x);
                steps += 1;
            }
            depth[k as usize] = steps as u16;
        }
        let mut ents = Vec::new();
        let mut always = Vec::new();
        for (r, pairs) in rows.iter().enumerate() {
            let r = r as u32;
            if pairs.is_empty() {
                always.push(r);
                continue;
            }
            let mut own: Vec<Ent> = Vec::new();
            for &(a, b) in pairs {
                let rank = depth[a as usize] + b.map_or(0, |b| depth[b as usize]);
                let bs: Vec<Option<u32>> = match b {
                    Some(b) => below[b as usize].iter().map(|&x| Some(x)).collect(),
                    None => vec![None],
                };
                for &x in &below[a as usize] {
                    for &y in &bs {
                        own.push(Ent {
                            row: r,
                            a: x,
                            b: y,
                            rank,
                        });
                    }
                }
            }
            // 同一行展开出同一对的，留最具体的那一条。
            own.sort_by(|p, q| (p.a, p.b, q.rank).cmp(&(q.a, q.b, p.rank)));
            own.dedup_by(|p, q| (p.a, p.b) == (q.a, q.b));
            ents.extend(own);
        }
        let items: Vec<(u32, Option<u32>)> = ents.iter().map(|e| (e.a, e.b)).collect();
        Table {
            pairs: PairTable::new(n, &items),
            ranked: depth.iter().any(|&d| d > 1),
            ents,
            always,
            rows: rows.len() as u32,
        }
    }

    /// 几行。
    pub fn rows(&self) -> u32 {
        self.rows
    }

    /// 展开后一共几对（给报告用）。
    pub fn entries(&self) -> usize {
        self.ents.len()
    }

    /// 第 `row` 行展开后在哪几对上（给报告用），按对的先后。
    pub fn pairs_of(&self, row: u32) -> impl Iterator<Item = Pair> + '_ {
        let lo = self.ents.partition_point(|e| e.row < row);
        self.ents[lo..]
            .iter()
            .take_while(move |e| e.row == row)
            .map(|e| (e.a, e.b))
    }
}

/// 能按键查的场合：在 [`Scene`] 之外，游戏再说这一边拿哪几个键去碰、那一边有哪几个键，以及
/// 行号对应哪一行。
pub trait Keyed: Scene {
    /// 第 `n` 行（建表时的先后）。
    fn row(&self, n: u32) -> Self::Row;
    /// 这一边拿去碰的键（例：刚落下的标签、身上的标签），写进 `out`，从小到大、不重复。
    fn triggers(&self, holder: Self::Who, out: &mut Vec<u32>);
    /// 那一边有的键，写进 `out`，从小到大、不重复。
    fn partners(&self, holder: Self::Who, other: Self::Who, out: &mut Vec<u32>);
}

/// 按键查的 [`read`]：只看对得上的行，同一对上只留最具体的；结果按行、再按那一边的先后。
/// 每行声明的键要盖得住它的条件（条件成立时总有一对对得上），这时没有上下级的表和 [`read`]
/// 给出同样的结果。
pub fn read_keyed<S: Keyed>(
    s: &S,
    t: &Table,
    holder: S::Who,
    count: Count,
) -> Vec<Hit<S::Row, S::Who, S::With>> {
    let mut trig = Vec::new();
    s.triggers(holder, &mut trig);
    let mut part = Vec::new();
    let mut ids = Vec::new();
    let mut rows: Vec<u32> = Vec::new();
    let mut held: Vec<(u32, S::With)> = Vec::new();
    let mut found: Vec<(u32, usize, S::Who, S::With)> = Vec::new();
    let mut groups: Vec<Ent> = Vec::new();
    let mut keep: Vec<u32> = Vec::new();
    for (oi, other) in s.others(holder).enumerate() {
        s.partners(holder, other, &mut part);
        t.pairs.find(&trig, &part, &mut ids);
        // 对得上的行，加上每次都要看的，从小到大。
        rows.clear();
        rows.extend(ids.iter().map(|&i| t.ents[i as usize].row));
        rows.extend_from_slice(&t.always);
        rows.sort_unstable();
        rows.dedup();
        held.clear();
        for &n in &rows {
            let row = s.row(n);
            if s.open(row, holder) {
                if let Some(w) = s.meets(row, holder, other) {
                    held.push((n, w));
                }
            }
        }
        if t.ranked && !held.is_empty() {
            // 成立的行展开出的每一对上，只有最具体的留下。
            groups.clear();
            groups.extend(
                ids.iter()
                    .map(|&i| t.ents[i as usize])
                    .filter(|e| held.binary_search_by_key(&e.row, |h| h.0).is_ok()),
            );
            groups.sort_by(|p, q| (p.a, p.b, q.rank).cmp(&(q.a, q.b, p.rank)));
            keep.clear();
            let mut i = 0;
            while i < groups.len() {
                let (a, b, top) = (groups[i].a, groups[i].b, groups[i].rank);
                while i < groups.len() && (groups[i].a, groups[i].b) == (a, b) {
                    if groups[i].rank == top {
                        keep.push(groups[i].row);
                    }
                    i += 1;
                }
            }
            keep.sort_unstable();
            keep.dedup();
            held.retain(|(n, _)| {
                t.always.binary_search(n).is_ok() || keep.binary_search(n).is_ok()
            });
        }
        found.extend(held.drain(..).map(|(n, w)| (n, oi, other, w)));
    }
    found.sort_by_key(|f| (f.0, f.1));
    if count == Count::First {
        found.dedup_by_key(|f| f.0);
    }
    found
        .into_iter()
        .map(|(n, _, other, with)| Hit {
            row: s.row(n),
            other,
            with,
        })
        .collect()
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

    // ---- 按键查表 ----

    use crate::kernel::rng::Rng;

    /// 一张随机的场合：每人身上一组键；行在声明的几对上碰面，另加一条和键无关的条件。
    struct Town {
        tags: Vec<Vec<u32>>,
        near: Vec<Vec<usize>>,
        rows: Vec<Vec<Pair>>,
        /// 行的另一条条件：这一边的编号除以它余几。
        extra: Vec<u32>,
        asleep: Vec<bool>,
        parent: Vec<Option<u32>>,
    }

    impl Tree for Town {
        fn keys(&self) -> u32 {
            self.parent.len() as u32
        }
        fn parent(&self, k: u32) -> Option<u32> {
            self.parent[k as usize]
        }
    }

    impl Town {
        /// `k` 是不是 `fam` 自己或它下面的。
        fn under(&self, mut k: u32, fam: u32) -> bool {
            loop {
                if k == fam {
                    return true;
                }
                match self.parent[k as usize] {
                    Some(p) => k = p,
                    None => return false,
                }
            }
        }
        fn depth(&self, k: u32) -> u16 {
            let mut d = 1;
            let mut at = k;
            while let Some(p) = self.parent[at as usize] {
                d += 1;
                at = p;
            }
            d
        }
        fn extra_holds(&self, r: usize, h: usize) -> bool {
            h as u32 % (self.extra[r] + 1) == 0
        }
        /// 第 `r` 行在 `h` 和 `o` 之间碰上的每一对（展开后的）和它多具体。
        fn met(&self, r: usize, h: usize, o: usize) -> Vec<(u32, Option<u32>, u16)> {
            let mut v = Vec::new();
            for &(a, b) in &self.rows[r] {
                for &x in &self.tags[h] {
                    if !self.under(x, a) {
                        continue;
                    }
                    match b {
                        None => v.push((x, None, self.depth(a))),
                        Some(b) => {
                            for &y in &self.tags[o] {
                                if self.under(y, b) {
                                    v.push((x, Some(y), self.depth(a) + self.depth(b)));
                                }
                            }
                        }
                    }
                }
            }
            v
        }
    }

    impl Scene for Town {
        type Who = usize;
        type Row = u32;
        type With = usize;
        fn rows(&self) -> impl Iterator<Item = u32> {
            0..self.rows.len() as u32
        }
        fn open(&self, r: u32, _: usize) -> bool {
            !self.asleep[r as usize]
        }
        fn others(&self, h: usize) -> impl Iterator<Item = usize> {
            self.near[h].iter().copied()
        }
        fn meets(&self, r: u32, h: usize, o: usize) -> Option<usize> {
            let r = r as usize;
            let keyed = self.rows[r].is_empty() || !self.met(r, h, o).is_empty();
            (keyed && self.extra_holds(r, h)).then_some(o * 100 + r)
        }
    }

    impl Keyed for Town {
        fn row(&self, n: u32) -> u32 {
            n
        }
        fn triggers(&self, h: usize, out: &mut Vec<u32>) {
            out.clone_from(&self.tags[h]);
        }
        fn partners(&self, _: usize, o: usize, out: &mut Vec<u32>) {
            out.clone_from(&self.tags[o]);
        }
    }

    fn town(rng: &mut Rng, families: bool) -> Town {
        let keys = 2 + rng.below(30);
        let parent: Vec<Option<u32>> = (0..keys)
            .map(|k| (families && k > 0 && rng.below(2) == 0).then(|| rng.below(k)))
            .collect();
        let people = 1 + rng.below(12) as usize;
        let tags = (0..people)
            .map(|_| {
                let mut v: Vec<u32> = (0..rng.below(5)).map(|_| rng.below(keys)).collect();
                v.sort_unstable();
                v.dedup();
                v
            })
            .collect();
        let near = (0..people)
            .map(|_| {
                (0..rng.below(5))
                    .map(|_| rng.below(people as u32) as usize)
                    .collect()
            })
            .collect();
        let n = rng.below(40) as usize;
        let rows = (0..n)
            .map(|_| {
                (0..rng.below(3))
                    .map(|_| {
                        (
                            rng.below(keys),
                            (rng.below(4) != 0).then(|| rng.below(keys)),
                        )
                    })
                    .collect()
            })
            .collect();
        Town {
            tags,
            near,
            rows,
            extra: (0..n).map(|_| rng.below(3)).collect(),
            asleep: (0..n).map(|_| rng.below(6) == 0).collect(),
            parent,
        }
    }

    fn hits(v: impl IntoIterator<Item = Hit<u32, usize, usize>>) -> Vec<(u32, usize, usize)> {
        v.into_iter().map(|h| (h.row, h.other, h.with)).collect()
    }

    #[test]
    fn a_flat_table_reads_like_the_scan() {
        let mut rng = Rng::new(404);
        for _ in 0..500 {
            let s = town(&mut rng, false);
            let t = Table::new(&s, &s.rows);
            for h in 0..s.tags.len() {
                for c in [Count::First, Count::Every] {
                    assert_eq!(hits(read_keyed(&s, &t, h, c)), hits(read(&s, h, c)));
                }
            }
        }
    }

    /// 笨办法：逐行、逐个那一边看，同一对上只留成立的行里最具体的。
    fn by_hand(s: &Town, h: usize, c: Count) -> Vec<(u32, usize, usize)> {
        let mut out = Vec::new();
        for (oi, o) in s.others(h).enumerate() {
            let held: Vec<usize> = (0..s.rows.len())
                .filter(|&r| s.open(r as u32, h) && s.meets(r as u32, h, o).is_some())
                .collect();
            let all: Vec<(usize, (u32, Option<u32>, u16))> = held
                .iter()
                .flat_map(|&r| s.met(r, h, o).into_iter().map(move |m| (r, m)))
                .collect();
            for &r in &held {
                let kept = s.rows[r].is_empty()
                    || s.met(r, h, o).iter().any(|&(a, b, rank)| {
                        all.iter()
                            .filter(|(_, m)| (m.0, m.1) == (a, b))
                            .all(|(_, m)| m.2 <= rank)
                    });
                if kept {
                    out.push((r as u32, oi, o, o * 100 + r));
                }
            }
        }
        out.sort_by_key(|x| (x.0, x.1));
        if c == Count::First {
            out.dedup_by_key(|x| x.0);
        }
        out.into_iter().map(|(r, _, o, w)| (r, o, w)).collect()
    }

    #[test]
    fn family_rows_give_way_to_specific_ones_that_hold() {
        let mut rng = Rng::new(7);
        for _ in 0..500 {
            let s = town(&mut rng, true);
            let t = Table::new(&s, &s.rows);
            for h in 0..s.tags.len() {
                for c in [Count::First, Count::Every] {
                    assert_eq!(hits(read_keyed(&s, &t, h, c)), by_hand(&s, h, c));
                }
            }
        }
    }

    #[test]
    fn the_most_specific_row_that_holds_wins() {
        // 键：0 元素，1 火（元素下），2 电（元素下），3 易燃。
        let mut s = Town {
            tags: vec![vec![1], vec![3], vec![2]],
            near: vec![vec![1], vec![], vec![1]],
            rows: vec![
                vec![(0, Some(3))], // 元素碰易燃
                vec![(1, Some(3))], // 火碰易燃
                vec![(0, None)],    // 身上有元素
                vec![(1, None)],    // 身上有火
            ],
            extra: vec![0; 4],
            asleep: vec![false; 4],
            parent: vec![None, Some(0), Some(0), None],
        };
        let t = Table::new(&s, &s.rows);
        assert_eq!(
            t.pairs_of(0).collect::<Vec<_>>(),
            vec![(0, Some(3)), (1, Some(3)), (2, Some(3))]
        );
        let rows = |s: &Town, h| {
            hits(read_keyed(s, &t, h, Count::Every))
                .iter()
                .map(|x| x.0)
                .collect::<Vec<_>>()
        };
        // 火：具体的两行盖过族的两行。
        assert_eq!(rows(&s, 0), vec![1, 3]);
        // 电：只有族的行。
        assert_eq!(rows(&s, 2), vec![0, 2]);
        // 具体的行条件不成立（第 1 行要这一边的编号是偶数以外……这里让它睡着），族的行照样算。
        s.asleep[1] = true;
        assert_eq!(rows(&s, 0), vec![0, 3]);
    }
}
