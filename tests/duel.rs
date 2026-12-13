//! 对决（#1 E5）：两人的卡牌小局，没有地图。用来验收数值和标签互相影响的时序
//! （docs/timing.md）：响应在外（`contest::Stack`，后加的先结算），自动连锁在内
//! （`bus::Cascade::run_settled`，先进先出、带查档点），档位（`rules::band`）、标签袋
//! （`rules::tags`）、数量写法（`data::grammar::amount`）、条件式和另一个量的几成比、限次
//! （`react::Uses`）。只用可复用层，不认识 tower。
//!
//! 规则（这个小游戏自己的）：
//!
//! - 两人各 20 血、攻 3。轮流出一张牌：斩（造成攻 × 1 的伤害，背水时 × 2）、点火（对方加 2 层
//!   灼烧，上限 5，溢出的每层直接掉 1 血）、引爆（消耗对方全部灼烧，每层 3 伤害）。
//! - 出牌以后对方可以响应一次“反击”（每场一次）：对出牌的人造成 2 伤害。反击也能被反击。
//! - 自动反应：挨打时身上有灼烧，按层数再掉血（不算挨打，不再引出）。
//! - 档位：血不超过上限的一半是“背水”（档 0），以上正常（档 1）。进背水时（查档报跨档）
//!   回 2 血，每场一次。
//! - 血到 0 输。

use engine::data::grammar::amount::Amount;
use engine::data::grammar::{Condition, Counted, Kind, Reading, Vocab};
use engine::kernel::ratio::Ratio;
use engine::kernel::rng::Rng;
use engine::rules::amount::{self, Source};
use engine::rules::band::{self, At, Bands, Crossed, Line, Scale};
use engine::rules::bus::{Cascade, Counts, Settle};
use engine::rules::cond::{self, World};
use engine::rules::contest::{Limit, Links, Resolve, Stack};
use engine::rules::react::Uses;
use engine::rules::tags::{Bag, TagRules};
use serde::{Deserialize, Serialize};

// ---- 词汇 -------------------------------------------------------------------

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
struct Duel;

#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Qty {
    Hp,
    HpMax,
    Atk,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Happened {
    Hit,
    Crossed,
}

