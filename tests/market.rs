//! 小集市（#296）：不打仗的回合制小游戏，再加上一场和它联动的架。只用可复用层（`tests/layers.rs`
//! 的 `small_games_use_only_the_reusable_layers` 拦），用来验收 `rules::turns` 不只是给战斗用的，
//! 而且几种回合制能混在同一条时间线上、互相影响。
//!
//! 出价：一个卖主一批货，几个商人轮流出价，每轮各一点行动点，一次加一档；卖主心里有个底价，
//! 低于底价的出价被拒。被拒的商人下一次轮到时可以接着加价，也可以动手（脾气差的会动手）。
//!
//! 打架：动手的商人和卖主另走一套回合（打架的回合），商人身边的狗挂在主人身上，紧跟着主人咬
//! （`Turns::attached`）。卖主挨打掉血，还手打人；被打倒的商人退出集市。
//!
//! 联动：卖主的底价随血量往下走（底价 × 剩下的血 ÷ 满血）。不管是出价还是挨打之后，卖主都看一眼
//! “当前最高价 ≥ 现在的底价”，够了就接受这个出价，成交。成交的是最高价的那个人，不一定是动手的
//! 那个。成交以后出价和打架两局都了结。两局各走各的节奏：打架每个时刻一回合，出价每隔几个时刻
//! 才一轮（`every`），节奏不同，结局也不同。
//!
//! 谈判：商人带谈判技巧（技能类似物）。主动的轮到自己时花行动点用（奉承、威吓），被动的在别人
//! 出价被拒时花被动点起反应（激将）；同一个技能对不同性格的人结果不同（虚荣的吃奉承、精明的
//! 看穿，胆小的怕威吓、骄傲的被惹恼），写在一张反应表里，读法是 `rules::react`。

use engine::data::grammar::meet::Meet;
use engine::rules::contest::Points;
use engine::rules::react::{self, Count};
use engine::rules::tags::{Bag, TagRules};
use engine::rules::turns;
use engine::rules::turns::{Beat, Decide, Flow, Question, Session, Turns};
use engine::rules::turns::{Preset, Replay};
use engine::rules::uses::Uses;
use serde::Deserialize;

/// 一个商人。
#[derive(Clone, Debug)]
struct Merchant {
    coins: i32,
    hp: i32,
    atk: i32,
    /// 身边的狗咬一口掉多少血；没有狗是 0。
    dog: i32,
    /// 被拒以后会不会动手。
    temper: bool,
    /// 行动点（两局共用，`rules::contest`）。
    ap: Points,
    dog_ap: Points,
    /// 出价被拒过。
    rejected: bool,
    /// 正在打架（不出价）。
    brawling: bool,
    /// 退出了集市（钱不够了、不出了、或者被打倒了）。
    out: bool,
    /// 性格标签（规则层的标签袋 `rules::tags`）。
    tags: Bag,
    /// 谈判技能（技能类似物）：主动的轮到自己时花行动点用，被动的在别人出价时花被动点用。
    skills: Bag,
    /// 被动点：每个出价轮补满一点。
    pp: Points,
    /// 用过的主动技能（一局各一次）。
    used: Uses<Tag>,
}

fn merchant(coins: i32, hp: i32, atk: i32, dog: i32, temper: bool) -> Merchant {
    Merchant {
        coins,
        hp,
        atk,
        dog,
        temper,
        ap: one(),
        dog_ap: one(),
        rejected: false,
        brawling: false,
        out: false,
        tags: Bag::new(),
        skills: Bag::new(),
        pp: one(),
        used: Uses::default(),
    }
}

/// 一轮一点（开局是空的，每轮开头补满）。
fn one() -> Points {
    Points { now: 0, max: 1 }
}

/// 带性格标签和谈判技能的商人（不打架）。
fn trader(coins: i32, tags: &[Tag], skills: &[Tag]) -> Merchant {
    Merchant {
        tags: bag(tags),
        skills: bag(skills),
        ..merchant(coins, 50, 3, 0, false)
    }
}

