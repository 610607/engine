//! 标签池的反应结算（#16）：两个标签在同一个载体上相遇就发生。不认识任何一个游戏。
//!
//! [`react`](super::react) 管“这个场合哪几行成立”，结果由游戏执行。标签池这种场合再往下走一步：
//! 一行除了成立条件，还写着层数怎么变（消耗、保底、减、乘、加），加出来的层数又可能引出别的行。
//! 这一步的先后、连锁、免耗在各个游戏里是同一套，放在这里；伤害、眩晕、掉落这些只有游戏懂的
//! 效果仍由游戏办（[`Host::before`]、[`Host::after`]）。
//!
//! 一张表（[`Table`]）是按先后排的行（[`Row`]）：
//!
//! - 条件：两个标签各到几层；
//! - [`When::Gain`]：碰到时立刻发生一次；[`When::While`]：两个都在期间有效，这里只在从不成立到
//!   成立的那一下报一次（期间的效果由游戏按 [`Row::met`] 每拍自己读；断了再成立会再报）；
//! - 层数变化，固定按这个先后办：消耗全部（`eat`）→ 保底（`floor`）→ 减（`sub`）→ 乘（`mul`）→
//!   加（`add`）。
//!
//! [`gain`] 是唯一的入口（“实际增加”）：加层数压到上限，真的多了才往下走——告诉游戏
//! （[`Host::grew`]），按表的先后查提到这个标签的行，成立的逐行办（[`Host::before`] → 层数变化 →
//! [`Host::after`] → 加层 → [`Host::fired`]），办完载体还在场再报一次（[`Host::applied`]）。
//! 一行里加的层数走同一个入口，所以引出的反应紧跟着办完（深度优先），再接着看下一行；每一行办之前
//! 重新看载体在不在、条件还成不成立。
//!
//! 游戏还答三件事：
//!
//! - 免耗（[`Host::free`]）：这一次不消耗（“每种反应第一次不消耗”这类次数记在
//!   [`uses`](super::uses) 里）。免掉的是 `eat`，别的变化照办。
//! - 挡消耗（[`Host::spare`]）：载体身上有东西替这一次消耗挡掉（一次性的护符）。
//! - 连锁上限（[`Host::nest`]）：查表嵌套到第几层为止，超过的不查，记一笔截断（[`Host::cut`]）。
//!
//! 保底和乘直接改层数。它们加出来的层数查不查表由表说（[`Table::recheck`]）：不查时只有 [`gain`]
//! 和行里的 `add` 引出反应；查时所有实际增加都走同一条路。
//!
//! 一行办到一半时，它自己加出来的层数还会不会在同一个载体上再引出这一行，也由表说
//! （[`Table::no_repeat`]）：不许时，免耗留下的材料不会被同一行紧跟着再用一次，留给后面的行。
//! 只拦这一行自己的层数变化一路引出来的；游戏在效果里另外叫的 [`gain`]（别的东西对这件事的反应）
//! 是新的来源，照常查表。
//!
//! 每一次层数变化都报给游戏（[`Host::moved`]，带着是怎么变的：[`How`]），战报和回放从这里记。
//! 表以外的减少（消退、治好了）走 [`take`]，同样报。
//!
//! 没有随机，只按表的先后和调用的先后：同样的输入永远是同样的结果。

use super::ratio::Ratio;
use super::tags::{Bag, TagRules};

/// 一行什么时候算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    /// 碰到时立刻发生：有一边实际增加、两边都到了门槛。
    Gain,
    /// 两个都在期间有效：这次增加让这一行从不成立变成成立时报一次，不改层数。
    While,
}