impl Kind for Happened {
    const ALL: &'static [Happened] = &[Happened::Hit, Happened::Crossed];
    type Slots = [u16; 4];
    const SLOTS: [u16; 4] = [0; 4];
    fn index(self) -> usize {
        self as usize
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Tag {
    Burn,
    Desperate,
}

impl Vocab for Duel {
    type Qty = Qty;
    type Kind = Happened;
    type Whom = ();
    type Tag = Tag;
    type Filter = ();
    type Scope = ();
    const STACKS: Option<Qty> = None;
    fn read_problems(_: &Reading<Duel>, _: (), _: &mut Vec<String>) {}
    fn count_problems(_: &Counted<Duel>, _: (), _: &mut Vec<String>) {}
    fn filter_problems(_: &(), _: (), _: &mut Vec<String>) {}
    fn filter_tag(_: &()) -> Option<Tag> {
        None
    }
}

struct Rules;

impl TagRules for Rules {
    fn cap(&self, t: u32) -> i32 {
        if t == Tag::Burn as u32 {
            5
        } else {
            1
        }
    }
}

/// 背水的线：血不超过上限的一半（线上的值算下一档）。
fn scale() -> Scale {
    Scale {
        lines: vec![Line {
            at: At::Part(Ratio(5_000)),
            incl: false,
            back: None,
        }],
    }
}

const BAND_TAGS: [Option<u32>; 2] = [Some(Tag::Desperate as u32), None];

/// 牌和数量都写成数据（门④的固定写法）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Card {
    Strike,
    Ignite,
    Detonate,
    Counter,
}

fn strike(desperate: bool) -> Amount<Duel> {
    let x = if desperate { "2" } else { "1" };
    serde_json::from_str(&format!(r#"{{"of": "atk", "x": "{x}"}}"#)).unwrap()
}

fn detonate() -> Amount<Duel> {
    serde_json::from_str(r#"{"drain": "burn", "each": 3}"#).unwrap()
}

fn scorch() -> Amount<Duel> {
    serde_json::from_str(r#"{"per": "burn", "each": 1}"#).unwrap()
}

/// 进背水的反应只在血真不超过一半时成立（条件式：和另一个量的几成比）。
fn rally_if() -> Condition<Duel> {
    serde_json::from_str(r#"{"read": "hp", "at_most": {"of": "hp_max", "x": "0.5"}}"#).unwrap()
}

// ---- 局面 -------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
struct Fighter {
    hp: i64,
    max: i64,
    atk: i64,
    bag: Bag,
    band: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Ev {
    kind: Happened,
    on: usize,
    from: u8,
    to: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Link {
    by: usize,
    card: Card,
}

struct Game {
    f: [Fighter; 2],
    rng: Rng,
    bands: Bands<usize>,
    cascade: Cascade<Ev>,
    counters: Limit<usize>,
    /// 进背水回血：每人每场一次（行 0、账本 0）。
    uses: Uses<usize, u8, u8>,
    counts: Counts<Happened>,
    log: Vec<String>,
    /// 读条件时看谁。
    me: usize,
}

impl Game {
    fn new(seed: u64) -> Game {
        let one = Fighter {
            hp: 20,
            max: 20,
            atk: 3,
            bag: Bag::new(),
            band: 1,
        };
        Game {
            f: [one.clone(), one],
            rng: Rng::new(seed),
            bands: Bands::new(),
            cascade: Cascade::new(3),
            counters: Limit::new(1),
            uses: Uses::default(),
            counts: Counts::new(),
            log: Vec::new(),
            me: 0,
        }
    }

    fn over(&self) -> bool {
        self.f.iter().any(|f| f.hp == 0)
    }

    /// 唯一的写血入口：改数、夹取、判档、换标签、记一笔。不发事件。
    fn hurt(&mut self, who: usize, n: i64) {
        let f = &mut self.f[who];
        f.hp = (f.hp - n).clamp(0, f.max);
        let was = f.band;
        let now = scale().band(f.hp, f.max, was);
        if self.bands.wrote(who, was, now) {
            band::swap(&mut f.bag, &Rules, &BAND_TAGS, was, now);
        }
        f.band = now;
    }

    /// 打一下：掉血，再发一件“挨打”。
    fn hit(&mut self, who: usize, n: i64, c: &mut Cascade<Ev>) {
        self.hurt(who, n);
        self.log.push(format!("p{who} -{n} hp {}", self.f[who].hp));
        c.emit(Ev {
            kind: Happened::Hit,
            on: who,
            from: 0,
            to: 0,
        });
    }

    fn play(&mut self, l: Link) {
        let foe = 1 - l.by;
        let mut c = std::mem::replace(&mut self.cascade, Cascade::new(0));
        match l.card {
            Card::Strike => {
                let a = strike(self.f[l.by].bag.has(Tag::Desperate as u32));
                let n = amount::value(&a, &mut At_(self, l.by));
                self.hit(foe, n, &mut c);
            }
            Card::Ignite => {
                let over = self.f[foe].bag.add(&Rules, Tag::Burn as u32, 2).over;
                self.log.push(format!(
                    "p{foe} burn {}",
                    self.f[foe].bag.n(Tag::Burn as u32)
                ));
                if over > 0 {
                    self.hurt(foe, over as i64);
                }
            }
            Card::Detonate => {
                let n = amount::value(&detonate(), &mut At_(self, foe));
                if n > 0 {
                    self.hit(foe, n, &mut c);
                }
            }
            Card::Counter => self.hit(foe, 2, &mut c),
        }
        c.drain_settled(self);
        self.cascade = c;
        // 结算完一环：查过档了，标签和档对得上。
        assert!(!self.bands.pending());
        for f in &self.f {
            assert_eq!(f.band, scale().band(f.hp, f.max, f.band));
            assert_eq!(f.bag.has(Tag::Desperate as u32), f.band == 0);
        }
    }
}

/// 从某个人身上读数量。
struct At_<'g>(&'g mut Game, usize);

impl Source<Duel> for At_<'_> {
    fn qty(&self, q: Qty) -> i64 {
        let f = &self.0.f[self.1];
        match q {
            Qty::Hp => f.hp,
            Qty::HpMax => f.max,
            Qty::Atk => f.atk,
        }
    }
    fn stacks(&self, t: Tag) -> i64 {
        self.0.f[self.1].bag.n(t as u32) as i64
    }
    fn drain(&mut self, t: Tag) -> i64 {
        self.0.f[self.1].bag.drain(t as u32) as i64
    }
}

impl World<Duel> for Game {
    fn read(&self, r: &Reading<Duel>) -> Option<i64> {
        let f = &self.f[self.me];
        Some(match r.q {
            Qty::Hp => f.hp,
            Qty::HpMax => f.max,
            Qty::Atk => f.atk,
        })
    }
    fn counts(&self) -> &Counts<Happened> {
        &self.counts
    }
}

impl Settle<Ev> for Game {
    fn handle(&mut self, c: &mut Cascade<Ev>, e: Ev) {
        match e.kind {
            Happened::Hit => {
                // 挨打时身上有灼烧：按层数掉血，不算挨打。
                let n = amount::value(&scorch(), &mut At_(self, e.on));
                if n > 0 {
                    self.hurt(e.on, n);
                    self.log.push(format!("p{} scorched -{n}", e.on));
                }
            }
            Happened::Crossed => {
                self.me = e.on;
                if e.to == 0 && cond::holds(self, &rally_if()) && self.uses.count(e.on, 0, 0) == 0 {
                    self.uses.note(e.on, 0, 0);
                    self.hurt(e.on, -2);
                    self.log.push(format!("p{} rallies", e.on));
                }
                let _ = c;
            }
        }
    }

    fn settle(&mut self, c: &mut Cascade<Ev>) {
        let mut out: Vec<Crossed<usize>> = Vec::new();
        self.bands.settle(|x| out.push(x));
        for x in out {
            self.log
                .push(format!("p{} band {} -> {}", x.key, x.from, x.to));
            c.emit(Ev {
                kind: Happened::Crossed,
                on: x.key,
                from: x.from,
                to: x.to,
            });
        }
    }
}

impl Links<Link> for Game {
    fn sides(&self) -> usize {
        2
    }
    fn respond(&mut self, side: usize, chain: &[Link]) -> Option<Link> {
        let last = chain.last()?;
        if last.by == side || self.over() || self.rng.below(3) != 0 {
            return None;
        }
        self.counters.take(side).then_some(Link {
            by: side,
            card: Card::Counter,
        })
    }
    fn resolve(&mut self, l: Link) {
        if self.over() {
            return;
        }
        self.log.push(format!("p{} {:?}", l.by, l.card));
        self.play(l);
    }
}

fn duel(seed: u64) -> Game {
    let mut g = Game::new(seed);
    let mut turn = 0;
    while !g.over() && turn < 60 {
        let by = turn % 2;
        let card = [Card::Strike, Card::Ignite, Card::Detonate][g.rng.below(3) as usize];
        let mut s = Stack::new(Resolve::LastFirst);
        s.push(Link { by, card });
        s.run(&mut g, 1 - by);
        turn += 1;
    }
    g
}

#[test]
fn a_duel_replays_the_same() {
    for seed in 0..50 {
        assert_eq!(duel(seed).log, duel(seed).log);
    }
}

#[test]
fn desperation_comes_once_per_crossing_and_rallies_once() {
    let mut rallied = 0;
    for seed in 0..200 {
        let g = duel(seed);
        for p in 0..2 {
            let r = g
                .log
                .iter()
                .filter(|l| *l == &format!("p{p} rallies"))
                .count();
            assert!(r <= 1, "{:#?}", g.log);
            rallied += r;
            // 每次报跨档前后两档不同；进背水和出背水交替。
            let mut band = 1;
            for l in g
                .log
                .iter()
                .filter(|l| l.starts_with(&format!("p{p} band")))
            {
                let from: u8 = l[8..9].parse().unwrap();
                let to: u8 = l[13..14].parse().unwrap();
                assert_eq!(from, band, "{l}");
                assert_ne!(from, to);
                band = to;
            }
        }
    }
    assert!(rallied > 0, "someone rallies in 200 duels");
}

/// 一下打过一半又被回血拉回来：这件事里过去又回来，不报。
#[test]
fn a_crossing_undone_in_the_same_event_is_not_reported() {
    let mut g = Game::new(1);
    g.f[0].hp = 12;
    g.hurt(0, 4); // 8：背水
    assert!(
        g.f[0].bag.has(Tag::Desperate as u32),
        "the tag follows at once"
    );
    g.hurt(0, -4); // 12：回来
    let mut c = Cascade::new(3);
    c.drain_settled(&mut g);
    assert!(!g.log.iter().any(|l| l.contains("band")), "{:#?}", g.log);
}

/// 数量写法：每层多少不消耗；消耗全部层数以后是 0，数量是原层数 × 每层。
#[test]
fn per_stack_reads_and_drain_empties() {
    let mut rng = Rng::new(3);
    for _ in 0..200 {
        let mut g = Game::new(0);
        let n = rng.range(0, 9);
        g.f[1].bag.add(&Rules, Tag::Burn as u32, n);
        let had = g.f[1].bag.n(Tag::Burn as u32) as i64;
        assert_eq!(amount::value(&scorch(), &mut At_(&mut g, 1)), had);
        assert_eq!(g.f[1].bag.n(Tag::Burn as u32) as i64, had);
        assert_eq!(amount::value(&detonate(), &mut At_(&mut g, 1)), had * 3);
        assert_eq!(g.f[1].bag.n(Tag::Burn as u32), 0);
        assert_eq!(amount::value(&strike(true), &mut At_(&mut g, 0)), 6);
    }
}