/// 局面：出价和打架读写的是同一份。
#[derive(Clone, Debug)]
struct Market {
    /// 满血时的底价。
    reserve: i32,
    /// 一次加价加多少。
    step: i32,
    hp: i32,
    max_hp: i32,
    seller_atk: i32,
    seller_ap: Points,
    merchants: Vec<Merchant>,
    /// 当前最高价：谁、多少。
    best: Option<(usize, i32)>,
    /// 成交：谁、多少、成交时卖主还剩多少血。
    deal: Option<(usize, i32, i32)>,
    /// 现在是第几个时刻（记进日志）。
    tick: u32,
    log: Vec<String>,
    /// 选择者停在这一问上。
    paused: Option<BidAsk>,
    /// 卖主的性格标签。
    seller_tags: Bag,
    /// 谈判改过的底价倍数（万分比，起点一万）。
    floor_bp: i32,
    /// 卖主不肯卖给的人（被威吓惹恼了）。
    spurned: Vec<usize>,
    /// 谈判的反应表。
    table: Vec<Row>,
}

impl Market {
    fn new(reserve: i32, merchants: Vec<Merchant>) -> Self {
        Market {
            reserve,
            step: 10,
            hp: 100,
            max_hp: 100,
            seller_atk: 8,
            seller_ap: one(),
            merchants,
            best: None,
            deal: None,
            tick: 0,
            log: Vec::new(),
            paused: None,
            seller_tags: Bag::new(),
            floor_bp: 10_000,
            spurned: Vec::new(),
            table: serde_json::from_str(TABLE).unwrap(),
        }
    }

    /// 现在的底价：随血量往下走。
    fn floor(&self) -> i32 {
        self.reserve * self.hp.max(0) / self.max_hp * self.floor_bp / 10_000
    }

    /// 反应表里成立的行：`who` 带着技能 `skill`，对着 `other`（卖主是 `None`）。读法是规则层的
    /// `rules::react`，两边带什么的写法和界城的反应表一样（`Meet`）。
    fn hits(&self, skill: Tag, other: Option<usize>) -> Vec<usize> {
        let theirs = |t: Tag| match other {
            None => self.seller_tags.has(t as u32),
            Some(o) => self.merchants[o].tags.has(t as u32),
        };
        let s = react::scene(
            || 0..self.table.len(),
            |_, _| true,
            |_: u8| std::iter::once(1u8),
            |r: usize, _, _| self.table[r].meet.met(&[skill], theirs),
        );
        react::read(&s, 0, Count::Every).map(|h| h.row).collect()
    }

    /// 主动技能：`who` 对卖主用 `skill`。
    fn persuade(&mut self, who: usize, skill: Tag) {
        self.merchants[who].used.take(1, skill);
        let rows = self.hits(skill, None);
        self.note(format!("m{who} uses {skill:?}"));
        for r in rows {
            let (bp, spurn) = (self.table[r].floor_bp, self.table[r].spurn);
            if bp != 0 {
                self.floor_bp = self.floor_bp * (10_000 + bp) / 10_000;
                let floor = self.floor();
                self.note(format!(
                    "  the seller's floor moves {bp:+} bp (floor {floor})"
                ));
            }
            if spurn {
                self.spurned.push(who);
                self.note(format!("  the seller will not sell to m{who}"));
            }
        }
    }

    /// 出价：记下最高价，卖主看一眼；被拒了，带被动技能的人按反应表对出价的人起反应（被动点
    /// 用完就不再起，所以不会无穷连锁）。
    fn raise(&mut self, who: usize, p: i32) {
        self.best = Some((who, p));
        self.note(format!("m{who} bids {p}"));
        self.react();
        if self.deal.is_some() {
            return;
        }
        self.merchants[who].rejected = true;
        let floor = self.floor();
        self.note(format!("seller turns m{who} down (floor {floor})"));
        for g in 0..self.merchants.len() {
            if g == who || self.merchants[g].out || !self.merchants[g].pp.left() {
                continue;
            }
            for skill in self.merchants[g].skills.clone().keys().map(Tag::of) {
                let rows = self.hits(skill, Some(who));
                if !rows.iter().any(|&r| self.table[r].raise) || !self.merchants[g].pp.left() {
                    continue;
                }
                self.merchants[g].pp.spend(1);
                self.note(format!("m{g} {skill:?}s m{who}"));
                let next = p + self.step;
                if self.merchants[who].coins >= next {
                    self.raise(who, next);
                }
                return;
            }
        }
    }

