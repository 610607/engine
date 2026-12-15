//! 小游戏：一块菜地（docs/design-v2-decouple.md“R8 记录”，“验收：一个很小的第二个游戏”）。
//!
//! 和本游戏的玩法完全不同：没有战斗、路线、来潮，只有三种资源（种子、麦子、钱）、一块三格的菜地、
//! 一间农舍。农舍每隔半分钟看一眼：有种子、地没种满就种一棵；有熟的就收（收成随机）；每隔两分钟
//! 麦子够四捆就卖掉。苗每隔一分钟长一岁，两岁算熟。累计收满三回以后，每收一回退一颗种子；每卖
//! 一回进五块钱。
//!
//! 它**只用**本地化层、引擎层、数据层的通用部分（`data::grammar`）和规则层（`rules`），不碰
//! 游戏层（`mech`）、客户端和本游戏的内容文件（`tests/layers.rs` 的
//! `small_games_use_only_the_reusable_layers` 拦）。自己的内容是下面的 [`CONTENT`]；自己登记的
//! 量（[`Qty`]）、事件（[`Happened`]）、动词（[`Step`] 和 [`SPECS`]）、时机（[`When`]）。
//!
//! 用到的部件：时钟（`kernel::clock`，[`Timeline`] 实现）、存档信封（`kernel::save`，往返）、
//! 随机（`kernel::rng`，收成）、实体表和容器（`kernel::entity`，菜地是三个槽、院子是一袋；能不能
//! 放走 `rules::place`）、事件总线（`rules::bus`：订阅表、按顺序分发、事件计数）、条件式
//! （`data::grammar::cond` + `rules::cond`）、句式的壳（`data::grammar::sentence`）、量、动词（`rules::verb`）、定时句式
//! （`rules::sched`）。本地化层只在存档读不了时给报错的文字（`kernel::save` 用它）。

use engine::data::grammar::amount::Amount;
use engine::data::grammar::sentence::{Part, Sentence};
use engine::data::grammar::{
    Condition, Counted, Event, Footprint, Hears, Kind, Overlap, Reading, Touches, Verb, VerbSpec,
    Vocab,
};
use engine::kernel::big::Big;
use engine::kernel::clock::{self, Timeline};
use engine::kernel::entity::{Container, ContainerId, Entity, EntityId, Place, Shape, Store};
use engine::kernel::rng::Rng;
use engine::kernel::save::{self, Saved};
use engine::rules::amount::{self, Source};
use engine::rules::bus::{self, Counts, Hall, Subs};
use engine::rules::cond::{self, World};
use engine::rules::{place, sched, verb};
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

// ---------------------------------------------------------------------------
// 词汇：这个小游戏登记的量、事件、动词

/// 这个小游戏的词汇。
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
struct Farm;

/// 量。
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Qty {
    /// 一种资源的存量（`at`）。
    Res,
    /// 地里长着几棵。
    Growing,
    /// 地里熟了几棵。
    Ripe,
}

/// 事件种类。
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Happened {
    /// 时钟走到这一刻（数：这一刻）。“每隔多久”听它。
    Clock,
    Planted,
    Harvested,
    Sold,
}

impl Kind for Happened {
    const ALL: &'static [Happened] = &[
        Happened::Clock,
        Happened::Planted,
        Happened::Harvested,
        Happened::Sold,
    ];
    type Slots = [u16; 6];
    const SLOTS: [u16; 6] = [0; 6];
    fn index(self) -> usize {
        self as usize
    }
}

impl Vocab for Farm {
    type Qty = Qty;
    type Kind = Happened;
    type Whom = ();
    type Tag = ();
    /// 哪种资源（名字）。
    type At = String;
    type Filter = ();
    type Scope = ();
    const STACKS: Option<Qty> = None;

