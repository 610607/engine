//! 很多街区的 NPC（#210 第五步）：只用可复用层（`tests/layers.rs` 拦），量两件事。
//!
//! - **安静下来**（性质测试，`cargo test` 跑）：没有输入的世界，有限步之内日程表空了，没有人
//!   醒着。拦的是“永远在重算”的空转。
//! - **按活跃量计费**（读数，`--ignored` 跑）：活跃的街区数不变，总街区 100、300、1000 时，每小时
//!   游戏时间的耗时应该基本持平，并按系统（时钟、感知、见闻、挑事、移动）分开记。
//!
//! 世界：一排 8×8 的街区，每个街区一个守卫站在街口、二十个居民（性格随机：谨慎、守约、两样都
//! 不是）。活跃的街区每半小时冒出一件事（狼），半径内的人看见：谨慎的去找守卫求援，守约的去
//! 告诉守卫，别人不管；同一格的人交换见闻；到了守卫身边就算做完，手上空了再挑。没人插手时谁都
//! 不醒：没有每刻把所有人问一遍的循环，日程表（按时刻、序号排的堆）只放有事的人。
//!
//! 存放按列（`kernel::cols`），角色（`rules::actor`：站位、见闻、承诺和优先表串成一个圈），
//! 日程（`rules::sched`）。
//!
//! **睡下和醒来**（第六步，`rules::dormant`）：手上没人有事的街区可以睡下：它的人从兴趣区里拿掉
//! （看不见、碰不到），它下一件事从日程表里拿出来，和格子一起收进摘要。醒来时放回去，睡着期间
//! 错过的事按摘要规则一口气补上：件数照算，守卫只知道最近的那一件。睡下再醒来、中间没事，局面
//! 和没睡过逐字节相同。

use engine::kernel::cols::{Col, Row};
use engine::kernel::rng::Rng;
use engine::rules::actor::{self, Cast, Life};
use engine::rules::agenda::{self, Commit, Urgent};
use engine::rules::dormant::Dormant;
use engine::rules::react::scene;
use engine::rules::sched::{self, Schedule};
use engine::rules::space::grid::Cell;
use engine::rules::space::grid::Grid;
use engine::rules::space::zones::Zones;
use std::time::{Duration, Instant};

const SIDE: i32 = 8;
const PER: usize = 20;
const STEP: i64 = 10;
const EVERY: i64 = 1800;
const RADIUS: i32 = 3;

const CAUTIOUS: u8 = 1;
const DUTIFUL: u8 = 2;
const GUARD: u8 = 4;

#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Job {
    /// 第几个街区冒出一件事。
    Incident(u32),
    /// 这个人走一步（带承诺的代数，换了承诺的旧步作废）。
    Step(u32, u32),
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Act {
    SeekHelp,
    Report,
}

#[derive(Copy, Clone)]
struct Ln(Act, u8);

impl Urgent for Ln {
    fn urgency(&self) -> u8 {
        self.1
    }
}

const TABLE: [Ln; 2] = [Ln(Act::SeekHelp, 2), Ln(Act::Report, 1)];

/// 每个系统花的时间。
#[derive(Default, Debug, Clone, Copy)]
struct Spent {
    clock: Duration,
    see: Duration,
    lore: Duration,
    pick: Duration,
    walk: Duration,
}

struct World {
    grid: Grid,
    districts: u32,
    active: u32,
    tags: Col<u8>,
    district: Col<u32>,
    /// 承诺的代数（换一次加一）。
    gen: Col<u32>,
    cast: Cast<u32, Act, u32, Zones>,
    sched: Schedule<Job>,
    rng: Rng,
    /// 每个街区第几件事（事实的编号 = 街区 × 1000 + 第几件）。
    incidents: Vec<u32>,
    wakes: u64,
    spent: Spent,
    /// 睡着的街区（第六步）。
    dorm: Dormant<u32, Snooze>,
}

/// 一个睡着的街区收起来的：每个人在哪一格，和它下一件事在日程表里的那一条（时刻、序号原样
/// 放回去，同一时刻的先后不变）。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Snooze {
    cells: Vec<Option<Cell>>,
    next: Option<(i64, u64)>,
}