    fn note(&mut self, s: String) {
        self.log.push(format!("t{} {s}", self.tick));
    }

    /// 卖主看一眼最高价够不够现在的底价，够了就成交。出价和挨打之后都看（两局联动的地方）。
    fn react(&mut self) {
        if self.deal.is_some() {
            return;
        }
        let Some((who, price)) = self.best else {
            return;
        };
        if price >= self.floor() && !self.spurned.contains(&who) {
            self.deal = Some((who, price, self.hp));
            self.merchants[who].coins -= price;
            let floor = self.floor();
            self.note(format!("seller takes {price} from m{who} (floor {floor})"));
        }
    }

    fn brawlers(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.merchants.len()).filter(|&i| self.merchants[i].brawling)
    }
}

// ---- 谈判：技能类似物和性格标签 ------------------------------------------------
//
// 和界城的战斗一样，技能带一个标签，两边的标签碰上会怎样只写在反应表里（`Meet` 的写法，读法是
// `rules::react`）。主动技能轮到自己时花行动点用（奉承、威吓），被动技能在别人出价被拒时花
// 被动点起反应（激将）。同一个技能对不同性格的人，结果不同。

/// 标签：性格（卖主和商人身上的）和技能带的。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
enum Tag {
    Vain,
    Shrewd,
    Timid,
    Proud,
    Rash,
    Calm,
    /// 奉承（主动）。
    Praise,
    /// 威吓（主动）。
    Threat,
    /// 激将（被动：有人出价被拒时，撩拨他再加一档）。
    Goad,
}

impl Tag {
    const ALL: [Tag; 9] = [
        Tag::Vain,
        Tag::Shrewd,
        Tag::Timid,
        Tag::Proud,
        Tag::Rash,
        Tag::Calm,
        Tag::Praise,
        Tag::Threat,
        Tag::Goad,
    ];
    fn of(k: u32) -> Tag {
        Tag::ALL[k as usize]
    }
}

/// 标签的规矩：都只论有没有；急躁和沉着、胆小和骄傲各是一个互斥组（同一个人只能带一个）。
struct Rules;

impl TagRules for Rules {
    fn cap(&self, _: u32) -> i32 {
        1
    }
    fn group(&self, t: u32) -> Option<u32> {
        match Tag::of(t) {
            Tag::Rash | Tag::Calm => Some(0),
            Tag::Timid | Tag::Proud => Some(1),
            _ => None,
        }
    }
}

fn bag(tags: &[Tag]) -> Bag {
    let mut b = Bag::new();
    for &t in tags {
        b.add(&Rules, t as u32, 1);
    }
    b
}

/// 主动技能。
const ACTIVE: [Tag; 2] = [Tag::Praise, Tag::Threat];

/// 反应表的一行：两边碰上了，底价改几成（万分比）、卖主从此不卖给他、被撩拨的人再加一档。
#[derive(Clone, Debug, Deserialize)]
struct Row {
    meet: Meet<Tag>,
    #[serde(default)]
    floor_bp: i32,
    #[serde(default)]
    spurn: bool,
    #[serde(default)]
    raise: bool,
}

const TABLE: &str = r#"[
    {"meet": ["praise", "vain"], "floor_bp": -2500},
    {"meet": ["praise", "shrewd"], "floor_bp": 1000},
    {"meet": ["threat", "timid"], "floor_bp": -3000},
    {"meet": ["threat", "proud"], "floor_bp": 2000, "spurn": true},
    {"meet": ["goad", "rash"], "raise": true}
]"#;

// ---- 出价 ------------------------------------------------------------------

/// 出价这一局里轮到一个商人时能做的事。
#[derive(Clone, Debug, PartialEq, Eq)]
enum Bid {
    Raise(i32),
    /// 用一个主动谈判技能。
    Skill(Tag),
    Fight,
    Pass,
}