    fn read_problems(r: &Reading<Farm>, _: (), errs: &mut Vec<String>) {
        if (r.q == Qty::Res) != r.at.is_some() {
            errs.push(format!("{:?}: `at` goes with res and only with it", r.q));
        }
        if r.of.is_some() || r.tag.is_some() {
            errs.push(format!("{:?}: takes no of or tag", r.q));
        }
    }

    fn count_problems(c: &Counted<Farm>, _: (), errs: &mut Vec<String>) {
        if c.event == Happened::Clock {
            errs.push("the clock is not counted".into());
        }
    }

    fn filter_problems(_: &(), _: (), errs: &mut Vec<String>) {
        errs.push("nothing is at hand on a farm".into());
    }

    fn filter_tag(_: &()) -> Option<()> {
        None
    }
}

/// 一步。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "verb", rename_all = "snake_case", deny_unknown_fields)]
enum Step {
    /// 给一种资源加 `n`（数量的固定写法，`data::grammar::amount`）。
    Add { res: String, n: Amount<Farm> },
    /// 种一棵（花一颗种子，找第一个空槽）。
    Plant {},
    /// 自己长一岁。
    Grow {},
    /// 把熟了的都收了（每棵的收成随机）。
    Harvest {},
    /// 卖 `n` 捆麦子。
    Sell { n: i64 },
}

/// 动词登记表：下标就是 `Step::verb`。
const SPECS: [VerbSpec; 5] = [
    VerbSpec::general("add", true),
    VerbSpec::own("plant"),
    VerbSpec::own("grow"),
    VerbSpec::own("harvest"),
    VerbSpec::own("sell"),
];

impl Verb for Step {
    const SPECS: &'static [VerbSpec] = &SPECS;
    fn verb(&self) -> usize {
        match self {
            Step::Add { .. } => 0,
            Step::Plant {} => 1,
            Step::Grow {} => 2,
            Step::Harvest {} => 3,
            Step::Sell { .. } => 4,
        }
    }
}

/// 读写足迹（#215）：菜地的量就是条件式能读的那三样。
impl Overlap for Qty {}

impl Touches<Qty> for Step {
    fn touches(&self, fp: &mut Footprint<Qty>) {
        match self {
            Step::Add { .. } => {
                fp.read(Qty::Res).write(Qty::Res);
            }
            Step::Plant {} => {
                fp.read(Qty::Res).write(Qty::Res).write(Qty::Growing);
            }
            Step::Grow {} => {
                fp.read(Qty::Growing).write(Qty::Ripe);
            }
            Step::Harvest {} => {
                fp.read(Qty::Ripe)
                    .write(Qty::Ripe)
                    .write(Qty::Growing)
                    .write(Qty::Res);
            }
            Step::Sell { .. } => {
                fp.read(Qty::Res).write(Qty::Res);
            }
        }
    }
}

impl Touches<Qty> for Rule {
    fn touches(&self, fp: &mut Footprint<Qty>) {
        for q in self.conds.reads() {
            fp.read(q);
        }
        for s in &self.then {
            s.touches(fp);
        }
    }
}

/// 时机：每隔多久（听时钟），或者某种事件。
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(untagged)]
enum When {
    Every { every: i64 },
    On(Happened),
}

impl When {
    fn hears(self) -> Hears<Happened> {
        match self {
            When::Every { .. } => Hears::Event(Happened::Clock),
            When::On(k) => Hears::Event(k),
        }
    }
}

// ---------------------------------------------------------------------------
// 内容

/// 一条规则：什么时候、条件、做什么（`data::grammar::sentence` 的壳，不用“对谁”和“代价”）。
type Rule = Sentence<When, Condition<Farm>, (), Vec<Step>, ()>;

impl Part for When {}

/// 一种东西：能不能种进地里（接口块），带着哪些规则。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Def {
    id: String,
    #[serde(default)]
    plantable: bool,
    rules: Vec<Rule>,
    #[serde(skip)]
    subs: Subs<Happened>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Content {
    resources: Vec<String>,
    start: Vec<i64>,
    plots: u16,
    ripe_age: u32,
    harvest: (i32, i32),
    defs: Vec<Def>,
    #[serde(skip)]
    counted: Vec<bool>,
}