impl World {
    fn new(districts: u32, active: u32, seed: u64) -> World {
        let grid = Grid {
            w: SIDE * districts as i32,
            h: SIDE,
        };
        let mut w = World {
            grid,
            districts,
            active,
            tags: Col::default(),
            district: Col::default(),
            gen: Col::default(),
            cast: Cast::new(Zones::new(grid, SIDE), 16),
            sched: Schedule::default(),
            rng: Rng::new(seed),
            incidents: vec![0; districts as usize],
            wakes: 0,
            spent: Spent::default(),
            dorm: Dormant::default(),
        };
        for d in 0..districts {
            for k in 0..=PER {
                let tags = if k == 0 {
                    GUARD
                } else {
                    [CAUTIOUS, DUTIFUL, 0, 0][w.rng.below(4) as usize]
                };
                let r = w.tags.push(tags);
                w.district.push(d);
                w.gen.push(0);
                let cell = if k == 0 {
                    w.gate(d)
                } else {
                    let x = d as i32 * SIDE + w.rng.below(SIDE as u32) as i32;
                    grid.idx(x, w.rng.below(SIDE as u32) as i32).unwrap()
                };
                assert_eq!(w.cast.push(), r);
                w.cast.place.put(r, Some(cell));
            }
        }
        for d in 0..active {
            w.at(EVERY + d as i64, Job::Incident(d));
        }
        w
    }

    fn gate(&self, d: u32) -> Cell {
        self.grid.idx(d as i32 * SIDE, SIDE / 2).unwrap()
    }

    fn guard(&self, d: u32) -> Row {
        Row(d * (PER as u32 + 1))
    }

    fn rows(&self, d: u32) -> impl Iterator<Item = Row> {
        let per = PER as u32 + 1;
        (d * per..(d + 1) * per).map(Row)
    }

    /// 睡下：手上有人有事的街区不睡（返回 false）。
    fn sleep(&mut self, t: i64, d: u32) -> bool {
        if self.dorm.is_asleep(d) || self.rows(d).any(|r| self.cast.agenda.of(r).is_some()) {
            return false;
        }
        let next = self
            .sched
            .take(|&j| j == Job::Incident(d))
            .first()
            .map(|&(at, seq, _)| (at, seq));
        let rows: Vec<Row> = self.rows(d).collect();
        let cells = rows.iter().map(|&r| self.cast.place.at(r)).collect();
        for r in rows {
            self.cast.place.put(r, None);
        }
        let ok = self.dorm.sleep(d, t, Snooze { cells, next }).is_ok();
        assert!(ok);
        true
    }

    /// 醒来：放回去，睡着期间错过的事按摘要规则补上（件数照算，守卫只知道最近的那一件）。
    fn wake_district(&mut self, t: i64, d: u32) -> bool {
        let Some(nap) = self.dorm.wake(d) else {
            return false;
        };
        let rows: Vec<Row> = self.rows(d).collect();
        for (r, c) in rows.into_iter().zip(nap.summary.cells) {
            self.cast.place.put(r, c);
        }
        if let Some((at, seq)) = nap.summary.next {
            let (n, next) = sched::missed(at, EVERY, t);
            if n == 0 {
                self.sched.put_back(at, seq, Job::Incident(d));
            } else {
                self.incidents[d as usize] += n as u32;
                let fact = d * 1000 + self.incidents[d as usize] % 1000;
                self.cast.lore.see(self.guard(d), fact, next - EVERY);
                self.at(next, Job::Incident(d));
            }
        }
        true
    }

    fn at(&mut self, t: i64, j: Job) {
        self.sched.at(t, j);
    }

    /// 被叫醒：挑事（换了承诺，`took` 排下一步）。
    fn wake(&mut self, t: i64, who: Row) {
        self.wakes += 1;
        let t0 = Instant::now();
        actor::rethink(self, t, who);
        self.spent.pick += t0.elapsed();
    }

    fn run(&mut self, until: i64) {
        loop {
            let t0 = Instant::now();
            let Some((t, job)) = self.sched.pop_until(until) else {
                break;
            };
            self.spent.clock += t0.elapsed();
            match job {
                Job::Incident(d) => self.incident(t, d),
                Job::Step(who, g) => self.step(t, Row(who), g),
            }
        }
    }

    fn incident(&mut self, t: i64, d: u32) {
        let t0 = Instant::now();
        let x = d as i32 * SIDE + self.rng.below(SIDE as u32) as i32;
        let cell = self
            .grid
            .idx(x, self.rng.below(SIDE as u32) as i32)
            .unwrap();
        self.incidents[d as usize] += 1;
        let fact = d * 1000 + self.incidents[d as usize] % 1000;
        let seen = self.cast.place.near(cell, RADIUS);
        self.spent.see += t0.elapsed();
        let t1 = Instant::now();
        let new: Vec<Row> = seen
            .into_iter()
            .filter(|&r| actor::see(self, t, r, fact))
            .collect();
        self.spent.lore += t1.elapsed();
        for r in new {
            self.wake(t, r);
        }
        self.at(t + EVERY, Job::Incident(d));
    }