/// 表里的一行。标签是游戏的编号（和 [`Bag`] 的是同一套）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// 第一个标签和它要到的层数（至少 1）。
    pub a: (u32, i32),
    /// 第二个标签和它要到的层数。
    pub b: (u32, i32),
    pub when: When,
    /// 消耗哪个标签的全部层数。
    pub eat: Option<u32>,
    /// 保底：不到这么多层的补到这么多。
    pub floor: Vec<(u32, i32)>,
    /// 减几层。
    pub sub: Vec<(u32, i32)>,
    /// 层数乘几（四舍五入，压到上限）。
    pub mul: Vec<(u32, Ratio)>,
    /// 加几层（走 [`gain`]，会引出别的行）。
    pub add: Vec<(u32, i32)>,
}

impl Row {
    /// 只有条件的一行。
    pub fn new(a: (u32, i32), b: (u32, i32), when: When) -> Row {
        Row {
            a,
            b,
            when,
            eat: None,
            floor: Vec::new(),
            sub: Vec::new(),
            mul: Vec::new(),
            add: Vec::new(),
        }
    }

    /// 这个袋子里两个标签都到门槛了。
    pub fn met(&self, bag: &Bag) -> bool {
        bag.n(self.a.0) >= self.a.1.max(1) && bag.n(self.b.0) >= self.b.1.max(1)
    }
}

/// 一张表：行按先后，外加“提到某个标签的是哪几行”的索引。
#[derive(Clone, Debug, Default)]
pub struct Table {
    rows: Vec<Row>,
    by_tag: Vec<(u32, Vec<u32>)>,
    /// 保底和乘加出来的层数也查表（见模块说明）。
    pub recheck: bool,
    /// 一行办到一半时，它的层数变化引出来的增加不在同一个载体上再办这一行。
    pub no_repeat: bool,
}

impl Table {
    pub fn new(rows: Vec<Row>) -> Table {
        let mut by_tag: Vec<(u32, Vec<u32>)> = Vec::new();
        for (i, r) in rows.iter().enumerate() {
            for t in [r.a.0, r.b.0] {
                let at = match by_tag.binary_search_by_key(&t, |x| x.0) {
                    Ok(at) => at,
                    Err(at) => {
                        by_tag.insert(at, (t, Vec::new()));
                        at
                    }
                };
                if by_tag[at].1.last() != Some(&(i as u32)) {
                    by_tag[at].1.push(i as u32);
                }
            }
        }
        Table {
            rows,
            by_tag,
            recheck: false,
            no_repeat: false,
        }
    }

    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    pub fn row(&self, i: u32) -> &Row {
        &self.rows[i as usize]
    }

    /// 提到这个标签的行，按表的先后。
    pub fn about(&self, tag: u32) -> &[u32] {
        self.by_tag
            .binary_search_by_key(&tag, |x| x.0)
            .map_or(&[], |i| &self.by_tag[i].1)
    }

    /// 这个袋子里现在成立的行，按表的先后。
    pub fn met<'a>(&'a self, bag: &'a Bag) -> impl Iterator<Item = u32> + 'a {
        (0..self.rows.len() as u32).filter(move |&i| self.rows[i as usize].met(bag))
    }
}

/// 查表嵌套到第几层了（放在局面里，[`Host::nest`] 交出来）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Nest<W> {
    depth: u32,
    /// 办到一半的（载体、行）。
    busy: Vec<(W, u32)>,
    /// 从外面进来的那次 [`gain`] 之前已经有几行在办：只有这之后的才算“自己引出来的”。
    base: usize,
}

impl<W> Default for Nest<W> {
    fn default() -> Self {
        Nest {
            depth: 0,
            busy: Vec::new(),
            base: 0,
        }
    }
}

impl<W> Nest<W> {
    /// 正在第几层（0：没在查）。
    pub fn depth(&self) -> u32 {
        self.depth
    }
}

/// 一次层数变化是怎么来的。带着的数是表里的行号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// 从外面进来的 [`gain`]。
    Gain,
    /// 从外面进来的 [`take`]。
    Take,
    /// 行里加的。
    Add(u32),
    /// 行消耗的。
    Eat(u32),
    /// 行的保底补的。
    Floor(u32),
    /// 行减的。
    Sub(u32),
    /// 行乘出来的。
    Mul(u32),
}

