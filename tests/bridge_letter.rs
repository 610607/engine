//! 断桥送信（#210）：NPC 不带 AI，只带性格标签、关系和见闻，按行动优先表挑事做，承诺做到底。
//! 第四个只用可复用层搭的小游戏（`tests/layers.rs` 的 `small_games_use_only_the_reusable_layers`
//! 拦）：存放按列（`kernel::cols`），见闻和兴趣区（`rules::lore`），承诺和优先表
//! （`rules::agenda`，挑行走 `rules::react`），图和路（`rules::space`），逐步走（`rules::walk`），
//! 守卫赶狼是一局回合制（`rules::turns`：守卫和狼轮流咬，狼伤到门槛就跑）。
//!
//! 一张九乘五的小图，中间一列是河，桥断了，只有南边一处浅滩（走进去花三刻）。桥东头躺着一个
//! 伤者，旁边来了一头狼。
//!
//! - 谨慎的药师看见狼，过浅滩去村口找守卫求援；守卫动身以后，他跟着回到伤者身边给他治伤。
//! - 守约的驿卒身上有一封信要送到西边的驿站。他先记下伤者在哪，到村口告诉守卫，再接着送信。
//! - 贪财的挑夫欠伤者人情，但没认出他，去北边捡药草卖钱。有人喊出伤者的名字、他听见了，就
//!   放下药草去背伤者。
//! - 守卫在村口，听说了伤者就去，到了把狼赶走。
//!
//! 同一刻里的先后：走（按行号，到了就做那件事）→ 看见（狼、伤者、狼跑了；喊名字）→ 交换见闻
//! （挨着的两人，按行号成对）→ 被叫醒的人（新知道了事、手上空了）按优先表挑事。
//!
//! 每条事件记下“因为哪一条”：知道一件事的原因是看见它的那一刻或告诉他的人知道它的那一条，
//! 接下一件事的原因是叫醒他的那条见闻，做成一件事的原因是接下它的那一条。同一个种子改一个
//! 事实重放（挑夫认出伤者、守卫收不到消息），因果链跟着分叉。

use engine::kernel::cols::{Col, Row};
use engine::rules::actor::{self, Cast, Life};
use engine::rules::agenda::{self, Commit, Urgent};
use engine::rules::lore::How;
use engine::rules::react::scene;
use engine::rules::space::grid::Cell;
use engine::rules::space::grid::Grid;
use engine::rules::space::zones::Zones;
use engine::rules::space::{self, Graph};
use engine::rules::turns::{self, Turns};
use engine::rules::walk::{self, Flow, Walker};
use std::collections::BTreeMap;

const GRID: Grid = Grid { w: 9, h: 5 };
const END: i64 = 120;

fn at(x: i32, y: i32) -> Cell {
    GRID.idx(x, y).unwrap()
}

/// 河在 x = 4：桥 (4, 2) 断了，浅滩 (4, 4) 走进去花三刻，别处过不去。
fn cost(v: Cell) -> Option<u32> {
    match GRID.xy(v) {
        (4, 4) => Some(3),
        (4, _) => None,
        _ => Some(1),
    }
}

struct Map;

impl Graph for Map {
    type Cost = u32;
    fn size(&self) -> usize {
        GRID.tiles()
    }
    fn neighbors(&self, u: usize) -> impl Iterator<Item = usize> {
        GRID.neighbors(u as Cell).map(|c| c as usize)
    }
    fn enter(&self, v: usize) -> Option<u32> {
        cost(v as Cell)
    }
}

/// 见得到、说得出的事。
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Fact {
    Wolf,
    Injured,
    /// 伤者叫什么（认出他的人才用得上）。
    Name,
    WolfGone,
    /// 守卫动身了。
    GuardGoing,
    /// 自己做成了的事（记成自己知道的事，优先表就不会再挑它）。
    Did(Act),
}