/// 一问：谁、优先表会怎么选、能选什么。
#[derive(Clone, Debug, PartialEq, Eq)]
struct BidAsk {
    who: usize,
    preset: Bid,
    options: Vec<Bid>,
}

impl Question for BidAsk {
    type Pick = Bid;
    fn preset(&self) -> Bid {
        self.preset.clone()
    }
}

struct Bidding<'m, 'd> {
    m: &'m mut Market,
    decide: &'d mut dyn Decide<BidAsk>,
}

impl Bidding<'_, '_> {
    fn ask(&self, who: usize) -> BidAsk {
        let me = &self.m.merchants[who];
        let next = self.m.best.map_or(self.m.step, |(_, p)| p + self.m.step);
        let mut options = Vec::new();
        if me.coins >= next {
            options.push(Bid::Raise(next));
        }
        let skills: Vec<Bid> = me
            .skills
            .keys()
            .map(Tag::of)
            .filter(|s| ACTIVE.contains(s) && me.used.under(Some(1), *s))
            .map(Bid::Skill)
            .collect();
        options.extend(skills.iter().cloned());
        if me.rejected {
            options.push(Bid::Fight);
        }
        options.push(Bid::Pass);
        // 优先表：脾气差的被拒就动手；手上有没用过的主动技能先用；再出价；出不起就走。
        let preset = if me.rejected && me.temper {
            Bid::Fight
        } else if let Some(s) = skills.first() {
            s.clone()
        } else if me.coins >= next {
            Bid::Raise(next)
        } else {
            Bid::Pass
        };
        BidAsk {
            who,
            preset,
            options,
        }
    }
}

impl Turns for Bidding<'_, '_> {
    type Who = usize;
    /// 出价这一局怎么了结：成交了。
    type End = ();

    fn segments(&self) -> usize {
        1
    }

    fn rounds(&self) -> u32 {
        12
    }

    fn open_segment(&mut self, _: usize) {
        self.m.note("bidding opens".into());
    }

    fn open_round(&mut self, _: usize, round: u32) {
        for x in &mut self.m.merchants {
            x.ap.fill();
            x.pp.fill();
        }
        self.m.note(format!("bid round {round}"));
    }

    fn settled(&self) -> Option<()> {
        self.m.deal.map(|_| ())
    }

    fn order(&mut self) -> Vec<usize> {
        // 钱多的先出价，一样多按先来后到。
        let mut v: Vec<usize> = (0..self.m.merchants.len())
            .filter(|&i| !self.m.merchants[i].out)
            .collect();
        v.sort_by(|&a, &b| {
            self.m.merchants[b]
                .coins
                .cmp(&self.m.merchants[a].coins)
                .then(a.cmp(&b))
        });
        v
    }

    fn attached(&self, _: usize) -> Vec<usize> {
        Vec::new()
    }

    fn may_go(&self, _: usize) -> bool {
        true
    }

    fn turn(&mut self, who: usize, _: Option<usize>) -> Flow {
        let me = &self.m.merchants[who];
        if me.out || me.brawling || !me.ap.left() {
            return Flow::Go;
        }
        let ask = self.ask(who);
        let Some(pick) = self.decide.decide(&ask) else {
            self.m.paused = Some(ask);
            return Flow::Halt;
        };
        let pick = if ask.options.contains(&pick) {
            pick
        } else {
            ask.preset.clone()
        };
        self.m.merchants[who].ap.spend(1);
        match pick {
            Bid::Raise(p) => self.m.raise(who, p),
            Bid::Skill(s) => self.m.persuade(who, s),
            Bid::Fight => {
                self.m.merchants[who].brawling = true;
                self.m.note(format!("m{who} starts a fight"));
            }
            Bid::Pass => {
                self.m.merchants[who].out = true;
                self.m.note(format!("m{who} walks away"));
            }
        }
        Flow::Go
    }

    fn close_round(&mut self, _: usize, _: u32) {}

    fn close_segment(&mut self, _: usize, end: Option<()>) -> Flow {
        if end.is_none() {
            self.m.note("bidding closes without a sale".into());
        }
        Flow::Go
    }
}