/// 一行办下来，层数上实际发生了什么。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Done {
    /// 这一次免耗（[`Host::free`] 说的）。
    pub free: bool,
    /// 这一次的消耗被挡掉了（[`Host::spare`] 说的）。
    pub spared: bool,
    /// 实际消耗的（标签、层数）。免耗、被挡、本来就没有时是 None。
    pub eaten: Option<(u32, i32)>,
}

/// 带着标签池的局面：载体在哪、上限多少、效果怎么办，由游戏说。
pub trait Host {
    /// 载体（单位、格子、整层的编号……，可以连同游戏要的场合一起带着）。
    type Who: Copy + PartialEq;
    /// 附在一次获得上的东西（施加时的强度、来源……）；行里加的层数没有。
    type Note;
    /// 一行的前半（[`Host::before`]）带给后半的东西。
    type Carry;

    /// 局面里的嵌套计数。
    fn nest(&mut self) -> &mut Nest<Self::Who>;
    /// 连锁上限：查表最多嵌套几层。
    fn nest_cap(&self) -> u32;
    /// 超过上限，有一次增加没查表。
    fn cut(&mut self) {}

    /// 载体还在场（不在场的不加层数，也不再办后面的行）。
    fn alive(&self, who: Self::Who) -> bool;
    /// 载体的标签袋（没有这个载体是 None）。
    fn bag(&mut self, who: Self::Who) -> Option<&mut Bag>;
    /// 层数上限（至少 1）。
    fn cap(&self, tag: u32) -> i32;

    /// 层数变了：从 `was` 到 `now`（不相等）。每一次变化报一次，在别的回调之前。
    fn moved(&mut self, _who: Self::Who, _tag: u32, _was: i32, _now: i32, _how: How) {}
    /// 真的多了（查表之前）。`note` 是 [`gain`] 带进来的，行里加的是 None。
    fn grew(
        &mut self,
        _who: Self::Who,
        _tag: u32,
        _was: i32,
        _now: i32,
        _note: Option<Self::Note>,
    ) {
    }
    /// 这次增加引出的行都办完了，载体还在场。
    fn applied(&mut self, _who: Self::Who, _tag: u32, _was: i32, _now: i32) {}

    /// 这一行这一次免不免消耗。每办一行问一次（[`When::While`] 的行也问）。
    fn free(&mut self, _who: Self::Who, _row: u32) -> bool {
        false
    }
    /// 要消耗 `tag` 了：载体身上有没有东西替这一次挡掉（挡了返回 true，那样东西由游戏拿走）。
    fn spare(&mut self, _who: Self::Who, _row: u32, _tag: u32) -> bool {
        false
    }
    /// 层数变化之前的效果：按消耗前的层数算的都在这里办（伤害）。
    fn before(&mut self, who: Self::Who, row: u32) -> Self::Carry;
    /// 消耗、保底、减、乘之后，加层之前的效果。`done` 里是这一次实际消耗了什么。
    fn after(&mut self, _who: Self::Who, _row: u32, _done: Done, _carry: &mut Self::Carry) {}
    /// 这一行办完了（记账、发事件）。[`When::While`] 的行只到这里，`carry` 是 None。
    fn fired(&mut self, who: Self::Who, row: u32, done: Done, carry: Option<Self::Carry>);
}

struct Cap(i32);
impl TagRules for Cap {
    fn cap(&self, _: u32) -> i32 {
        self.0
    }
}

/// 给 `who` 加 `n` 层 `tag`（见模块说明）。返回实际多了几层。
pub fn gain<H: Host>(
    h: &mut H,
    t: &Table,
    who: H::Who,
    tag: u32,
    n: i32,
    note: Option<H::Note>,
) -> i32 {
    // 从外面进来的是新的来源：之前办到一半的行不拦它。
    let base = h.nest().base;
    h.nest().base = h.nest().busy.len();
    let got = add(h, t, who, tag, n, note, How::Gain);
    h.nest().base = base;
    got
}