/// 这些事不会说错。
impl engine::rules::lore::Claim for Fact {
    type About = Fact;
    fn about(&self) -> Fact {
        *self
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Act {
    SeekHelp,
    Report,
    Rescue,
    Escort,
    Carry,
    Deliver,
    Gather,
}

/// 性格标签（按位）。
const CAUTIOUS: u8 = 1;
const DUTIFUL: u8 = 2;
const GREEDY: u8 = 4;
const GUARD: u8 = 8;
const LETTER: u8 = 16;

/// 行号：四个会动的人，伤者，两个地方（驿站、药草地）。地方只当“对象”用，不进各列。
const HEALER: usize = 0;
const COURIER: usize = 1;
const PORTER: usize = 2;
const WARDEN: usize = 3;
const VICTIM: usize = 4;
const POST: usize = 5;
const HERBS: usize = 6;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum What {
    WolfCame,
    Shout,
    Learned(Fact, How),
    Took(Act),
    Dropped(Act),
    Done(Act),
    WolfLeft,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Ev {
    t: i64,
    who: usize,
    what: What,
    cause: Option<usize>,
}

/// 改哪一个事实重放。
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Change {
    None,
    /// 第 1 刻有人在桥头喊出伤者的名字。
    Shout,
    /// 守卫听不到别人说的话。
    DeafGuard,
}

/// 局面：各列按行号对齐（#213）。
struct Town {
    tags: Col<u8>,
    owes: Col<Option<Row>>,
    radius: Col<i32>,
    /// 走到下一格要等到几点。
    ready: Col<i64>,
    /// 站位、见闻、承诺（`rules::actor`）。
    cast: Cast<Fact, Act, usize, Zones>,
    /// 眼下看见的这件事因为哪一条事件（看见时填上，`noted` 读）。
    cause: Option<usize>,
    wolf: Option<Cell>,
    log: Vec<Ev>,
    /// 谁的哪条见闻是哪一条事件（因果链的接头）。
    learned_at: BTreeMap<(usize, Fact), usize>,
    /// 接下手上这件事的那一条事件。
    took_at: BTreeMap<usize, usize>,
    change: Change,
}

impl Town {
    fn new(change: Change) -> Town {
        let mut t = Town {
            tags: Col::default(),
            owes: Col::default(),
            radius: Col::default(),
            ready: Col::default(),
            cast: Cast::new(Zones::new(GRID, 3), 16),
            cause: None,
            wolf: None,
            log: Vec::new(),
            learned_at: BTreeMap::new(),
            took_at: BTreeMap::new(),
            change,
        };
        let people = [
            (CAUTIOUS, None, 3, at(6, 3)),
            (DUTIFUL | LETTER, None, 2, at(6, 1)),
            (GREEDY, Some(Row(VICTIM as u32)), 2, at(7, 3)),
            (GUARD, None, 3, at(0, 2)),
            (0, None, 0, at(5, 2)),
        ];
        for (tags, owes, radius, cell) in people {
            let r = t.tags.push(tags);
            t.owes.push(owes);
            t.radius.push(radius);
            t.ready.push(0);
            assert_eq!(t.cast.push(), r);
            t.cast.place.put(r, Some(cell));
        }
        t
    }

    fn note(&mut self, t: i64, who: usize, what: What, cause: Option<usize>) -> usize {
        self.log.push(Ev {
            t,
            who,
            what,
            cause,
        });
        self.log.len() - 1
    }

    fn knows(&self, who: usize, f: Fact) -> bool {
        self.cast.knows(Row(who as u32), f)
    }

    /// 看见一件事（`cause`：因为哪一条事件），新的返回 true。
    fn learn(&mut self, t: i64, who: usize, f: Fact, cause: Option<usize>) -> bool {
        self.cause = cause;
        let new = actor::see(self, t, Row(who as u32), f);
        self.cause = None;
        new
    }

    fn cell_of(&self, thing: usize) -> Cell {
        match thing {
            POST => at(0, 0),
            HERBS => at(8, 0),
            _ => self.cast.place.at(Row(thing as u32)).unwrap(),
        }
    }
}

impl Life for Town {
    type Fact = Fact;
    type Act = Act;
    type Target = usize;
    type Place = Zones;

    fn cast(&self) -> &Cast<Fact, Act, usize, Zones> {
        &self.cast
    }

    fn cast_mut(&mut self) -> &mut Cast<Fact, Act, usize, Zones> {
        &mut self.cast
    }

    /// 做过的事不往外说；收不到消息的那一版，守卫听不见。
    fn tells(&self, _: Row, to: Row, f: Fact) -> bool {
        !matches!(f, Fact::Did(_)) && !(self.change == Change::DeafGuard && to.0 as usize == WARDEN)
    }

    fn noted(&mut self, t: i64, who: Row, f: Fact, from: Option<Row>) {
        let who = who.0 as usize;
        let (how, cause) = match from {
            None => (How::Saw, self.cause),
            Some(o) => (How::Told, self.learned_at.get(&(o.0 as usize, f)).copied()),
        };
        let e = self.note(t, who, What::Learned(f, how), cause);
        self.learned_at.insert((who, f), e);
    }

    fn choose(&self, t: i64, who: Row, current: Option<u8>) -> Option<Commit<Act, usize>> {
        choose(self, who.0 as usize, current).map(|(act, target, urgency)| Commit {
            act,
            target,
            urgency,
            since: t,
        })
    }

    fn took(&mut self, t: i64, who: Row, c: Commit<Act, usize>, old: Option<Commit<Act, usize>>) {
        let who = who.0 as usize;
        // 原因：这一行读的那条见闻；不读见闻的行（送信、捡药草），是他手上空出来的那一刻。
        let cause = key(c.act)
            .and_then(|f| self.learned_at.get(&(who, f)).copied())
            .or_else(|| {
                self.log
                    .iter()
                    .rposition(|e| e.who == who && matches!(e.what, What::Done(_)))
            });
        if let Some(old) = old {
            self.note(t, who, What::Dropped(old.act), cause);
        }
        let e = self.note(t, who, What::Took(c.act), cause);
        self.took_at.insert(who, e);
        if c.act == Act::Rescue {
            self.learn(t, who, Fact::GuardGoing, Some(e));
        }
    }
}

/// 优先表的一行。
#[derive(Copy, Clone, Debug)]
struct Line {
    act: Act,
    urgency: u8,
}

/// 优先表的一行连同行号。
#[derive(Copy, Clone, Debug)]
struct Ln(#[allow(dead_code)] usize, Line);

impl Urgent for Ln {
    fn urgency(&self) -> u8 {
        self.1.urgency
    }
}

const TABLE: [Line; 7] = [
    Line {
        act: Act::SeekHelp,
        urgency: 4,
    },
    Line {
        act: Act::Carry,
        urgency: 3,
    },
    Line {
        act: Act::Rescue,
        urgency: 3,
    },
    Line {
        act: Act::Report,
        urgency: 2,
    },
    Line {
        act: Act::Escort,
        urgency: 2,
    },
    Line {
        act: Act::Deliver,
        urgency: 1,
    },
    Line {
        act: Act::Gather,
        urgency: 1,
    },
];

/// 这一行在 `me` 和对象 `o` 之间成不成立：性格、关系、见闻。
fn holds(t: &Town, act: Act, me: usize, o: usize) -> bool {
    let tag = |k: u8| t.tags.get(Row(me as u32)) & k != 0;
    let k = |f: Fact| t.knows(me, f);
    let fresh = !k(Fact::Did(act));
    fresh
        && match act {
            Act::SeekHelp => tag(CAUTIOUS) && k(Fact::Wolf) && !k(Fact::WolfGone) && o == WARDEN,
            Act::Carry => t.owes.get(Row(me as u32)) == Some(Row(o as u32)) && k(Fact::Name),
            Act::Rescue => tag(GUARD) && k(Fact::Injured) && !k(Fact::WolfGone) && o == VICTIM,
            Act::Report => tag(DUTIFUL) && k(Fact::Injured) && o == WARDEN,
            Act::Escort => tag(CAUTIOUS) && k(Fact::GuardGoing) && o == VICTIM,
            Act::Deliver => tag(LETTER) && o == POST,
            Act::Gather => tag(GREEDY) && o == HERBS,
        }
}

/// 这一行挑中时读的是哪条见闻（因果链接在它上面）。
fn key(act: Act) -> Option<Fact> {
    match act {
        Act::SeekHelp => Some(Fact::Wolf),
        Act::Carry => Some(Fact::Name),
        Act::Rescue | Act::Report => Some(Fact::Injured),
        Act::Escort => Some(Fact::GuardGoing),
        Act::Deliver | Act::Gather => None,
    }
}

/// 挑事：优先表的行按先后，对象是所有人和两个地方。
fn choose(t: &Town, me: usize, current: Option<u8>) -> Option<(Act, usize, u8)> {
    let s = scene(
        || TABLE.iter().copied().enumerate().map(|(i, l)| Ln(i, l)),
        |_, _| true,
        |_: usize| 0..=HERBS,
        |Ln(_, l): Ln, me: usize, o: usize| holds(t, l.act, me, o).then_some(()),
    );
    agenda::pick(&s, me, current).map(|h| (h.row.1.act, h.other, h.row.1.urgency))
}

/// 一个人往前走一格。
struct Step {
    who: usize,
    t: i64,
}

impl Walker<Town> for Step {
    fn enter(&mut self, w: &mut Town, to: usize) -> Flow {
        let r = Row(self.who as u32);
        w.cast.place.put(r, Some(to as Cell));
        w.ready.set(r, self.t + cost(to as Cell).unwrap() as i64);
        Flow::Halt
    }
}

/// 守卫赶狼：一局回合制，每回合守卫先砍、狼再咬；狼的血掉到门槛它就跑，守卫倒了狼就留下。
#[derive(Clone, Debug, PartialEq)]
struct Duel {
    guard_hp: i32,
    guard_atk: i32,
    wolf_hp: i32,
    wolf_atk: i32,
    /// 狼的血掉到这里（含）就跑。
    flee_at: i32,
    rounds: u32,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Biter {
    Guard,
    Wolf,
}

impl Duel {
    fn guard_vs_wolf() -> Duel {
        Duel {
            guard_hp: 12,
            guard_atk: 4,
            wolf_hp: 10,
            wolf_atk: 3,
            flee_at: 4,
            rounds: 0,
        }
    }

    /// 打完：狼跑了是 `true`。
    fn fight(mut self) -> bool {
        turns::run(&mut self);
        self.settled() == Some(true)
    }
}

impl Turns for Duel {
    type Who = Biter;
    /// 狼跑了是 `true`，守卫倒了是 `false`。
    type End = bool;

    fn segments(&self) -> usize {
        1
    }

    fn rounds(&self) -> u32 {
        6
    }

    fn open_segment(&mut self, _: usize) {}

    fn open_round(&mut self, _: usize, _: u32) {
        self.rounds += 1;
    }

    fn settled(&self) -> Option<bool> {
        if self.wolf_hp <= self.flee_at {
            Some(true)
        } else if self.guard_hp <= 0 {
            Some(false)
        } else {
            None
        }
    }

    fn order(&mut self) -> Vec<Biter> {
        vec![Biter::Guard, Biter::Wolf]
    }

    fn attached(&self, _: Biter) -> Vec<Biter> {
        Vec::new()
    }

    fn may_go(&self, _: Biter) -> bool {
        true
    }

    fn turn(&mut self, who: Biter, _: Option<Biter>) -> turns::Flow {
        match who {
            Biter::Guard => self.wolf_hp -= self.guard_atk,
            Biter::Wolf => self.guard_hp -= self.wolf_atk,
        }
        turns::Flow::Go
    }

    fn close_round(&mut self, _: usize, _: u32) {}

    fn close_segment(&mut self, _: usize, _: Option<bool>) -> turns::Flow {
        turns::Flow::Go
    }
}

/// 到了：做那件事。
fn arrive(w: &mut Town, t: i64, who: usize, c: Commit<Act, usize>) {
    let cause = w.took_at.get(&who).copied();
    let e = w.note(t, who, What::Done(c.act), cause);
    w.learn(t, who, Fact::Did(c.act), Some(e));
    if c.act == Act::Rescue {
        if let Some(wc) = w.wolf {
            if GRID.manhattan(wc, w.cell_of(who)) <= 2 && Duel::guard_vs_wolf().fight() {
                w.wolf = None;
                w.note(t, who, What::WolfLeft, Some(e));
            }
        }
    }
    w.cast.agenda.clear(Row(who as u32));
}

fn tick(w: &mut Town, t: i64) {
    // 1. 走：手上有事、到了出发时刻的人走一格；到了就做。
    for who in 0..VICTIM {
        let r = Row(who as u32);
        let Some(c) = w.cast.agenda.of(r) else {
            continue;
        };
        if w.ready.get(r) > t {
            continue;
        }
        let here = w.cell_of(who);
        let goal = w.cell_of(c.target);
        let near = GRID.manhattan(here, goal) <= (c.target < POST) as i32;
        if !near {
            let path = space::shortest(&Map, &[here as usize], goal as usize).expect("a way");
            walk::step(&mut Step { who, t }, w, path[1]);
        }
        let here = w.cell_of(who);
        if GRID.manhattan(here, goal) <= (c.target < POST) as i32 {
            arrive(w, t, who, c);
        }
    }
    // 2. 看见。
    let mut sees: Vec<(usize, Fact, Option<usize>)> = Vec::new();
    if t == 0 {
        w.wolf = Some(at(5, 1));
        let e = w.note(t, VICTIM, What::WolfCame, None);
        for r in w.cast.place.near(at(5, 1), 3) {
            sees.push((r.0 as usize, Fact::Wolf, Some(e)));
        }
    }
    if t == 1 && w.change == Change::Shout {
        let e = w.note(t, VICTIM, What::Shout, None);
        for r in w.cast.place.near(at(5, 2), 3) {
            sees.push((r.0 as usize, Fact::Name, Some(e)));
        }
    }
    let left = w
        .log
        .iter()
        .rposition(|e| e.what == What::WolfLeft && e.t == t);
    for who in 0..VICTIM {
        let here = w.cell_of(who);
        let rad = w.radius.get(Row(who as u32));
        if let Some(wc) = w.wolf {
            if GRID.manhattan(here, wc) <= rad {
                sees.push((who, Fact::Wolf, None));
            }
        }
        if GRID.manhattan(here, w.cell_of(VICTIM)) <= rad {
            sees.push((who, Fact::Injured, None));
            if left.is_some() {
                sees.push((who, Fact::WolfGone, left));
            }
        }
    }
    sees.sort_by_key(|s| s.0);
    let mut woke = vec![false; VICTIM];
    for (who, f, cause) in sees {
        if who < VICTIM && w.learn(t, who, f, cause) {
            woke[who] = true;
        }
    }
    // 3. 交换见闻：挨着的两人（按行号成对）。
    for a in 0..VICTIM {
        for b in a + 1..VICTIM {
            if GRID.manhattan(w.cell_of(a), w.cell_of(b)) > 1 {
                continue;
            }
            for r in actor::meet(w, t, Row(a as u32), Row(b as u32)) {
                woke[r.0 as usize] = true;
            }
        }
    }
    // 4. 被叫醒的、手上空了的人挑事。
    for who in 0..VICTIM {
        let r = Row(who as u32);
        if !woke[who] && w.cast.agenda.of(r).is_some() {
            continue;
        }
        actor::rethink(w, t, r);
    }
}

fn play(change: Change) -> Vec<Ev> {
    let mut w = Town::new(change);
    for t in 0..END {
        tick(&mut w, t);
    }
    w.log
}

/// 一条事件往回追到头的因果链：（谁、什么），最早的在前。
fn chain(log: &[Ev], mut e: usize) -> Vec<(usize, What)> {
    let mut out = vec![(log[e].who, log[e].what)];
    while let Some(c) = log[e].cause {
        out.push((log[c].who, log[c].what));
        e = c;
    }
    out.reverse();
    out
}

fn find(log: &[Ev], who: usize, what: What) -> Option<usize> {
    log.iter().position(|e| e.who == who && e.what == what)
}

fn show(log: &[Ev]) -> String {
    log.iter()
        .enumerate()
        .map(|(i, e)| {
            format!(
                "{i:3} t{:3} #{} {:?} <- {:?}\n",
                e.t, e.who, e.what, e.cause
            )
        })
        .collect()
}

#[test]
fn the_story_plays_out_and_each_step_has_a_cause() {
    let log = play(Change::None);
    eprintln!("{}", show(&log));
    // 药师：看见狼 → 求援 → 守卫听说伤者 → 守卫动身 → 药师知道守卫动身 → 跟去 → 治好。
    let healed = find(&log, HEALER, What::Done(Act::Escort)).expect("the healer gets there");
    let c = chain(&log, healed);
    assert_eq!(
        c,
        vec![
            (HEALER, What::Learned(Fact::Injured, How::Saw)),
            (WARDEN, What::Learned(Fact::Injured, How::Told)),
            (WARDEN, What::Took(Act::Rescue)),
            (WARDEN, What::Learned(Fact::GuardGoing, How::Saw)),
            (HEALER, What::Learned(Fact::GuardGoing, How::Told)),
            (HEALER, What::Took(Act::Escort)),
            (HEALER, What::Done(Act::Escort)),
        ],
        "{}",
        show(&log)
    );
    // 药师先去求援，原因是看见了狼。
    let help = find(&log, HEALER, What::Took(Act::SeekHelp)).unwrap();
    assert_eq!(
        chain(&log, help),
        vec![
            (VICTIM, What::WolfCame),
            (HEALER, What::Learned(Fact::Wolf, How::Saw)),
            (HEALER, What::Took(Act::SeekHelp)),
        ]
    );
    // 守卫到了，狼跑了。
    assert!(find(&log, WARDEN, What::WolfLeft).is_some());
    // 驿卒先报信、再送信。
    let report = find(&log, COURIER, What::Done(Act::Report)).unwrap();
    let deliver = find(&log, COURIER, What::Done(Act::Deliver)).unwrap();
    assert!(report < deliver);
    assert!(
        find(&log, COURIER, What::Took(Act::Report)).unwrap()
            < find(&log, COURIER, What::Took(Act::Deliver)).unwrap()
    );
    // 挑夫没认出伤者，捡药草去了。
    assert!(find(&log, PORTER, What::Done(Act::Gather)).is_some());
    assert!(find(&log, PORTER, What::Took(Act::Carry)).is_none());
}

#[test]
fn a_shouted_name_turns_the_porter_around() {
    let log = play(Change::Shout);
    eprintln!("{}", show(&log));
    let carried = find(&log, PORTER, What::Done(Act::Carry)).expect("the porter carries him");
    assert_eq!(
        chain(&log, carried),
        vec![
            (VICTIM, What::Shout),
            (PORTER, What::Learned(Fact::Name, How::Saw)),
            (PORTER, What::Took(Act::Carry)),
            (PORTER, What::Done(Act::Carry)),
        ]
    );
    // 他本来在去捡药草的路上：先放下，背完伤者再去捡。
    let dropped = find(&log, PORTER, What::Dropped(Act::Gather)).unwrap();
    assert!(dropped < carried);
    assert!(carried < find(&log, PORTER, What::Done(Act::Gather)).unwrap());
    // 别人的事照旧。
    let base = play(Change::None);
    for (who, what) in [
        (HEALER, What::Done(Act::Escort)),
        (COURIER, What::Done(Act::Deliver)),
    ] {
        let t = |l: &[Ev]| l[find(l, who, what).unwrap()].t;
        assert_eq!(t(&log), t(&base), "{who} {what:?}");
    }
}

#[test]
fn a_guard_who_hears_nothing_breaks_the_rescue() {
    let log = play(Change::DeafGuard);
    eprintln!("{}", show(&log));
    // 药师和驿卒都去村口说了，守卫没听见：不动身，狼不走，药师也不回去。
    assert!(find(&log, HEALER, What::Done(Act::SeekHelp)).is_some());
    assert!(find(&log, COURIER, What::Done(Act::Report)).is_some());
    assert!(find(&log, WARDEN, What::Took(Act::Rescue)).is_none());
    assert!(find(&log, WARDEN, What::WolfLeft).is_none());
    assert!(find(&log, HEALER, What::Took(Act::Escort)).is_none());
    // 信照样送到。
    assert!(find(&log, COURIER, What::Done(Act::Deliver)).is_some());
}

#[test]
fn the_same_seed_plays_the_same() {
    for change in [Change::None, Change::Shout, Change::DeafGuard] {
        assert_eq!(play(change), play(change));
    }
}

#[test]
fn the_guard_drives_the_wolf_off_in_two_rounds() {
    let mut d = Duel::guard_vs_wolf();
    assert_eq!(turns::run(&mut d), turns::Beat::Done);
    // 第一回合砍 4（狼 10 → 6），狼咬 3（守卫 12 → 9）；第二回合再砍 4，狼 2，跑了，不再咬。
    assert_eq!((d.rounds, d.wolf_hp, d.guard_hp), (2, 2, 9));
    // 守卫太弱：狼留下。
    let weak = Duel {
        guard_hp: 3,
        guard_atk: 1,
        ..Duel::guard_vs_wolf()
    };
    assert!(!weak.fight());
}