// ---- 打架 ------------------------------------------------------------------

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Fighter {
    Seller,
    Merchant(usize),
    /// 挂在商人身上的狗。
    Dog(usize),
}

/// 打架这一局怎么了结。
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Brawled {
    /// 成交了（出价那边，或者卖主挨了打以后接受了）。
    Sold,
    /// 动手的都被打倒了。
    Repelled,
}

struct Brawl<'m>(&'m mut Market);

impl Turns for Brawl<'_> {
    type Who = Fighter;
    type End = Brawled;

    fn segments(&self) -> usize {
        1
    }

    fn rounds(&self) -> u32 {
        30
    }

    fn open_segment(&mut self, _: usize) {
        self.0.note("a fight breaks out".into());
    }

    fn open_round(&mut self, _: usize, _: u32) {
        let m = &mut *self.0;
        m.seller_ap.fill();
        for x in &mut m.merchants {
            x.ap.fill();
            x.dog_ap.fill();
        }
    }

    fn settled(&self) -> Option<Brawled> {
        if self.0.deal.is_some() {
            Some(Brawled::Sold)
        } else if self.0.brawlers().next().is_none() {
            Some(Brawled::Repelled)
        } else {
            None
        }
    }

    fn order(&mut self) -> Vec<Fighter> {
        let mut v: Vec<Fighter> = self.0.brawlers().map(Fighter::Merchant).collect();
        v.push(Fighter::Seller);
        v
    }

    fn attached(&self, host: Fighter) -> Vec<Fighter> {
        match host {
            Fighter::Merchant(i) if self.0.merchants[i].dog > 0 => vec![Fighter::Dog(i)],
            _ => Vec::new(),
        }
    }

    fn may_go(&self, who: Fighter) -> bool {
        match who {
            Fighter::Dog(i) => self.0.merchants[i].brawling,
            _ => true,
        }
    }

    fn turn(&mut self, who: Fighter, _: Option<Fighter>) -> Flow {
        let m = &mut *self.0;
        match who {
            Fighter::Merchant(i) | Fighter::Dog(i) => {
                let dog = matches!(who, Fighter::Dog(_));
                let x = &mut m.merchants[i];
                let (ap, hit) = if dog {
                    (&mut x.dog_ap, x.dog)
                } else {
                    (&mut x.ap, x.atk)
                };
                if !ap.left() || !x.brawling {
                    return Flow::Go;
                }
                ap.spend(1);
                m.hp -= hit;
                let who = if dog {
                    format!("m{i}'s dog")
                } else {
                    format!("m{i}")
                };
                let hp = m.hp;
                m.note(format!("{who} hits the seller for {hit} (hp {hp})"));
                m.react();
            }
            Fighter::Seller => {
                if !m.seller_ap.left() {
                    return Flow::Go;
                }
                m.seller_ap.spend(1);
                // 还手打血最多的那个动手的人。
                let Some(t) = m.brawlers().max_by_key(|&i| (m.merchants[i].hp, i)) else {
                    return Flow::Go;
                };
                m.merchants[t].hp -= m.seller_atk;
                let (atk, hp) = (m.seller_atk, m.merchants[t].hp);
                m.note(format!("seller hits m{t} for {atk} (hp {hp})"));
                if hp <= 0 {
                    m.merchants[t].brawling = false;
                    m.merchants[t].out = true;
                    m.note(format!("m{t} is knocked out"));
                }
            }
        }
        Flow::Go
    }

    fn close_round(&mut self, _: usize, _: u32) {}

    fn close_segment(&mut self, _: usize, end: Option<Brawled>) -> Flow {
        self.0.note(format!("the fight ends: {end:?}"));
        Flow::Go
    }
}

// ---- 时间线 ----------------------------------------------------------------

/// 推一局到这一轮收尾（或者它走完、停下）。
fn one_round<T: Turns>(s: &mut Session<T::Who, T::End>, game: &mut T) -> Beat<T::Who> {
    loop {
        match s.next(game) {
            b @ (Beat::RoundOver | Beat::Done | Beat::Halted) => return b,
            _ => {}
        }
    }
}