const CONTENT: &str = r#"{
  "resources": ["seed", "wheat", "coin"],
  "start": [3, 0, 0],
  "plots": 3,
  "ripe_age": 2,
  "harvest": [1, 3],
  "defs": [
    {"id": "farmhouse", "rules": [
      {"when": {"every": 30},
       "if": {"all": [{"read": "res", "at": "seed", "at_least": 1}, {"read": "growing", "below": 3}]},
       "do": [{"verb": "plant"}]},
      {"when": {"every": 30},
       "if": {"all": [{"read": "ripe", "at_least": 1}, {"read": "ripe", "at_least": {"of": "growing", "x": "0.3"}}]},
       "do": [{"verb": "harvest"}]},
      {"when": {"every": 120}, "if": {"read": "res", "at": "wheat", "at_least": 4},
       "do": [{"verb": "sell", "n": 4}]},
      {"when": "harvested", "if": {"count": "harvested", "at_least": 3},
       "do": [{"verb": "add", "res": "seed", "n": 1}]},
      {"when": "sold", "do": [{"verb": "add", "res": "coin", "n": {"event": "1.25"}}]}
    ]},
    {"id": "sprout", "plantable": true, "rules": [
      {"when": {"every": 60}, "do": [{"verb": "grow"}]}
    ]}
  ]
}"#;

fn parse(text: &str) -> Result<Content, String> {
    let mut c: Content = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let mut errs = Vec::new();
    c.counted = vec![false; Happened::ALL.len()];
    for d in &mut c.defs {
        d.subs = Subs::build(d.rules.iter().map(|r| r.when.hears()));
        for r in &d.rules {
            errs.extend(r.conds.problems(()));
            for k in r.conds.counts() {
                c.counted[k.index()] = true;
            }
            for s in &r.then {
                if let Step::Add { res, .. } = s {
                    if !c.resources.contains(res) {
                        errs.push(format!("no resource {res}"));
                    }
                }
            }
        }
    }
    if errs.is_empty() {
        Ok(c)
    } else {
        Err(errs.join("; "))
    }
}

fn content() -> &'static Content {
    static C: OnceLock<Content> = OnceLock::new();
    C.get_or_init(|| parse(CONTENT).expect("the farm's content"))
}

fn def(id: &str) -> usize {
    content().defs.iter().position(|d| d.id == id).unwrap()
}

fn res(id: &str) -> usize {
    content().resources.iter().position(|r| r == id).unwrap()
}

// ---------------------------------------------------------------------------
// 局面

/// 一个东西的状态：苗的岁数（农舍不用）。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Crop {
    age: u32,
}

/// 容器的用途。
const FIELD: u16 = 1;
const YARD: u16 = 2;

#[derive(Clone, Serialize, Deserialize)]
struct FarmState {
    time: i64,
    revision: u64,
    rng: Rng,
    stock: Vec<i64>,
    /// 一共进过多少（只加不减，挂机游戏的“累计收入”）：用大数（`kernel::big`），涨过定点上限也不坏。
    earned: Big,
    done: Counts<Happened>,
    things: Store<Crop>,
    next_id: u32,
    field: ContainerId,
    yard: ContainerId,
    /// 正在办的那件事带的数（数量写法 `{"event": …}` 读它）；不存档。
    #[serde(skip)]
    at_hand: i64,
}

impl Saved for FarmState {
    const FORMAT: &'static str = "farm-save";
    const VERSION: u32 = 1;
    fn revision(&self) -> u64 {
        self.revision
    }
    fn device(&self) -> &str {
        "test"
    }
    fn saved_at(&self) -> i64 {
        self.time
    }
}