/// 从 `who` 身上拿走至多 `n` 层 `tag`（消退、治好了这类表以外的减少）。返回实际拿走几层。
/// 减少不引出反应。
pub fn take<H: Host>(h: &mut H, who: H::Who, tag: u32, n: i32) -> i32 {
    lose(h, who, tag, n, How::Take)
}

fn lose<H: Host>(h: &mut H, who: H::Who, tag: u32, n: i32, how: How) -> i32 {
    let Some(bag) = h.bag(who) else { return 0 };
    let was = bag.n(tag);
    let got = bag.take(tag, n);
    if got > 0 {
        h.moved(who, tag, was, was - got, how);
    }
    got
}

/// 加层数，不换来源（行里的 `add` 走这里）。
fn add<H: Host>(
    h: &mut H,
    t: &Table,
    who: H::Who,
    tag: u32,
    n: i32,
    note: Option<H::Note>,
    how: How,
) -> i32 {
    if n <= 0 || !h.alive(who) {
        return 0;
    }
    let cap = h.cap(tag).max(1);
    let Some(bag) = h.bag(who) else { return 0 };
    let was = bag.n(tag);
    let now = (was as i64 + n as i64).min(cap as i64) as i32;
    if now <= was {
        return 0;
    }
    bag.set(&Cap(cap), tag, now);
    h.moved(who, tag, was, now, how);
    grown(h, t, who, tag, was, now, note);
    now - was
}

/// 层数已经从 `was` 加到 `now` 了：告诉游戏，查表，办行。
fn grown<H: Host>(
    h: &mut H,
    t: &Table,
    who: H::Who,
    tag: u32,
    was: i32,
    now: i32,
    note: Option<H::Note>,
) {
    h.grew(who, tag, was, now, note);
    check(h, t, who, tag, was);
    if h.alive(who) {
        h.applied(who, tag, was, now);
    }
}

fn check<H: Host>(h: &mut H, t: &Table, who: H::Who, tag: u32, was: i32) {
    if h.nest().depth >= h.nest_cap() {
        h.cut();
        return;
    }
    h.nest().depth += 1;
    for &ri in t.about(tag) {
        if !h.alive(who) {
            break;
        }
        let r = t.row(ri);
        if !h.bag(who).is_some_and(|b| r.met(b)) {
            continue;
        }
        // 期间有效的行：增加之前已经成立的不再报（另一边没变，只看这个标签原来够不够）。
        if r.when == When::While
            && (r.a.0 != tag || was >= r.a.1.max(1))
            && (r.b.0 != tag || was >= r.b.1.max(1))
        {
            continue;
        }
        if t.no_repeat {
            let base = h.nest().base;
            if h.nest().busy[base..].contains(&(who, ri)) {
                continue;
            }
            h.nest().busy.push((who, ri));
            fire(h, t, who, ri);
            h.nest().busy.pop();
        } else {
            fire(h, t, who, ri);
        }
    }
    h.nest().depth -= 1;
}

fn fire<H: Host>(h: &mut H, t: &Table, who: H::Who, ri: u32) {
    let r = t.row(ri);
    let mut done = Done {
        free: h.free(who, ri),
        ..Done::default()
    };
    if r.when == When::While {
        h.fired(who, ri, done, None);
        return;
    }
    let mut carry = h.before(who, ri);
    if let (Some(e), false) = (r.eat, done.free) {
        if h.spare(who, ri, e) {
            done.spared = true;
        } else {
            let n = lose(h, who, e, i32::MAX, How::Eat(ri));
            if n > 0 {
                done.eaten = Some((e, n));
            }
        }
    }
    for &(tag, n) in &r.floor {
        let cap = h.cap(tag).max(1);
        raise(h, t, who, tag, How::Floor(ri), |was| was.max(n.min(cap)));
    }
    for &(tag, n) in &r.sub {
        lose(h, who, tag, n, How::Sub(ri));
    }
    for &(tag, k) in &r.mul {
        let cap = h.cap(tag).max(1);
        raise(h, t, who, tag, How::Mul(ri), |was| {
            k.of_round(was as i64).clamp(0, cap as i64) as i32
        });
    }
    h.after(who, ri, done, &mut carry);
    for &(tag, n) in &r.add {
        add(h, t, who, tag, n, None, How::Add(ri));
    }
    h.fired(who, ri, done, Some(carry));
}