/// 同一条时间线：每个时刻打架走一回合（有人在打的话），每隔 `every` 个时刻出价走一轮。选择者停下
/// 时交回那一问。
fn play(m: &mut Market, every: u32, decide: &mut dyn Decide<BidAsk>) -> Result<(), BidAsk> {
    let mut bids: Session<usize, ()> = Session::new();
    let mut brawl: Option<Session<Fighter, Brawled>> = None;
    for tick in 0..120 {
        m.tick = tick;
        if brawl.as_ref().is_none_or(|s| s.over()) && m.brawlers().next().is_some() {
            brawl = Some(Session::new());
        }
        if let Some(s) = brawl.as_mut().filter(|s| !s.over()) {
            one_round(s, &mut Brawl(m));
        }
        if m.deal.is_some() {
            break;
        }
        if tick % every == 0 && !bids.over() {
            let beat = one_round(
                &mut bids,
                &mut Bidding {
                    m: &mut *m,
                    decide: &mut *decide,
                },
            );
            if beat == Beat::Halted {
                return Err(m.paused.take().expect("halted on a question"));
            }
        }
        let fighting = brawl.as_ref().is_some_and(|s| !s.over());
        if m.deal.is_some() || (bids.over() && !fighting) {
            break;
        }
    }
    Ok(())
}

/// 一个脾气差但钱少的商人带着狗，一个钱多脾气好的；卖主满血时底价 200，谁都出不起。
fn quarrel() -> Market {
    Market::new(
        200,
        vec![merchant(60, 70, 6, 4, true), merchant(90, 50, 3, 0, false)],
    )
}

fn auto(mut m: Market, every: u32) -> Market {
    play(&mut m, every, &mut Preset).unwrap();
    m
}

#[test]
fn a_fair_price_sells_without_a_fight() {
    let m = auto(
        Market::new(
            50,
            vec![
                merchant(100, 50, 5, 0, false),
                merchant(80, 50, 5, 0, false),
            ],
        ),
        1,
    );
    let (who, price, hp) = m.deal.expect("sold");
    assert_eq!(price, 50, "the first bid at the floor takes it");
    assert_eq!(hp, m.max_hp, "nobody was hurt");
    assert_eq!(m.merchants[who].coins + price, [100, 80][who]);
    // 两个都脾气好：被拒了接着加价，到底价就成交，没人动手。
    assert!(!m.log.iter().any(|l| l.contains("hits")), "{:#?}", m.log);
}

#[test]
fn the_hurt_seller_takes_the_best_bid_even_from_the_one_who_did_not_fight() {
    let m = auto(quarrel(), 2);
    let (who, price, hp) = m.deal.expect("sold");
    // 动手的是 m0，最高价是 m1 的：挨打改了出价那边的结局。
    assert!(
        m.log.iter().any(|l| l == "t0 m0 bids 10") || m.log.iter().any(|l| l.contains("m0 bids"))
    );
    assert!(
        m.log.iter().any(|l| l.contains("m0 starts a fight")),
        "{:#?}",
        m.log
    );
    assert_eq!(who, 1, "{:#?}", m.log);
    assert!(hp < m.max_hp && price < m.reserve, "{:#?}", m.log);
    assert!(
        price >= m.reserve * hp / m.max_hp,
        "sold at or above the floor of the moment"
    );
    assert_eq!(m.merchants[0].coins, 60, "the fighter paid nothing");
    // 狗跟着主人咬（挂着的跟着宿主），成交以后两局都了结。
    let dog = m
        .log
        .iter()
        .position(|l| l.contains("m0's dog hits"))
        .expect("the dog bit");
    assert!(
        m.log[dog - 1].contains("m0 hits the seller"),
        "the dog goes right after its master"
    );
    let sale = m
        .log
        .iter()
        .position(|l| l.contains("seller takes"))
        .unwrap();
    assert!(
        !m.log[sale + 1..]
            .iter()
            .any(|l| l.contains("hits") || l.contains("bids")),
        "nothing happens after the sale: {:#?}",
        &m.log[sale..]
    );
}