/// 能不能放：地里只收能种的，院子只收不能种的；位置空不空由规则层看。
fn takes(_: &Store<Crop>, e: &Entity<Crop>, c: &Container) -> bool {
    let plantable = content()
        .defs
        .iter()
        .find(|d| d.id == e.def)
        .is_some_and(|d| d.plantable);
    match c.role {
        FIELD => plantable,
        YARD => !plantable,
        _ => false,
    }
}

fn fits(s: &Store<Crop>, id: EntityId, to: Place) -> bool {
    place::fits(s, id, to, takes)
}

impl FarmState {
    fn new(seed: u64) -> FarmState {
        let mut things = Store::default();
        let field = things.open(None, FIELD, Shape::Slots(content().plots));
        let yard = things.open(None, YARD, Shape::Bag);
        let mut s = FarmState {
            time: 0,
            revision: 0,
            rng: Rng::new(seed),
            stock: content().start.clone(),
            earned: Big::ZERO,
            done: Counts::new(),
            things,
            next_id: 1,
            field,
            yard,
            at_hand: 0,
        };
        let house = s.spawn("farmhouse");
        let to = Place {
            container: yard,
            slot: None,
        };
        assert!(place::place(&mut s.things, house, to, fits));
        s
    }

    fn spawn(&mut self, def: &str) -> EntityId {
        let id = EntityId(self.next_id);
        self.next_id += 1;
        self.things.insert(Entity::new(id, def, Crop::default()));
        id
    }

    fn crops(&self) -> impl Iterator<Item = &Entity<Crop>> + '_ {
        self.things
            .within(self.field)
            .filter_map(|(_, id)| self.things.get(id))
    }

    /// 地上放着的定义（规则层按定义找“每隔多久”）。
    fn placed_defs(&self) -> Vec<&'static str> {
        let ids: Vec<String> = content().defs.iter().map(|d| d.id.clone()).collect();
        place::placed(&self.things, &ids)
            .map(|id| content().defs[def(id)].id.as_str())
            .collect()
    }

    /// 这一刻在场的听众：放着的东西，按编号。
    fn crowd(&self) -> Crowd {
        Crowd {
            who: self
                .things
                .iter()
                .filter(|e| e.at.is_some())
                .map(|e| (e.id, def(&e.def)))
                .collect(),
        }
    }

    /// 发一个事件：记次数（有条件数它的话），在场的按顺序听，条件这一刻一起看，再逐条做。
    fn emit(&mut self, ev: Event<Farm, EntityId>) {
        let k = ev.kind;
        bus::count(&mut self.done, content().counted[k.index()], k);
        let crowd = self.crowd();
        let due: Vec<(EntityId, &'static Rule)> = bus::heard(
            &crowd,
            k,
            None,
            |_| true,
            |_, r: &'static Rule| {
                let on_time = match r.when {
                    When::Every { every } => sched::due(every, ev.n),
                    When::On(_) => true,
                };
                on_time && cond::holds(&*self, &r.conds)
            },
        )
        .map(|(u, r)| (crowd.who[u].0, r))
        .collect();
        let outer = std::mem::replace(&mut self.at_hand, ev.n);
        for (holder, r) in due {
            self.perform(holder, &r.then);
        }
        self.at_hand = outer;
    }

    fn perform(&mut self, holder: EntityId, steps: &[Step]) {
        verb::perform(steps, &RUN, |run: Run, o| run(self, holder, o));
    }
}

/// 一刻里的听众。
struct Crowd {
    who: Vec<(EntityId, usize)>,
}

impl Hall<'static, Happened> for Crowd {
    type Rule = Rule;
    fn size(&self) -> usize {
        self.who.len()
    }
    fn subs(&self, u: usize) -> &Subs<Happened> {
        &content().defs[self.who[u].1].subs
    }
    fn rules(&self, u: usize) -> &'static [Rule] {
        &content().defs[self.who[u].1].rules
    }
}

impl World<Farm> for FarmState {
    fn read(&self, r: &Reading<Farm>) -> Option<i64> {
        let ripe = content().ripe_age;
        Some(match r.q {
            Qty::Res => self.stock[res(r.at.as_deref()?)],
            Qty::Growing => self.crops().count() as i64,
            Qty::Ripe => self.crops().filter(|c| c.state.age >= ripe).count() as i64,
        })
    }