/// 直接改层数（保底、乘）。表说要查时，多出来的走 [`grown`]。
fn raise<H: Host>(h: &mut H, t: &Table, who: H::Who, tag: u32, how: How, to: impl Fn(i32) -> i32) {
    let cap = h.cap(tag).max(1);
    let Some(bag) = h.bag(who) else { return };
    let was = bag.n(tag);
    let now = to(was);
    if now == was {
        return;
    }
    bag.set(&Cap(cap), tag, now);
    h.moved(who, tag, was, now, how);
    if t.recheck && now > was {
        grown(h, t, who, tag, was, now, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: u32 = 0;
    const B: u32 = 1;
    const C: u32 = 2;

    #[derive(Default)]
    struct Pot {
        bags: Vec<Bag>,
        nest: Nest<usize>,
        cap: u32,
        cut: u32,
        free_once: Vec<u32>,
        log: Vec<String>,
        /// 第一次有行办完时，游戏另外再投的料（别的东西对这件事的反应）。
        echo: Option<(&'static Table, u32, i32)>,
        moves: Vec<(u32, i32, i32, How)>,
    }

    impl Host for Pot {
        type Who = usize;
        type Note = &'static str;
        type Carry = i32;
        fn nest(&mut self) -> &mut Nest<usize> {
            &mut self.nest
        }
        fn nest_cap(&self) -> u32 {
            self.cap
        }
        fn cut(&mut self) {
            self.cut += 1;
        }
        fn alive(&self, who: usize) -> bool {
            who < self.bags.len()
        }
        fn bag(&mut self, who: usize) -> Option<&mut Bag> {
            self.bags.get_mut(who)
        }
        fn cap(&self, _: u32) -> i32 {
            10
        }
        fn moved(&mut self, _: usize, tag: u32, was: i32, now: i32, how: How) {
            self.moves.push((tag, was, now, how));
        }
        fn grew(&mut self, _: usize, tag: u32, was: i32, now: i32, note: Option<&'static str>) {
            self.log
                .push(format!("grew {tag} {was}>{now} {}", note.unwrap_or("-")));
        }
        fn free(&mut self, _: usize, row: u32) -> bool {
            let first = !self.free_once.contains(&row);
            if first && self.cap == 99 {
                self.free_once.push(row);
            }
            first && self.cap == 99
        }
        fn before(&mut self, who: usize, row: u32) -> i32 {
            self.bags[who].n(A)
        }
        fn fired(&mut self, _: usize, row: u32, done: Done, carry: Option<i32>) {
            self.log
                .push(format!("fired {row} {:?} {:?}", done.eaten, carry));
            if let Some((t, tag, n)) = self.echo.take() {
                gain(self, t, 0, tag, n, None);
            }
        }
    }

    fn pot(cap: u32) -> Pot {
        Pot {
            bags: vec![Bag::new()],
            cap,
            ..Pot::default()
        }
    }

    /// 甲乙相遇：吃掉甲，加三层乙。
    fn ignite() -> Row {
        Row {
            eat: Some(A),
            add: vec![(B, 3)],
            ..Row::new((A, 1), (B, 1), When::Gain)
        }
    }

    #[test]
    fn a_row_fires_when_the_second_tag_arrives() {
        let t = Table::new(vec![ignite()]);
        let mut p = pot(3);
        assert_eq!(gain(&mut p, &t, 0, B, 2, Some("lamp")), 2);
        assert_eq!(gain(&mut p, &t, 0, A, 1, None), 1);
        assert_eq!((p.bags[0].n(A), p.bags[0].n(B)), (0, 5));
        assert_eq!(
            p.log,
            [
                "grew 1 0>2 lamp",
                "grew 0 0>1 -",
                "grew 1 2>5 -",
                "fired 0 Some((0, 1)) Some(1)"
            ]
        );
    }

    #[test]
    fn at_the_cap_nothing_grows_and_nothing_fires() {
        let t = Table::new(vec![ignite()]);
        let mut p = pot(3);
        gain(&mut p, &t, 0, B, 10, None);
        p.log.clear();
        assert_eq!(gain(&mut p, &t, 0, B, 4, None), 0);
        assert!(p.log.is_empty());
    }

    /// 先到的行先用掉材料：后面的行重新看条件。
    #[test]
    fn earlier_rows_take_the_material_first() {
        let second = Row {
            eat: Some(A),
            mul: vec![(C, Ratio(20_000))],
            ..Row::new((A, 1), (C, 1), When::Gain)
        };
        let t = Table::new(vec![ignite(), second]);
        let mut p = pot(3);
        gain(&mut p, &t, 0, B, 2, None);
        gain(&mut p, &t, 0, C, 3, None);
        gain(&mut p, &t, 0, A, 1, None);
        assert_eq!(
            (p.bags[0].n(A), p.bags[0].n(B), p.bags[0].n(C)),
            (0, 5, 3),
            "第二行没轮到"
        );
        // 第一次免耗：甲留着。加出来的乙又碰上甲，同一行紧跟着再办一次，这次照常消耗。
        let mut p = pot(99);
        gain(&mut p, &t, 0, B, 2, None);
        gain(&mut p, &t, 0, C, 3, None);
        gain(&mut p, &t, 0, A, 1, None);
        assert_eq!((p.bags[0].n(A), p.bags[0].n(B), p.bags[0].n(C)), (0, 8, 3));
    }

    /// 乘出来的层数查不查表由表说。
    #[test]
    fn recheck_sends_multiplied_layers_through_the_table() {
        let double = Row {
            eat: Some(A),
            mul: vec![(C, Ratio(20_000))],
            ..Row::new((A, 1), (C, 1), When::Gain)
        };
        let blast = Row {
            eat: Some(C),
            ..Row::new((C, 5), (B, 5), When::Gain)
        };
        let run = |recheck| {
            let mut t = Table::new(vec![double.clone(), blast.clone()]);
            t.recheck = recheck;
            let mut p = pot(3);
            gain(&mut p, &t, 0, B, 5, None);
            gain(&mut p, &t, 0, C, 3, None);
            gain(&mut p, &t, 0, A, 1, None);
            p.bags[0].n(C)
        };
        assert_eq!(run(false), 6);
        assert_eq!(run(true), 0);
    }

    /// 不许重复时，免耗留下的材料不被同一行再用，留给后面的行。
    #[test]
    fn no_repeat_leaves_the_spared_material_for_later_rows() {
        let second = Row {
            eat: Some(A),
            mul: vec![(C, Ratio(20_000))],
            ..Row::new((A, 1), (C, 1), When::Gain)
        };
        let mut t = Table::new(vec![ignite(), second]);
        t.no_repeat = true;
        let mut p = pot(99);
        gain(&mut p, &t, 0, B, 2, None);
        gain(&mut p, &t, 0, C, 3, None);
        gain(&mut p, &t, 0, A, 1, None);
        assert_eq!((p.bags[0].n(A), p.bags[0].n(B), p.bags[0].n(C)), (1, 5, 6));
        // 下一次增加照常能再办这一行。
        gain(&mut p, &t, 0, B, 1, None);
        assert_eq!((p.bags[0].n(A), p.bags[0].n(B)), (0, 9));
        assert!(p.nest.busy.is_empty());
    }

    /// 每一次层数变化报一次，带着怎么变的；把它们依次套在空袋子上，得到的就是最后的袋子。
    #[test]
    fn every_change_is_reported_with_its_cause() {
        let quench = Row {
            eat: Some(B),
            floor: vec![(C, 2)],
            sub: vec![(A, 1)],
            mul: vec![(C, Ratio(20_000))],
            ..Row::new((A, 2), (B, 1), When::Gain)
        };
        let t = Table::new(vec![quench]);
        let mut p = pot(3);
        gain(&mut p, &t, 0, A, 3, None);
        gain(&mut p, &t, 0, B, 1, None);
        assert_eq!(take(&mut p, 0, A, 5), 2);
        assert_eq!(take(&mut p, 0, A, 1), 0);
        assert_eq!(
            p.moves,
            [
                (A, 0, 3, How::Gain),
                (B, 0, 1, How::Gain),
                (B, 1, 0, How::Eat(0)),
                (C, 0, 2, How::Floor(0)),
                (A, 3, 2, How::Sub(0)),
                (C, 2, 4, How::Mul(0)),
                (A, 2, 0, How::Take),
            ]
        );
        let mut replay = Bag::new();
        for &(tag, was, now, _) in &p.moves {
            assert_eq!(replay.n(tag), was);
            replay.set(&Cap(10), tag, now);
        }
        assert_eq!(replay, p.bags[0]);
    }

    /// 游戏在效果里另外投的料是新的来源，不拦。
    #[test]
    fn no_repeat_lets_a_fresh_source_through() {
        let mut t = Table::new(vec![ignite()]);
        t.no_repeat = true;
        let t: &'static Table = Box::leak(Box::new(t));
        let mut p = pot(3);
        p.echo = Some((t, A, 1));
        gain(&mut p, t, 0, B, 1, None);
        gain(&mut p, t, 0, A, 1, None);
        let fired = p.log.iter().filter(|l| l.starts_with("fired")).count();
        assert_eq!(fired, 2, "另外投的甲又碰上乙");
        assert_eq!((p.bags[0].n(A), p.bags[0].n(B)), (0, 7));
        assert_eq!((p.nest.base, p.nest.busy.len()), (0, 0));
    }

    /// 期间有效的行在从不成立到成立时报一次，断了再成立再报，不改层数。
    #[test]
    fn a_while_row_reports_each_time_it_starts_to_hold() {
        let t = Table::new(vec![Row::new((A, 1), (B, 2), When::While)]);
        let fired = |p: &Pot| p.log.iter().filter(|l| l.starts_with("fired")).count();
        let mut p = pot(3);
        gain(&mut p, &t, 0, A, 1, None);
        gain(&mut p, &t, 0, B, 1, None);
        assert_eq!(fired(&p), 0, "乙不到两层");
        gain(&mut p, &t, 0, B, 1, None);
        assert_eq!(fired(&p), 1, "乙到两层，成立了");
        assert_eq!(p.log.last().unwrap(), "fired 0 None None");
        gain(&mut p, &t, 0, B, 1, None);
        gain(&mut p, &t, 0, A, 1, None);
        assert_eq!(fired(&p), 1, "已经成立，再加不报");
        p.bags[0].take(B, 2);
        gain(&mut p, &t, 0, B, 1, None);
        assert_eq!(fired(&p), 2, "断了再成立");
        assert!(t.row(0).met(&p.bags[0]));
        assert_eq!(t.met(&p.bags[0]).collect::<Vec<_>>(), [0]);
    }

    /// 两行互相加：到上限为止，超过的记截断。
    #[test]
    fn nesting_stops_at_the_cap() {
        let ping = Row {
            add: vec![(B, 1)],
            ..Row::new((A, 1), (A, 1), When::Gain)
        };
        let pong = Row {
            add: vec![(A, 1)],
            ..Row::new((B, 1), (B, 1), When::Gain)
        };
        let t = Table::new(vec![ping, pong]);
        let mut p = pot(3);
        gain(&mut p, &t, 0, A, 1, None);
        assert_eq!(p.cut, 1);
        assert_eq!((p.bags[0].n(A), p.bags[0].n(B)), (2, 2));
        assert_eq!(p.nest.depth(), 0);
    }
}