#[test]
fn the_rhythm_between_the_two_changes_the_story() {
    let quick = auto(quarrel(), 1);
    let slow = auto(quarrel(), 4);
    assert_eq!(
        quick.log,
        auto(quarrel(), 1).log,
        "the same rhythm, the same story"
    );
    assert_eq!(slow.log, auto(quarrel(), 4).log);
    // 出价快：卖主还剩 40 血时以 80 卖给 m1；出价慢：m1 只叫到 40，卖主挨到 20 血才肯卖。
    assert_eq!(quick.deal, Some((1, 80, 40)));
    assert_eq!(slow.deal, Some((1, 40, 20)));
    assert_ne!(
        quick.deal, slow.deal,
        "bidding slower against the same fight sells differently:\n{:#?}\n{:#?}",
        quick.log, slow.log
    );
}

#[test]
fn stepping_with_the_preset_matches_running_it_through() {
    for every in [1, 2, 4] {
        let whole = auto(quarrel(), every);
        let mut picks: Vec<Bid> = Vec::new();
        let stepped = loop {
            let mut m = quarrel();
            match play(&mut m, every, &mut Replay::new(&picks)) {
                Ok(()) => break m,
                Err(ask) => picks.push(ask.preset),
            }
        };
        assert!(!picks.is_empty());
        assert_eq!(stepped.log, whole.log, "every {every}");
        assert_eq!(stepped.deal, whole.deal);
    }
}

#[test]
fn a_player_who_keeps_bidding_instead_of_fighting_changes_both_games() {
    // 同一局，m0 每一问都不动手、只加价（出不起就退出）：没有架打，卖主满血，m1 出不到底价。
    struct Calm;
    impl Decide<BidAsk> for Calm {
        fn decide(&mut self, ask: &BidAsk) -> Option<Bid> {
            Some(
                ask.options
                    .iter()
                    .find(|o| **o != Bid::Fight)
                    .unwrap()
                    .clone(),
            )
        }
    }
    let mut m = quarrel();
    play(&mut m, 2, &mut Calm).unwrap();
    assert_eq!(m.deal, None, "{:#?}", m.log);
    assert!(!m.log.iter().any(|l| l.contains("fight")), "{:#?}", m.log);
    assert_eq!(m.hp, m.max_hp);
    // 而回合骨架本身一口气推到底和一步步推是同一件事。
    let mut whole = quarrel();
    let mut g = Bidding {
        m: &mut whole,
        decide: &mut Calm,
    };
    assert_eq!(turns::run(&mut g), Beat::Done);
}

// ---- 谈判 ------------------------------------------------------------------

/// 底价 120 的卖主（带 `seller` 这些性格），两个各有 100 钱的商人；不打架。
fn haggle(seller: &[Tag], m0: Merchant, m1: Merchant) -> Market {
    let mut m = Market::new(120, vec![m0, m1]);
    m.seller_tags = bag(seller);
    m
}

/// 性格放在规则层的标签袋里：急躁和沉着互斥，变急躁的人就不再沉着。
#[test]
fn temper_is_one_of_a_group() {
    let mut m = trader(100, &[Tag::Calm, Tag::Timid], &[]);
    let a = m.tags.add(&Rules, Tag::Rash as u32, 1);
    assert_eq!(a.out, Some((Tag::Calm as u32, 1)));
    assert!(m.tags.has(Tag::Rash as u32) && !m.tags.has(Tag::Calm as u32));
    assert!(m.tags.has(Tag::Timid as u32));
}