    fn counts(&self) -> &Counts<Happened> {
        &self.done
    }
}

// ---------------------------------------------------------------------------
// 动词的执行

type Run = fn(&mut FarmState, EntityId, &Step);

/// 执行表，下标和 [`SPECS`] 一样。
const RUN: [Option<Run>; 5] = [
    Some(add),
    Some(plant),
    Some(grow),
    Some(harvest),
    Some(sell),
];

/// 数量从菜地读：量照条件式的读法，没有标签，事件的数是正在办的那件。
impl Source<Farm> for FarmState {
    fn qty(&self, q: Qty) -> i64 {
        self.read(&match Condition::<Farm>::at_least(q, 0) {
            Condition::Read(r) => r,
            _ => unreachable!(),
        })
        .unwrap_or(0)
    }
    fn stacks(&self, _: ()) -> i64 {
        0
    }
    fn drain(&mut self, _: ()) -> i64 {
        0
    }
    fn event(&self) -> i64 {
        self.at_hand
    }
}

fn add(s: &mut FarmState, _: EntityId, o: &Step) {
    if let Step::Add { res: r, n } = o {
        let n = amount::value(n, s);
        s.stock[res(r)] += n;
        if n > 0 {
            s.earned += Big::from_i64(n);
        }
    }
}

fn plant(s: &mut FarmState, _: EntityId, _: &Step) {
    let seed = res("seed");
    if s.stock[seed] < 1 {
        return;
    }
    let sprout = s.spawn("sprout");
    let free = (0..content().plots).map(|k| Place {
        container: s.field,
        slot: Some(k),
    });
    let mut planted = false;
    for to in free {
        if place::place(&mut s.things, sprout, to, fits) {
            planted = true;
            break;
        }
    }
    if !planted {
        s.things.remove(sprout);
        return;
    }
    s.stock[seed] -= 1;
    s.emit(Event::new(Happened::Planted).on(sprout));
}

fn grow(s: &mut FarmState, holder: EntityId, _: &Step) {
    if let Some(e) = s.things.get_mut(holder) {
        e.state.age += 1;
    }
}

fn harvest(s: &mut FarmState, _: EntityId, _: &Step) {
    let ripe: Vec<EntityId> = s
        .crops()
        .filter(|c| c.state.age >= content().ripe_age)
        .map(|c| c.id)
        .collect();
    let (lo, hi) = content().harvest;
    for id in ripe {
        s.things.remove(id);
        let got = s.rng.range(lo, hi) as i64;
        s.stock[res("wheat")] += got;
        s.emit(Event::new(Happened::Harvested).on(id).n(got));
    }
}

fn sell(s: &mut FarmState, holder: EntityId, o: &Step) {
    if let Step::Sell { n } = o {
        let wheat = res("wheat");
        if s.stock[wheat] >= *n {
            s.stock[wheat] -= n;
            s.emit(Event::new(Happened::Sold).by(holder).n(*n));
        }
    }
}

// ---------------------------------------------------------------------------
// 时钟

impl Timeline for FarmState {
    type Frame = ();
    fn now(&self) -> i64 {
        self.time
    }
    fn set_now(&mut self, t: i64) {
        self.time = t;
    }
    fn running(&self) -> bool {
        true
    }
    fn begin(&mut self) {}
    fn frame(&self) {}
    fn next_event(&self, _: &()) -> i64 {
        sched::next_after(self.periods().into_iter(), self.time).unwrap_or(i64::MAX)
    }
    fn due(&self, _: &(), t: i64) -> bool {
        self.periods().into_iter().any(|p| sched::due(p, t))
    }
    fn instant(&mut self, _: &(), t: i64) {
        self.emit(Event::new(Happened::Clock).n(t));
    }
}