    fn step(&mut self, t: i64, who: Row, g: u32) {
        if self.gen.get(who) != g {
            return;
        }
        let Some(c) = self.cast.agenda.of(who) else {
            return;
        };
        let t0 = Instant::now();
        let here = self.cast.place.at(who).unwrap();
        let goal = self.gate(c.target);
        let (x, y) = self.grid.xy(here);
        let (gx, gy) = self.grid.xy(goal);
        let next = if x != gx {
            self.grid.idx(x + (gx - x).signum(), y)
        } else {
            self.grid.idx(x, y + (gy - y).signum())
        }
        .unwrap();
        self.cast.place.put(who, Some(next));
        self.spent.walk += t0.elapsed();
        if next == goal {
            // 到了守卫身边：把见闻告诉他，做完。
            let t1 = Instant::now();
            let guard = self.guard(c.target);
            actor::meet(self, t, who, guard);
            self.spent.lore += t1.elapsed();
            self.cast.agenda.clear(who);
            return;
        }
        // 同一格的人交换见闻。
        let t1 = Instant::now();
        let met: Vec<Row> = self.cast.place.near(next, 0);
        let mut woke = Vec::new();
        for o in met {
            if o != who {
                woke.extend(actor::meet(self, t, who, o));
            }
        }
        self.spent.lore += t1.elapsed();
        woke.sort_unstable();
        woke.dedup();
        for r in woke {
            if self.cast.agenda.of(r).is_none() {
                self.wake(t, r);
            }
        }
        self.at(t + STEP, Job::Step(who.0, g));
    }
}

impl Life for World {
    type Fact = u32;
    type Act = Act;
    type Target = u32;
    type Place = Zones;

    fn cast(&self) -> &Cast<u32, Act, u32, Zones> {
        &self.cast
    }

    fn cast_mut(&mut self) -> &mut Cast<u32, Act, u32, Zones> {
        &mut self.cast
    }

    fn choose(&self, t: i64, who: Row, current: Option<u8>) -> Option<Commit<Act, u32>> {
        let tags = self.tags.get(who);
        let lore = &self.cast.lore;
        let fresh = |me: usize| lore.of(Row(me as u32)).last().is_some();
        let s = scene(
            || TABLE.iter().copied(),
            |_, _| true,
            |me: usize| std::iter::once(me),
            |Ln(act, _), me: usize, _| {
                let ok = match act {
                    Act::SeekHelp => tags & CAUTIOUS != 0,
                    Act::Report => tags & DUTIFUL != 0,
                };
                (ok && fresh(me)).then_some(())
            },
        );
        let Ln(act, urgency) = agenda::pick(&s, who.idx(), current)?.row;
        Some(Commit {
            act,
            target: self.district.get(who),
            urgency,
            since: t,
        })
    }

    /// 换了承诺：代数加一，排下一步。
    fn took(&mut self, t: i64, who: Row, _: Commit<Act, u32>, _: Option<Commit<Act, u32>>) {
        *self.gen.get_mut(who) += 1;
        let g = self.gen.get(who);
        self.at(t + STEP, Job::Step(who.0, g));
    }
}

#[test]
fn a_world_with_no_input_goes_quiet() {
    // 有事的街区跑一天，然后不再冒事：日程表里只剩下每个街区“下一件事”的那一条，
    // 拿掉它们以后，有限步之内日程表空了，手上没有人有事。
    let mut w = World::new(12, 4, 3);
    w.run(86_400);
    w.sched.retain(|j| !matches!(j, Job::Incident(_)));
    let mut steps = 0;
    while let Some(next) = w.sched.next() {
        w.run(next);
        steps += 1;
        assert!(steps < 10_000, "still busy after {steps} rounds");
    }
    assert_eq!(w.cast.agenda.busy().count(), 0);
    assert!(w.wakes > 0, "nothing ever happened");
    // 没事的街区（活跃街区的邻居可能看见边上的事，跳过它）从来没人醒过。
    let quiet_rows = ((w.active + 1) * (PER as u32 + 1))..(w.districts * (PER as u32 + 1));
    assert!(quiet_rows
        .clone()
        .all(|r| w.cast.lore.of(Row(r)).is_empty()));
}

/// 比较两个世界用：日程表按时刻、序号排好。
fn snapshot(w: &World) -> impl PartialEq + std::fmt::Debug {
    (
        (
            w.wakes,
            w.sched.issued(),
            w.incidents.clone(),
            w.sched.entries(),
        ),
        (
            w.cast.place.clone(),
            w.cast.lore.clone(),
            w.cast.agenda.clone(),
            w.gen.clone(),
        ),
        w.rng.clone(),
    )
}