#[test]
fn flattery_works_on_the_vain_and_backfires_on_the_shrewd() {
    let plain = auto(haggle(&[], trader(100, &[], &[]), trader(100, &[], &[])), 1);
    assert_eq!(plain.deal, None, "nobody reaches 120: {:#?}", plain.log);
    // 虚荣的卖主被奉承，底价降两成半：120 → 90，叫到 90 就卖。
    let vain = auto(
        haggle(
            &[Tag::Vain],
            trader(100, &[], &[Tag::Praise]),
            trader(100, &[], &[]),
        ),
        1,
    );
    assert!(vain.log.iter().any(|l| l.contains("m0 uses Praise")));
    assert_eq!(vain.deal.map(|d| d.1), Some(90), "{:#?}", vain.log);
    // 精明的卖主看穿了，底价反而涨一成：132，卖不出去。
    let shrewd = auto(
        haggle(
            &[Tag::Shrewd],
            trader(100, &[], &[Tag::Praise]),
            trader(100, &[], &[]),
        ),
        1,
    );
    assert_eq!(shrewd.floor(), 132);
    assert_eq!(shrewd.deal, None, "{:#?}", shrewd.log);
}

#[test]
fn a_threat_scares_the_timid_and_turns_the_proud_against_you() {
    let timid = auto(
        haggle(
            &[Tag::Timid],
            trader(200, &[], &[Tag::Threat]),
            trader(150, &[], &[]),
        ),
        1,
    );
    // 胆小的卖主被威吓，底价降三成：84，叫到 90 就卖。
    assert_eq!(timid.deal.map(|d| d.1), Some(90), "{:#?}", timid.log);
    // 骄傲的卖主被惹恼：底价涨两成（144），而且不卖给威吓他的人，哪怕他出得够。一次加 25。
    let mut proud = haggle(
        &[Tag::Proud],
        trader(200, &[], &[Tag::Threat]),
        trader(180, &[], &[]),
    );
    proud.step = 25;
    let proud = auto(proud, 1);
    let (who, price, _) = proud.deal.expect("sold");
    assert_eq!(who, 1, "{:#?}", proud.log);
    assert!(price >= 144);
    assert!(
        proud
            .log
            .iter()
            .any(|l| l.starts_with("t") && l.contains("m0 bids") && {
                let p: i32 = l.rsplit(' ').next().unwrap().parse().unwrap();
                p >= 144
            }),
        "m0 bid enough and was still refused: {:#?}",
        proud.log
    );
}

#[test]
fn goading_works_on_the_rash_once_a_round() {
    // 卖主底价 300，谁也够不着；m0 会激将。m1 急躁，m2 冷静。
    let mut m = Market::new(
        300,
        vec![
            trader(100, &[], &[Tag::Goad]),
            trader(100, &[Tag::Rash], &[]),
            trader(100, &[Tag::Calm], &[]),
        ],
    );
    m.reserve = 300;
    let m = auto(m, 1);
    let goads: Vec<&String> = m.log.iter().filter(|l| l.contains("Goads")).collect();
    assert!(!goads.is_empty(), "{:#?}", m.log);
    assert!(
        goads.iter().all(|l| l.contains("Goads m1")),
        "only the rash one bites"
    );
    // 被动点一轮一点：每个出价轮最多撩拨一次，不会无穷连锁。
    let rounds = m.log.iter().filter(|l| l.contains("bid round")).count();
    assert!(goads.len() <= rounds);
    let per_round = m
        .log
        .split(|l| l.contains("bid round"))
        .map(|r| r.iter().filter(|l| l.contains("Goads")).count());
    assert!(per_round.into_iter().all(|n| n <= 1));
    // 被撩拨的急躁商人一轮叫两次价。
    let bids = |i: usize| {
        m.log
            .iter()
            .filter(|l| l.contains(&format!("m{i} bids")))
            .count()
    };
    assert!(bids(1) > bids(2), "{:#?}", m.log);
}

#[test]
fn stepping_through_a_haggle_matches_running_it_through() {
    let start = || {
        haggle(
            &[Tag::Proud],
            trader(200, &[], &[Tag::Threat]),
            trader(150, &[Tag::Rash], &[Tag::Goad]),
        )
    };
    let whole = auto(start(), 1);
    let mut picks: Vec<Bid> = Vec::new();
    let stepped = loop {
        let mut m = start();
        match play(&mut m, 1, &mut Replay::new(&picks)) {
            Ok(()) => break m,
            Err(ask) => picks.push(ask.preset),
        }
    };
    assert!(picks.contains(&Bid::Skill(Tag::Threat)));
    assert_eq!(stepped.log, whole.log);
}