impl FarmState {
    /// 局面上放着的定义带的“每隔多久”。
    fn periods(&self) -> Vec<i64> {
        self.placed_defs()
            .into_iter()
            .flat_map(|id| content().defs[def(id)].rules.iter())
            .filter_map(|r| match r.when {
                When::Every { every } if every > 0 => Some(every),
                _ => None,
            })
            .collect()
    }
}

// ---------------------------------------------------------------------------
// 测试

fn stock(s: &FarmState, id: &str) -> i64 {
    s.stock[res(id)]
}

#[test]
fn the_farm_plays_by_its_rules() {
    let mut s = FarmState::new(7);
    assert_eq!(s.placed_defs(), vec!["farmhouse"]);
    assert_eq!(s.next_event(&()), 30);

    // 30、60、90 秒各种一棵，种子用完，地种满。
    clock::advance(&mut s, 90);
    assert_eq!(stock(&s, "seed"), 0);
    assert_eq!(s.read(&grow_reading()), Some(3));
    assert_eq!(s.placed_defs(), vec!["farmhouse", "sprout"]);
    // 地里只收能种的：农舍和苗换不了位置。
    let house = EntityId(1);
    let first = s.crops().next().unwrap().id;
    assert!(!place::swap(&mut s.things, house, first, fits));
    assert_eq!(s.things.get(house).unwrap().at.unwrap().container, s.yard);

    // 苗在 60、120、180 秒长：第一棵 120 秒熟，150 秒收；另两棵 180 秒熟，210 秒收。
    clock::advance(&mut s, 150);
    assert_eq!(s.done.get(Happened::Harvested), 1);
    clock::advance(&mut s, 210);
    assert_eq!(s.done.get(Happened::Harvested), 3);
    // 收满三回：第三回退一颗种子，240 秒又种上。
    assert_eq!(stock(&s, "seed"), 1);
    let wheat_at_210 = stock(&s, "wheat");
    assert!((3..=9).contains(&wheat_at_210), "{wheat_at_210}");
    clock::advance(&mut s, 240);
    assert_eq!(stock(&s, "seed"), 0);
    assert_eq!(s.crops().count(), 1);
    // 240 秒是两分钟的格子：麦子够四捆就卖，卖一回进五块。
    let sold = (wheat_at_210 >= 4) as i64;
    assert_eq!(stock(&s, "wheat"), wheat_at_210 - 4 * sold);
    assert_eq!(stock(&s, "coin"), 5 * sold);
    // 没有条件数的事件不记。
    assert_eq!(s.done.get(Happened::Planted), 0);
    assert_eq!(s.done.get(Happened::Sold), 0);
}

fn grow_reading() -> Reading<Farm> {
    match Condition::<Farm>::at_least(Qty::Growing, 0) {
        Condition::Read(r) => r,
        _ => unreachable!(),
    }
}