#[test]
fn sleeping_and_waking_with_nothing_in_between_changes_nothing() {
    // 两个一样的世界跑到同一刻；一个让所有能睡的街区睡下，十分钟后（中间哪儿都没冒事）醒来；
    // 再一起跑一天，逐字节相同。
    let (districts, active) = (20, 6);
    let mut a = World::new(districts, active, 4);
    let mut b = World::new(districts, active, 4);
    let t1 = 5 * EVERY + 100;
    a.run(t1);
    b.run(t1);
    let slept: Vec<u32> = (0..districts).filter(|&d| b.sleep(t1, d)).collect();
    assert!(
        slept.iter().filter(|&&d| d < active).count() > 0,
        "no active district slept"
    );
    assert_eq!(b.dorm.len(), slept.len());
    let t2 = t1 + 600;
    a.run(t2);
    b.run(t2);
    for &d in &slept {
        assert!(b.wake_district(t2, d));
    }
    assert!(b.dorm.is_empty());
    a.run(t2 + 86_400);
    b.run(t2 + 86_400);
    assert_eq!(snapshot(&a), snapshot(&b));
}

#[test]
fn a_sleeping_district_catches_up_by_its_summary() {
    // 睡十小时：醒来时件数和一直醒着的一样，守卫知道最近的那一件，下一件接着原来的节奏。
    let mut awake = World::new(8, 4, 6);
    let mut napper = World::new(8, 4, 6);
    let t1 = 3 * EVERY + 50;
    awake.run(t1);
    napper.run(t1);
    // 等第 2 个街区手上空了再睡。
    let mut t = t1;
    while !napper.sleep(t, 2) {
        t += STEP;
        awake.run(t);
        napper.run(t);
    }
    let t2 = t + 10 * 3600;
    awake.run(t2);
    napper.run(t2);
    assert!(napper.wake_district(t2, 2));
    assert_eq!(napper.incidents[2], awake.incidents[2]);
    let last = 2 * 1000 + napper.incidents[2] % 1000;
    assert!(napper.cast.lore.knows(napper.guard(2), last).is_some());
    let next = |w: &World| {
        w.sched
            .entries()
            .into_iter()
            .find(|e| e.2 == Job::Incident(2))
            .map(|e| e.0)
    };
    assert_eq!(next(&napper), next(&awake));
    // 睡着的那几个钟头里，这个街区没人醒过：醒着的世界叫醒的人更多。
    assert!(napper.wakes < awake.wakes);
}

#[test]
fn the_same_seed_plays_the_same() {
    let run = || {
        let mut w = World::new(20, 5, 9);
        w.run(6 * 3600);
        (
            w.wakes,
            w.sched.issued(),
            w.cast.place.clone(),
            w.cast.lore.clone(),
            w.cast.agenda.clone(),
        )
    };
    assert_eq!(run(), run());
}

/// 读数：`cargo test --profile fast --test npc_town -- --ignored --nocapture`。
#[test]
#[ignore]
fn cost_follows_the_active_districts() {
    let hours = 24;
    println!(
        "districts active asleep  wakes  ms/h   clock   see    lore   pick   walk  (ms over {hours} h)"
    );
    // 第三个数：开局就睡下的活跃街区（从第 0 个起），睡着的不花算力。
    for (districts, active, asleep) in [
        (100u32, 10u32, 0u32),
        (300, 10, 0),
        (1000, 10, 0),
        (1000, 30, 0),
        (1000, 100, 0),
        (1000, 100, 90),
    ] {
        // 取三次里最快的一次，压掉机器的抖动。
        let mut best: Option<(Duration, World)> = None;
        for _ in 0..3 {
            let mut w = World::new(districts, active, 1);
            for d in 0..asleep {
                assert!(w.sleep(0, d));
            }
            let t0 = Instant::now();
            w.run(hours * 3600);
            let el = t0.elapsed();
            if best.as_ref().is_none_or(|(b, _)| el < *b) {
                best = Some((el, w));
            }
        }
        let (el, w) = best.unwrap();
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        println!(
            "{:9} {:6} {:6} {:6} {:6.3} {:6.1} {:6.1} {:6.1} {:6.1} {:6.1}",
            districts,
            w.active,
            asleep,
            w.wakes,
            ms(el) / hours as f64,
            ms(w.spent.clock),
            ms(w.spent.see),
            ms(w.spent.lore),
            ms(w.spent.pick),
            ms(w.spent.walk),
        );
    }
}