/// 和另一个量的几成比（门①）：交叉相乘，不做除法；`count` 只能和数比；写出来再读回来一样。
#[test]
fn a_reading_compares_with_a_part_of_another() {
    use engine::data::grammar::{Cmp, Rhs};
    use engine::kernel::ratio::Ratio;
    let c: Condition<Farm> =
        serde_json::from_str(r#"{"read": "ripe", "at_least": {"of": "growing", "x": "0.5"}}"#)
            .unwrap();
    let Condition::Read(r) = &c else { panic!() };
    assert_eq!(r.cmp, Cmp::AtLeast);
    assert_eq!(
        r.rhs,
        Rhs::Part {
            of: Qty::Growing,
            x: Ratio(5_000)
        }
    );
    assert_eq!(c.reads().collect::<Vec<_>>(), vec![Qty::Ripe, Qty::Growing]);
    let back: Condition<Farm> = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
    assert_eq!(back, c);
    // 熟 1、长 3：1 < 1.5；熟 2、长 3：2 ≥ 1.5；熟 1、长 2：1 ≥ 1（等号算）。
    let holds = |ripe: i64, growing: i64| {
        c.holds(&mut |l| match l {
            engine::data::grammar::Leaf::Read(_) => Some(ripe),
            engine::data::grammar::Leaf::Other(_, Qty::Growing) => Some(growing),
            _ => None,
        })
    };
    assert!(!holds(1, 3));
    assert!(holds(2, 3));
    assert!(holds(1, 2));
    assert_eq!(c.need(), 1);
    assert!(serde_json::from_str::<Condition<Farm>>(
        r#"{"count": "harvested", "at_least": {"of": "growing", "x": "0.5"}}"#
    )
    .is_err());
    assert!(
        serde_json::from_str::<Condition<Farm>>(
            r#"{"read": "ripe", "at_least": {"of": "growing", "x": 0.5}}"#
        )
        .is_err(),
        "a ratio is a string or a whole number of ten-thousandths, never a float"
    );
    // 大数：读数是 i64。
    let big: Condition<Farm> = Condition::at_least(Qty::Res, 4_800_000_000_000);
    assert!(big.holds(&mut |_| Some(4_800_000_000_001)));
}

#[test]
fn jumping_ahead_equals_stepping_and_saves_round_trip() {
    let mut jump = FarmState::new(11);
    clock::advance(&mut jump, 3600);
    let mut step = FarmState::new(11);
    let mut t = 0;
    while t < 3600 {
        t = (t + 7).min(3600);
        clock::advance(&mut step, t);
    }
    let a = save::encode(&jump);
    assert_eq!(a, save::encode(&step));
    assert!(
        stock(&jump, "coin") > 0,
        "an hour of farming sells something"
    );

    // 存档往返：读回来再存一样；两份接着玩一样。
    let mut back: FarmState = save::decode(&a).unwrap();
    assert_eq!(save::encode(&back), a);
    clock::advance(&mut back, 7200);
    clock::advance(&mut jump, 7200);
    assert_eq!(save::encode(&back), save::encode(&jump));
    assert_eq!(save::info(&a).unwrap().saved_at, 3600);
    // 累计收入是大数：和逐项加起来的整数一样，存档里写成字符串，涨过定点上限也照常往返。
    assert!(back.earned >= Big::from_i64(stock(&back, "coin")));
    let mut rich: FarmState = save::decode(&a).unwrap();
    rich.earned = Big::from_i64(9_200_000_000_000_000) * Big::from_i64(1_000_000);
    let rich2: FarmState = save::decode(&save::encode(&rich)).unwrap();
    assert_eq!(rich2.earned, rich.earned);
    assert_eq!(rich2.earned.to_sci(2), "9.2e21");
    // 版本不对的存档不读（报错的文字是本地化层给的）。
    let old = a.replace("\"version\":1", "\"version\":0");
    assert!(save::decode::<FarmState>(&old).is_err());
}

#[test]
fn the_farm_registers_its_own_words() {
    // 动词：执行表和登记表对得上；没有的动词、多余的参数读不进来。
    assert!(verb::mismatches::<Step, Run>(&RUN, &[]).is_empty());
    assert_eq!(Step::Sell { n: 1 }.spec().name, "sell");
    assert!(serde_json::from_str::<Step>(r#"{"verb": "damage"}"#).is_err());
    assert!(serde_json::from_str::<Step>(r#"{"verb": "grow", "n": 1}"#).is_err());
    // 条件式：写法是通用的，量和事件的规矩是这个游戏的。
    let bad = |c: &str| {
        let c: Condition<Farm> = serde_json::from_str(c).unwrap();
        c.problems(())
    };
    assert!(bad(r#"{"read": "res", "at_least": 1}"#).len() == 1);
    assert!(bad(r#"{"count": "clock", "at_least": 1}"#).len() == 1);
    assert!(
        bad(r#"{"any": [{"read": "ripe", "at_least": 1}, {"count": "sold", "above": 2}]}"#)
            .is_empty()
    );
    assert!(serde_json::from_str::<Condition<Farm>>(r#"{"read": "hp_pct", "below": 5}"#).is_err());
    let text =
        r#"{"all":[{"read":"res","at":"coin","at_least":5},{"not":{"count":"sold","at_most":1}}]}"#;
    let c: Condition<Farm> = serde_json::from_str(text).unwrap();
    assert_eq!(serde_json::to_string(&c).unwrap(), text);
    // 内容里写了没有的资源，读的时候就报出来。
    assert!(parse(&CONTENT.replace(r#""res": "coin", "n""#, r#""res": "gold", "n""#)).is_err());
    // 数量只认五种固定写法，多写的键报错；写出来再读回来一样。
    let a: Amount<Farm> = serde_json::from_str(r#"{"of": "ripe", "x": "1.5"}"#).unwrap();
    assert_eq!(
        serde_json::from_str::<Amount<Farm>>(&serde_json::to_string(&a).unwrap()).unwrap(),
        a
    );
    assert_eq!(
        serde_json::from_str::<Amount<Farm>>("7").unwrap(),
        Amount::Flat(7)
    );
    for bad in [
        r#"{"of": "ripe", "x": "1.5", "plus": 1}"#,
        r#"{"of": "ripe"}"#,
        r#"{"event": 1.5}"#,
        r#""5""#,
    ] {
        assert!(serde_json::from_str::<Amount<Farm>>(bad).is_err(), "{bad}");
    }
    // 订阅表：农舍的五条按事件分好。
    let house = &content().defs[def("farmhouse")];
    assert_eq!(house.subs.of(Happened::Clock), &[0, 1, 2]);
    assert_eq!(house.subs.of(Happened::Harvested), &[3]);
    assert_eq!(house.subs.of(Happened::Sold), &[4]);
    assert!(house.subs.of(Happened::Planted).is_empty());
    assert!(content().counted[Happened::Harvested.index()]);
    assert!(!content().counted[Happened::Sold.index()]);
}

/// 链的遍历（`rules::place::up`、`down`）是通用的：这个小游戏里谁名下有哪个容器由它自己说。
/// 农舍名下开一个地窖，地窖里放一棵苗：往上一步是农舍，从农舍往下一步是那棵苗。
/// 足迹的格式是通用的：菜地也登记、也能比。卖麦子的和种地的都改资源，先后会影响结果；
/// 长岁数的只碰苗。
#[test]
fn the_farm_has_footprints_too() {
    let c = content();
    let fps: Vec<Footprint<Qty>> = c
        .defs
        .iter()
        .flat_map(|d| &d.rules)
        .map(|r| r.footprint())
        .collect();
    assert!(fps.iter().any(|f| f.writes(Qty::Res)));
    let grow = Step::Grow {}.footprint();
    let sell = Step::Sell { n: 1 }.footprint();
    let plant = Step::Plant {}.footprint();
    assert!(
        !grow.clashes(&sell),
        "growing and selling touch different things"
    );
    assert!(sell.clashes(&plant), "both spend from the stores");
    assert!(grow.clashes(&plant), "planting adds what grows");
}

#[test]
fn the_chain_runs_through_whoever_holds_a_container() {
    let mut s = FarmState::new(1);
    let house = s.things.within(s.yard).next().unwrap().1;
    let cellar = s.things.open(Some(house), YARD, Shape::Bag);
    let sprout = s.spawn("sprout");
    s.things.place(
        sprout,
        Place {
            container: cellar,
            slot: None,
        },
    );
    assert_eq!(place::up(&s.things, sprout, None), vec![(house, 1)]);
    assert!(
        place::up(&s.things, house, None).is_empty(),
        "the yard is nobody's"
    );
    let held = |e: EntityId| if e == house { vec![cellar] } else { vec![] };
    assert_eq!(
        place::down(&s.things, house, None, held),
        vec![(sprout, 1, cellar)]
    );
    assert!(place::down(&s.things, sprout, None, held).is_empty());
}
