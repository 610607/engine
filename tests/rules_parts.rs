//! 规则层零件的性质测试（固定区）：只用公开接口，拿随机的小图和随机的操作对照“笨办法”的答案，
//! 不认识任何一个游戏。小游戏（minigame、bridge_letter、npc_town、market）测的是零件拼起来能用，
//! 这里测的是每个零件自己说的话成立：
//!
//! - 空间：花得最少的路、预算内能到哪、一层层往外找、连通分量四者互相对得上；方格图八方向不切墙角，
//!   空地上走的步数就是切比雪夫（四方向是曼哈顿）距离。
//! - 视线：两头互看永远一致；空地平地上的视野就是范围内所有格。
//! - 范围形状：不含出手的格、按编号排、不重复；一圈、周围、爆炸、直线、扇形之间的包含关系。
//! - 站位：这一格有谁、附近有谁和逐个比的答案相同；一格站几人的上限守得住。
//! - 日程：按（时刻、放进去的先后）取；整批拿出再放回不变；错过几次和逐次数的一样。
//! - 点数和限次、按名字的一组点数（全付或不付）、连锁（每一环都按选的顺序结算，限次照算）；
//!   阵营、角色（看见、碰面、挑事）。
//! - 存续：去掉的正好是条件不成立的，跟着宿主的随宿主一起去掉。
//! - 翻面：盖着又不认得的只露盖面；认得的盖牌和朝上的一样；看得出的是原来的子序列。
//! - 连锁：办的顺序就是按层广度优先；超过上限的正好是被截断的那些。
//! - 相对对象：挑出来的都在场、按先后、和逐个看的答案一样；同伴和对方不相交。
//! - 定点倍率：乘出来的是精确值向下取整、四舍五入最多多一；乘方是一步步连乘；和“另一个量的几成”
//!   比（交叉相乘）与先乘出来再比整数的答案一致；写成小数字符串读回来不变。
//! - 标签袋：随便一串加、拿、清、翻页之后，和笨办法（一张表逐个改）的答案一样；层数在 1 到上限
//!   之间；溢出等于超出的数；一个互斥组最多一个；按编号升序不重复；存读不变。
//! - 档位和查档：随便一串写之后，档位标签等于数值所在的档；一件事里随便写几次，查档交出的正好是
//!   首尾档不同的那些，一人一量最多一件，到的是最后的档；过去又回来不交，连着查两次第二次是空的；
//!   带回线时在两条线之间来回永远不交；带查档点的连锁一定停，层数不超过上限，截断以后状态照样
//!   一致；同种子跑两遍事件序列逐件相同。
//! - 余数累加：一口气攒一大段和随便切成小段攒，交出的总数一样、剩的零头一样，零头总在 0 到分母之间。
//! - 读秒：接着数时，随便怎么切推进的步子，到的次数都是“过了几个间隔”；从头数不会比接着数到得多。

use engine::kernel::cols::Row;
use engine::kernel::rng::Rng;
use engine::rules::actor::{self, Cast, Life, Stand};
use engine::rules::agenda::Commit;
use engine::rules::band::{self, At, Bands, Crossed, Line, Scale};
use engine::rules::chain::{self, Cascade, Chained};
use engine::rules::contest::{Limit, Links, Points, Pools, Refill, Resolve, Stack};
use engine::rules::lasts::{self, Lasts};
use engine::rules::ratio::{self, Ratio};
use engine::rules::reveal::{self, Face, Sight};
use engine::rules::sched::{self, Countdown, Schedule};
use engine::rules::sides::{self, Aim, Crowd as _, Join, Relation, Seen, Stance};
use engine::rules::space::floor::{Floor, Steps};
use engine::rules::space::grid::Cell;
use engine::rules::space::grid::{Grid, Metric};
use engine::rules::space::shape::{self, Area};
use engine::rules::space::sight::{self, Opaque};
use engine::rules::space::zones::Zones;
use engine::rules::space::{self, Graph};
use engine::rules::tags::{Bag, TagRules};

const METRICS: [Metric; 2] = [Metric::Manhattan, Metric::Chebyshev];

/// 一张随机的小图：每格墙或花费 1–3，可选每格高度。
struct Map {
    g: Grid,
    cost: Vec<Option<u32>>,
    high: Vec<i32>,
}

impl Map {
    fn random(rng: &mut Rng, w: i32, h: i32, wall_pct: u32, unit: bool) -> Map {
        let g = Grid { w, h };
        let cost = g
            .all()
            .map(|_| {
                if rng.below(100) < wall_pct {
                    None
                } else if unit {
                    Some(1)
                } else {
                    Some(1 + rng.below(3))
                }
            })
            .collect();
        let high = g.all().map(|_| rng.range(0, 2)).collect();
        Map { g, cost, high }
    }

    fn floor(&self, steps: Steps) -> Floor<impl Fn(Cell) -> Option<u32> + '_> {
        Floor::new(self.g, steps, move |c| self.cost[c as usize])
    }
}

impl Opaque for Map {
    fn blocks(&self, c: Cell) -> bool {
        self.cost[c as usize].is_none()
    }
    fn height(&self, c: Cell) -> i32 {
        self.high[c as usize]
    }
}

fn open_cells(m: &Map) -> Vec<usize> {
    (0..m.g.tiles()).filter(|&c| m.cost[c].is_some()).collect()
}

#[test]
fn paths_reach_breadth_and_components_agree() {
    let mut rng = Rng::new(11);
    for round in 0..40 {
        let unit = round % 2 == 0;
        let m = Map::random(&mut rng, 9 + round % 5, 7, 25, unit);
        for steps in [Steps::Four, Steps::Eight] {
            let f = m.floor(steps);
            let comp = space::components(&f);
            let open = open_cells(&m);
            if open.is_empty() {
                continue;
            }
            for _ in 0..6 {
                let a = open[rng.below(open.len() as u32) as usize];
                let reached = space::reach(&f, &[a], u32::MAX / 2);
                let cost_to = |v: usize| reached.iter().find(|r| r.0 == v).map(|r| r.1);
                assert_eq!(reached[0], (a, 0), "reach starts at the source");
                let (b, _) = space::breadth(&f, a, |_, _| false);
                for &v in &open {
                    let path = space::shortest(&f, &[a], v);
                    let same = comp[a] == comp[v];
                    assert_eq!(path.is_some(), same, "path iff same component");
                    assert_eq!(cost_to(v).is_some(), same, "reach iff same component");
                    assert_eq!(b.depth(v).is_some(), same, "breadth iff same component");
                    let Some(path) = path else { continue };
                    assert_eq!((path[0], *path.last().unwrap()), (a, v));
                    for w in path.windows(2) {
                        assert!(f.neighbors(w[0]).any(|n| n == w[1]), "path steps are edges");
                    }
                    let paid: u32 = path.iter().map(|&c| f.enter(c).unwrap()).sum();
                    assert_eq!(paid, cost_to(v).unwrap() + f.enter(a).unwrap());
                    if unit {
                        assert_eq!(b.depth(v), Some(path.len() as u32 - 1));
                    }
                    if v != a {
                        let s = b.first_step(v).unwrap();
                        assert!(f.neighbors(a).any(|n| n == s));
                        assert_eq!(b.depth(s), Some(1));
                    } else {
                        assert_eq!(b.first_step(v), None);
                    }
                }
                // 预算内能到哪：就是全部可达里花费不超过预算的，按（花费、编号）排。
                let budget = 1 + rng.below(6);
                let some = space::reach(&f, &[a], budget);
                let mut want: Vec<_> = reached.iter().filter(|r| r.1 <= budget).copied().collect();
                want.sort_by_key(|&(v, c)| (c, v));
                let mut got = some.clone();
                got.sort_by_key(|&(v, c)| (c, v));
                assert_eq!(got, want);
            }
        }
    }
}

#[test]
fn open_floor_distances_are_the_metric() {
    let g = Grid { w: 11, h: 8 };
    let f4 = Floor::new(g, Steps::Four, |_| Some(1));
    let f8 = Floor::new(g, Steps::Eight, |_| Some(1));
    for a in [0u32, 17, 50, 87] {
        let r4 = space::reach(&f4, &[a as usize], 1000);
        let r8 = space::reach(&f8, &[a as usize], 1000);
        assert_eq!(r4.len(), g.tiles());
        assert_eq!(r8.len(), g.tiles());
        for (v, c) in r4 {
            assert_eq!(c as i32, g.dist(a, v as Cell, Metric::Manhattan));
        }
        for (v, c) in r8 {
            assert_eq!(c as i32, g.dist(a, v as Cell, Metric::Chebyshev));
        }
    }
}

#[test]
fn eight_way_steps_never_cut_a_wall_corner() {
    let mut rng = Rng::new(5);
    for _ in 0..30 {
        let m = Map::random(&mut rng, 10, 10, 30, true);
        let f = m.floor(Steps::Eight);
        for u in 0..m.g.tiles() {
            let (x, y) = m.g.xy(u as Cell);
            for v in f.neighbors(u) {
                let (nx, ny) = m.g.xy(v as Cell);
                assert!((nx - x).abs() <= 1 && (ny - y).abs() <= 1);
                if nx != x && ny != y {
                    let side_a = m.g.idx(nx, y).unwrap() as usize;
                    let side_b = m.g.idx(x, ny).unwrap() as usize;
                    assert!(m.cost[side_a].is_some() && m.cost[side_b].is_some());
                }
            }
            let f4 = m.floor(Steps::Four);
            for v in f4.neighbors(u) {
                assert_eq!(m.g.dist(u as Cell, v as Cell, Metric::Manhattan), 1);
            }
        }
    }
}

#[test]
fn sight_is_mutual_and_open_ground_sees_everything_in_range() {
    let mut rng = Rng::new(23);
    for _ in 0..25 {
        let m = Map::random(&mut rng, 9, 9, 20, true);
        for _ in 0..40 {
            let a = rng.below(81) as Cell;
            let b = rng.below(81) as Cell;
            assert_eq!(
                sight::clear(m.g, a, b, &m),
                sight::clear(m.g, b, a, &m),
                "sight from {a} to {b} is not mutual"
            );
            // 笨办法：沿 `Grid::line` 画出的那一串逐格比视线高度。
            let line = m.g.line(a, b);
            let n = line.len() as i64 - 1;
            let (ea, eb) = (
                (m.height(a) + m.eye()) as i64,
                (m.height(b) + m.eye()) as i64,
            );
            let naive = n <= 1
                || line[1..line.len() - 1].iter().enumerate().all(|(i, &c)| {
                    let t = i as i64 + 1;
                    !m.blocks(c) && (m.height(c) as i64) * n <= ea * n + (eb - ea) * t
                });
            assert_eq!(sight::clear(m.g, a, b, &m), naive, "{a} to {b}");
            if m.g.dist(a, b, Metric::Chebyshev) <= 1 {
                assert!(
                    sight::clear(m.g, a, b, &m),
                    "neighbours always see each other"
                );
            }
        }
        let from = rng.below(81) as Cell;
        for metric in METRICS {
            let r = 1 + rng.range(0, 4);
            let v = sight::view(m.g, from, r, metric, &m);
            assert!(v.windows(2).all(|w| w[0] < w[1]));
            for c in m.g.all() {
                let want = m.g.dist(from, c, metric) <= r && sight::clear(m.g, from, c, &m);
                assert_eq!(v.contains(&c), want);
            }
        }
    }
    let g = Grid { w: 9, h: 7 };
    let flat = sight::Walls(|_| false);
    for metric in METRICS {
        let v = sight::view(g, 30, 3, metric, &flat);
        let want: Vec<Cell> = g.all().filter(|&c| g.dist(30, c, metric) <= 3).collect();
        assert_eq!(v, want);
    }
}

#[test]
fn shapes_are_sorted_and_nest() {
    let g = Grid { w: 10, h: 9 };
    let mut rng = Rng::new(31);
    for _ in 0..200 {
        let from = rng.below(90) as Cell;
        let aim = rng.below(90) as Cell;
        let r = rng.range(0, 4);
        let metric = METRICS[rng.below(2) as usize];
        let all = [
            Area::Cell,
            Area::Burst { r, metric },
            Area::Around { r, metric },
            Area::Ring { r, metric },
            Area::Beam { len: r },
            Area::Cone { r, metric },
        ];
        for area in all {
            let c = shape::cells(g, from, aim, area);
            assert!(
                c.windows(2).all(|w| w[0] < w[1]),
                "{area:?}: sorted, no repeats"
            );
            assert!(!c.contains(&from), "{area:?}: never the caster's own cell");
            assert!(c.iter().all(|&x| (x as usize) < g.tiles()));
        }
        let around = shape::cells(g, from, aim, Area::Around { r, metric });
        let mut rings: Vec<Cell> = (1..=r)
            .flat_map(|k| shape::cells(g, from, aim, Area::Ring { r: k, metric }))
            .collect();
        rings.sort_unstable();
        assert_eq!(around, rings, "around = rings 1..=r");
        let burst_here = shape::cells(g, from, from, Area::Burst { r, metric });
        assert_eq!(burst_here, around, "a burst on yourself = around you");
        let cone = shape::cells(g, from, aim, Area::Cone { r, metric });
        assert!(
            cone.iter().all(|c| around.contains(c)),
            "a cone stays in range"
        );
        let beam = shape::cells(g, from, aim, Area::Beam { len: r });
        assert!(beam.len() <= r as usize);
        assert!(beam
            .iter()
            .all(|&c| g.dist(from, c, Metric::Chebyshev) <= r));
        if aim != from {
            assert_eq!(shape::cells(g, from, aim, Area::Cell), vec![aim]);
        } else {
            assert!(beam.is_empty() && cone.is_empty());
        }
    }
}

#[test]
fn zones_answer_like_a_full_scan_and_keep_the_cap() {
    let g = Grid { w: 23, h: 17 };
    let mut rng = Rng::new(41);
    for side in [1, 3, 8, 30] {
        let mut z = Zones::new(g, side).with_cap(2);
        let rows: Vec<Row> = (0..60).map(|_| z.push()).collect();
        for step in 0..600 {
            let who = rows[rng.below(60) as usize];
            if step % 9 == 0 {
                z.put(who, None);
            } else {
                let cell = rng.below(g.tiles() as u32) as Cell;
                let before = z.at(who);
                let room = before == Some(cell) || z.room(cell);
                assert_eq!(z.try_put(who, cell), room);
                assert_eq!(z.at(who), if room { Some(cell) } else { before });
            }
        }
        for cell in g.all() {
            let on = z.on(cell);
            assert!(on.len() <= 2, "cap kept");
            let scan: Vec<Row> = rows
                .iter()
                .copied()
                .filter(|&r| z.at(r) == Some(cell))
                .collect();
            assert_eq!(on, scan);
            for radius in [0, 1, 4] {
                assert_eq!(z.near(cell, radius), z.near_by_scan(cell, radius));
                for metric in METRICS {
                    let want: Vec<Row> = rows
                        .iter()
                        .copied()
                        .filter(|&r| z.at(r).is_some_and(|c| g.dist(c, cell, metric) <= radius))
                        .collect();
                    assert_eq!(z.near_by(cell, radius, metric), want);
                }
            }
        }
    }
}

#[test]
fn schedule_pops_by_time_then_order_and_survives_take_and_put_back() {
    let mut rng = Rng::new(53);
    let mut s: Schedule<u32> = Schedule::default();
    let mut want: Vec<(i64, u32)> = Vec::new();
    for job in 0..300u32 {
        let t = rng.range(0, 40) as i64;
        s.at(t, job);
        want.push((t, job));
    }
    assert_eq!(s.issued(), 300);
    // 整批拿出再原样放回：排着的一模一样。
    let before = s.entries();
    let taken = s.take(|j| j % 3 == 0);
    assert!(taken.iter().all(|e| e.2 % 3 == 0));
    assert_eq!(s.len() + taken.len(), 300);
    for (t, seq, j) in taken {
        s.put_back(t, seq, j);
    }
    assert_eq!(s.entries(), before);
    // 同一时刻先放的先取（稳定排序就是参照）。
    want.sort_by_key(|&(t, _)| t);
    let mut got = Vec::new();
    let mut until = 0;
    while !s.is_empty() {
        while let Some(e) = s.pop_until(until) {
            assert!(e.0 <= until);
            got.push(e);
        }
        until += 1 + rng.range(0, 3) as i64;
    }
    assert_eq!(got, want);
}

#[test]
fn every_so_often_counts_like_stepping() {
    let mut rng = Rng::new(67);
    for _ in 0..300 {
        let every = 1 + rng.range(0, 9) as i64;
        let next = rng.range(-20, 20) as i64;
        let to = rng.range(-30, 60) as i64;
        let (mut n, mut at) = (0u64, next);
        while at <= to {
            n += 1;
            at += every;
        }
        assert_eq!(sched::missed(next, every, to), (n, at));
        let periods = [every, 1 + rng.range(0, 9) as i64];
        let t = rng.range(-30, 60) as i64;
        let first = (t + 1..).find(|&u| periods.iter().any(|&p| sched::due(p, u)));
        assert_eq!(sched::next_after(periods.into_iter(), t), first);
    }
}

#[test]
fn points_and_limits_never_overdraw() {
    let mut rng = Rng::new(71);
    for _ in 0..100 {
        let mut p = Points::full(rng.range(0, 5));
        let per = 1 + rng.below(3);
        let mut l: Limit<u8> = Limit::new(per);
        for _ in 0..30 {
            let n = rng.range(0, 4);
            let before = p.now;
            let paid = p.pay(n);
            assert_eq!(paid, before >= n);
            assert_eq!(p.now, if paid { before - n } else { before });
            assert!(p.now >= 0, "pay never overdraws");
            if rng.below(5) == 0 {
                p.gain(1);
            }
            if rng.below(7) == 0 {
                p.fill();
                assert_eq!(p.now, p.max);
            }
            let k = rng.below(3) as u8;
            let used = l.count(&k);
            let open = l.open(&k);
            assert_eq!(open, used < per);
            assert_eq!(l.take(k), open);
            assert_eq!(l.count(&k), used + open as u32);
            if rng.below(10) == 0 {
                l.clear();
                assert!((0..3).all(|k| l.count(&k) == 0));
            }
        }
    }
}

#[test]
fn stance_reads_both_ways_and_joins_always_hits_back() {
    let table = [
        Relation {
            a: 1,
            b: 2,
            is: Stance::Neutral,
        },
        Relation {
            a: 3,
            b: 3,
            is: Stance::Hostile,
        },
    ];
    for a in 0..5 {
        for b in 0..5 {
            let ab = sides::stance(Some(&a), Some(&b), &table);
            assert_eq!(ab, sides::stance(Some(&b), Some(&a), &table));
            let want = if (a, b) == (1, 2) || (a, b) == (2, 1) {
                Stance::Neutral
            } else if a == b && a != 3 {
                Stance::Friendly
            } else {
                Stance::Hostile
            };
            assert_eq!(ab, want, "{a} vs {b}");
        }
        assert_eq!(sides::stance(Some(&a), None, &table), Stance::Hostile);
        assert_eq!(sides::stance(None, Some(&a), &table), Stance::Hostile);
    }
    for bits in 0..8u8 {
        let s = Seen {
            party_fights: bits & 1 != 0,
            attacked: bits & 2 != 0,
            hostile_near: bits & 4 != 0,
        };
        for j in [
            Join::HostileNear,
            Join::InParty,
            Join::Attacked,
            Join::Never,
        ] {
            let joins = sides::joins(j, &s);
            if j == Join::Never {
                assert!(!joins);
            } else if s.attacked {
                assert!(joins, "{j:?}: attacked always hits back");
            }
        }
    }
}

/// 一群人：碰面就把知道的都说出去；知道得最多的（三件以上）去报信。
struct Crowd<P> {
    cast: Cast<u8, u8, u8, P>,
    noted: Vec<(Row, u8, Option<Row>)>,
}

impl<P: Stand> Life for Crowd<P> {
    type Fact = u8;
    type Act = u8;
    type Target = u8;
    type Place = P;
    fn cast(&self) -> &Cast<u8, u8, u8, P> {
        &self.cast
    }
    fn cast_mut(&mut self) -> &mut Cast<u8, u8, u8, P> {
        &mut self.cast
    }
    fn tells(&self, _from: Row, _to: Row, fact: u8) -> bool {
        fact != 0 // 0 是秘密，不往外说
    }
    fn noted(&mut self, _t: i64, who: Row, fact: u8, from: Option<Row>) {
        self.noted.push((who, fact, from));
    }
    fn choose(&self, t: i64, who: Row, current: Option<u8>) -> Option<Commit<u8, u8>> {
        let n = self.cast.lore.of(who).len() as u8;
        (n >= 3 && current.is_none_or(|c| c < n)).then_some(Commit {
            act: 1,
            target: 0,
            urgency: n,
            since: t,
        })
    }
}

#[test]
fn actors_tell_what_they_know_and_take_up_by_urgency() {
    let mut rng = Rng::new(83);
    let g = Grid { w: 6, h: 6 };
    let mut w = Crowd {
        cast: Cast::new(Zones::new(g, 3), 64),
        noted: Vec::new(),
    };
    let rows: Vec<Row> = (0..8)
        .map(|i| {
            let r = w.cast.push();
            w.cast.place.put(r, Some(i * 4));
            r
        })
        .collect();
    for t in 0..120i64 {
        let a = rows[rng.below(8) as usize];
        if rng.below(3) == 0 {
            let fact = rng.below(6) as u8;
            let knew = w.cast.knows(a, fact);
            assert_eq!(actor::see(&mut w, t, a, fact), !knew);
        } else {
            let b = rows[rng.below(8) as usize];
            if a == b {
                continue;
            }
            let (ka, kb): (Vec<u8>, Vec<u8>) = (
                w.cast.lore.of(a).iter().map(|h| h.fact).collect(),
                w.cast.lore.of(b).iter().map(|h| h.fact).collect(),
            );
            let woke = actor::meet(&mut w, t, a, b);
            // 碰面以后两人都知道对方说得出口的每一件。
            for (from, to, known) in [(a, b, &ka), (b, a, &kb)] {
                for &f in known.iter().filter(|&&f| f != 0) {
                    assert!(w.cast.knows(to, f), "{f} told by {from:?} to {to:?}");
                }
            }
            let new_b = ka.iter().filter(|&&f| f != 0 && !kb.contains(&f)).count();
            assert_eq!(woke.iter().filter(|&&r| r == b).count(), new_b);
        }
        for &r in &rows {
            let before = w.cast.agenda.urgency(r);
            let took = actor::rethink(&mut w, t, r);
            let now = w.cast.agenda.urgency(r);
            if took {
                assert!(
                    before.is_none_or(|u| now.unwrap() > u),
                    "only more urgent interrupts"
                );
            } else {
                assert_eq!(now, before);
            }
        }
    }
    // 记下的“从谁那里知道的”和见闻里的一致，而且每人每件只记一次。
    for &(who, fact, from) in &w.noted {
        assert_eq!(w.cast.lore.knows(who, fact).unwrap().from, from);
    }
    let mut seen = w.noted.iter().map(|&(r, f, _)| (r, f)).collect::<Vec<_>>();
    let n = seen.len();
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen.len(), n);
    // 秘密只有自己看见的人知道。
    for &r in &rows {
        if let Some(h) = w.cast.lore.knows(r, 0) {
            assert_eq!(h.from, None);
        }
    }
}

#[test]
fn lasts_take_away_exactly_what_no_longer_holds() {
    let mut rng = Rng::new(41);
    for _ in 0..300 {
        let n = 1 + rng.below(12) as usize;
        let now = rng.below(10);
        let boxes = 3;
        let table: Vec<Lasts> = (0..n)
            .map(|_| match rng.below(4) {
                0 => Lasts::Always,
                1 => Lasts::Until(rng.below(10)),
                2 => Lasts::WithHost(rng.below(n as u32 + 1)),
                _ => Lasts::WhileIn(rng.below(boxes)),
            })
            .collect();
        let gone0: Vec<bool> = (0..n).map(|_| rng.below(5) == 0).collect();
        let held: Vec<u32> = (0..n).map(|_| rng.below(boxes)).collect();
        let out = lasts::expired(&table, now, |i| gone0[i], |i, c| held[i] == c);
        // 笨办法：反复逐行判，直到不再变。
        let mut gone = gone0.clone();
        let mut taken = vec![false; n];
        loop {
            let mut fresh = false;
            for i in 0..n {
                if gone[i] {
                    continue;
                }
                let keep = match table[i] {
                    Lasts::Always => true,
                    Lasts::Until(t) => now <= t,
                    Lasts::WithHost(h) => (h as usize) < n && !gone[h as usize],
                    Lasts::WhileIn(c) => held[i] == c,
                };
                if !keep {
                    gone[i] = true;
                    taken[i] = true;
                    fresh = true;
                }
            }
            if !fresh {
                break;
            }
        }
        let want: Vec<usize> = (0..n).filter(|&i| taken[i]).collect();
        assert_eq!(
            out, want,
            "{table:?} now {now} gone {gone0:?} held {held:?}"
        );
        // 一直在的从不去掉；本来就不在的不重复去掉。
        for &i in &out {
            assert!(!table[i].is_always() && !gone0[i]);
        }
    }
}

#[test]
fn actors_without_a_map_hear_and_choose_the_same() {
    // 同一串看见、碰面、挑事，带站位和不带站位的角色表记下的见闻和承诺一样（站位只管谁在哪）。
    let mut rng = Rng::new(97);
    let g = Grid { w: 6, h: 6 };
    let mut placed = Crowd {
        cast: Cast::new(Zones::new(g, 3), 64),
        noted: Vec::new(),
    };
    let mut bare = Crowd {
        cast: Cast::new((), 64),
        noted: Vec::new(),
    };
    let rows: Vec<Row> = (0..6)
        .map(|i| {
            let r = placed.cast.push();
            placed.cast.place.put(r, Some(i * 5));
            assert_eq!(bare.cast.push(), r);
            r
        })
        .collect();
    assert_eq!(bare.cast.len(), rows.len());
    for t in 0..80i64 {
        let a = rows[rng.below(6) as usize];
        let b = rows[rng.below(6) as usize];
        let fact = rng.below(5) as u8;
        match rng.below(3) {
            0 => assert_eq!(
                actor::see(&mut placed, t, a, fact),
                actor::see(&mut bare, t, a, fact)
            ),
            1 if a != b => assert_eq!(
                actor::meet(&mut placed, t, a, b),
                actor::meet(&mut bare, t, a, b)
            ),
            _ => assert_eq!(
                actor::rethink(&mut placed, t, a),
                actor::rethink(&mut bare, t, a)
            ),
        }
    }
    assert_eq!(placed.noted, bare.noted);
    assert_eq!(placed.cast.lore, bare.cast.lore);
    assert_eq!(placed.cast.agenda, bare.cast.agenda);
}

/// 一张牌：每个标签是不是盖面上的、是不是暗的，看的人认不认得、知道哪些暗标签的来历。
struct Card {
    cover: u32,
    secret: u32,
    knows_what: bool,
    knows: u32,
}

impl Sight<u8> for Card {
    fn cover(&self, t: u8) -> bool {
        self.cover >> t & 1 == 1
    }
    fn secret(&self, t: u8) -> bool {
        self.secret >> t & 1 == 1
    }
    fn knows_what(&self) -> bool {
        self.knows_what
    }
    fn knows_tag(&self, t: u8) -> bool {
        self.knows >> t & 1 == 1
    }
}

#[test]
fn face_down_shows_only_the_cover_until_known() {
    let mut rng = Rng::new(59);
    for _ in 0..500 {
        let c = Card {
            cover: rng.below(1 << 16),
            secret: rng.below(1 << 16),
            knows_what: rng.below(2) == 0,
            knows: rng.below(1 << 16),
        };
        let tags: Vec<u8> = (0..rng.below(10)).map(|_| rng.below(16) as u8).collect();
        let up = reveal::shown(&tags, Face::Up, &c);
        let down = reveal::shown(&tags, Face::Covered, &c);
        for &t in &tags {
            // 朝上：明的都看得出，暗的看来历。
            assert_eq!(
                reveal::shows(t, Face::Up, &c),
                !c.secret(t) || c.knows_tag(t)
            );
        }
        if c.knows_what {
            assert_eq!(down, up, "认得的盖牌和朝上一样");
        } else {
            let cover: Vec<u8> = tags.iter().copied().filter(|&t| c.cover(t)).collect();
            assert_eq!(down, cover, "盖着只露盖面");
        }
        // 看得出的是原来的子序列。
        let mut it = tags.iter();
        assert!(up.iter().all(|t| it.any(|x| x == t)));
        assert_eq!(Face::Up.flip().flip(), Face::Up);
    }
}

#[test]
fn pools_pay_all_or_nothing_and_refill_their_own_way() {
    let mut rng = Rng::new(71);
    let refills = [Refill::Full, Refill::Add(1), Refill::Keep];
    for _ in 0..300 {
        let mut p: Pools<u8> = Pools::default();
        let how: Vec<Refill> = (0..3).map(|_| refills[rng.below(3) as usize]).collect();
        for k in 0..3u8 {
            p.set(k, Points::full(rng.below(5) as i32), how[k as usize]);
        }
        let before = p.clone();
        // 第 3 种没有，写到它就付不起。
        let cost: Vec<(u8, i32)> = (0..rng.below(4))
            .map(|_| (rng.below(4) as u8, rng.below(3) as i32))
            .collect();
        let need = |k: u8| -> i32 { cost.iter().filter(|(x, _)| *x == k).map(|&(_, n)| n).sum() };
        let ok = cost
            .iter()
            .all(|&(k, _)| p.get(k).is_some_and(|q| q.now >= need(k)));
        assert_eq!(p.can_pay(&cost), ok);
        assert_eq!(p.pay(&cost), ok);
        for k in 0..3u8 {
            let paid = if ok { need(k) } else { 0 };
            assert_eq!(p.get(k).unwrap().now, before.get(k).unwrap().now - paid);
        }
        let spent = p.clone();
        p.refill();
        for k in 0..3u8 {
            let (was, max) = (spent.get(k).unwrap().now, spent.get(k).unwrap().max);
            let want = match how[k as usize] {
                Refill::Full => max,
                Refill::Add(n) => (was + n).min(max),
                Refill::Keep => was,
            };
            assert_eq!(p.get(k).unwrap().now, want, "{:?}", how[k as usize]);
        }
    }
}

/// 连锁的小游戏：每一环是（编号、哪一方、速度）。各方随机响应，每方一条连锁里最多响应三次。
/// 结算时对照自己记的“还没结算的环”，看结算的是不是按选的顺序排第一的那一环。
struct Duel {
    rng: Rng,
    sides: usize,
    order: Resolve,
    next: u32,
    used: Limit<usize>,
    pending: Vec<(u32, usize, i64)>,
    added: usize,
    resolved: usize,
    /// 每次问响应时问的是哪一方，问完有没有加一环。
    asks: Vec<(usize, bool)>,
}

impl Links<(u32, usize, i64)> for Duel {
    fn sides(&self) -> usize {
        self.sides
    }
    fn respond(&mut self, side: usize, chain: &[(u32, usize, i64)]) -> Option<(u32, usize, i64)> {
        assert_eq!(chain, &self.pending[..]);
        let yes = self.rng.below(3) == 0 && self.used.take(side);
        self.asks.push((side, yes));
        if !yes {
            return None;
        }
        self.next += 1;
        let l = (self.next, side, self.rng.below(4) as i64);
        self.pending.push(l);
        self.added += 1;
        Some(l)
    }
    fn rank(&self, l: &(u32, usize, i64)) -> i64 {
        l.2
    }
    fn resolve(&mut self, l: (u32, usize, i64)) {
        let p = &self.pending;
        let want = match self.order {
            Resolve::LastFirst => p.len() - 1,
            Resolve::FirstFirst => 0,
            Resolve::Ranked => {
                let top = p.iter().map(|x| x.2).max().unwrap();
                p.iter().position(|x| x.2 == top).unwrap()
            }
        };
        assert_eq!(l, p[want], "{:?}", self.order);
        self.pending.remove(want);
        self.resolved += 1;
    }
}

#[test]
fn a_chain_resolves_every_link_once_in_the_chosen_order() {
    for seed in 0..200u64 {
        for order in [Resolve::LastFirst, Resolve::FirstFirst, Resolve::Ranked] {
            let sides = 2 + (seed % 2) as usize;
            let mut d = Duel {
                rng: Rng::new(seed),
                sides,
                order,
                next: 1,
                used: Limit::new(3),
                pending: vec![(1, 0, 1)],
                added: 1,
                resolved: 0,
                asks: Vec::new(),
            };
            let mut c = Stack::new(order);
            c.push((1, 0, 1));
            let done = c.run(&mut d, 1);
            // 每一环结算一次，限次照算。
            assert!(c.is_empty() && d.pending.is_empty());
            assert_eq!((done, d.resolved), (d.added, d.added));
            assert!(d.added <= 1 + 3 * sides);
            // 一轮响应要各方连着都不响应才停：每次结算前，紧挨着的那几次问是各方各一次、都没加。
            let mut quiet = 0;
            for &(_, yes) in &d.asks {
                quiet = if yes { 0 } else { quiet + 1 };
            }
            assert!(quiet >= sides);
        }
    }
}

#[test]
fn cascade_is_breadth_first_and_cuts_exactly_past_the_cap() {
    let mut rng = Rng::new(11);
    for _ in 0..200 {
        // 随机的一棵“谁引出谁”：事件 i 引出 kids[i] 里的那些（编号都比 i 大）。
        let n = 1 + rng.below(40) as usize;
        let kids: Vec<Vec<usize>> = (0..n)
            .map(|i| (i + 1..n).filter(|_| rng.chance_bp(1500)).collect())
            .collect();
        let cap = 1 + rng.below(5);
        // 笨办法：一层层展开，留下层数不超过上限的，数被截掉的。
        let mut want = Vec::new();
        let mut want_cut = 0;
        let mut level = vec![0usize];
        for d in 1.. {
            if level.is_empty() {
                break;
            }
            let mut next = Vec::new();
            for &e in &level {
                if d > cap {
                    want_cut += 1;
                    continue;
                }
                want.push((e, d));
                next.extend(kids[e].iter().copied());
            }
            level = next;
        }
        struct Tree<'k> {
            c: Cascade<usize>,
            kids: &'k [Vec<usize>],
            got: Vec<(usize, u32)>,
        }
        impl Chained<usize> for Tree<'_> {
            fn cascade(&mut self) -> &mut Cascade<usize> {
                &mut self.c
            }
            fn handle(&mut self, e: usize) {
                self.got.push((e, self.c.depth()));
                for &k in &self.kids[e] {
                    self.c.emit(k);
                }
            }
        }
        let mut t = Tree {
            c: Cascade::new(cap),
            kids: &kids,
            got: Vec::new(),
        };
        chain::emit(&mut t, 0);
        assert_eq!(t.got, want);
        assert_eq!(t.c.cut(), want_cut);
    }
}

/// 一群随机的人：各自的阵营（可能没有）、量、是不是首领、该不该先打。
struct Folk {
    side: Vec<Option<u8>>,
    table: Vec<Relation<u8>>,
    w: Vec<i64>,
    lord: Vec<bool>,
    front: Vec<bool>,
}

impl sides::Crowd<usize> for Folk {
    fn stance(&self, me: usize, o: usize) -> Stance {
        sides::stance(self.side[me].as_ref(), self.side[o].as_ref(), &self.table)
    }
    fn weight(&self, t: usize) -> i64 {
        self.w[t]
    }
    fn lord(&self, t: usize) -> bool {
        self.lord[t]
    }
    fn front(&self, t: usize) -> bool {
        self.front[t]
    }
}

#[test]
fn aim_matches_looking_one_by_one() {
    let mut rng = Rng::new(5);
    for _ in 0..300 {
        let n = 1 + rng.below(8) as usize;
        let f = Folk {
            side: (0..n)
                .map(|_| rng.chance_bp(8000).then(|| rng.below(3) as u8))
                .collect(),
            table: vec![Relation {
                a: 0,
                b: 1,
                is: [Stance::Neutral, Stance::Friendly, Stance::Hostile][rng.below(3) as usize],
            }],
            w: (0..n).map(|_| rng.below(4) as i64).collect(),
            lord: (0..n).map(|_| rng.chance_bp(2000)).collect(),
            front: (0..n).map(|_| rng.chance_bp(2000)).collect(),
        };
        let crowd: Vec<usize> = (0..n).collect();
        let me = rng.below(n as u32) as usize;
        let foes: Vec<usize> = crowd
            .iter()
            .copied()
            .filter(|&t| t != me && f.stance(me, t) == Stance::Hostile)
            .collect();
        let allies: Vec<usize> = crowd
            .iter()
            .copied()
            .filter(|&t| t == me || f.stance(me, t) == Stance::Friendly)
            .collect();
        let a = |w| sides::aim(w, me, &crowd, &f);
        assert_eq!(a(Aim::Me), [me]);
        assert_eq!(a(Aim::Foe), foes);
        assert_eq!(a(Aim::Ally), allies);
        assert!(allies.iter().all(|t| !foes.contains(t)));
        let or_first = |p: &dyn Fn(usize) -> bool| -> Vec<usize> {
            foes.iter()
                .copied()
                .find(|&t| p(t))
                .or(foes.first().copied())
                .into_iter()
                .collect()
        };
        assert_eq!(a(Aim::Front), or_first(&|t| f.front[t]));
        assert_eq!(a(Aim::Lord), or_first(&|t| f.lord[t]));
        assert_eq!(
            a(Aim::Last),
            foes.last().copied().into_iter().collect::<Vec<_>>()
        );
        let top = foes
            .iter()
            .copied()
            .max_by_key(|&t| (f.w[t], std::cmp::Reverse(t)));
        assert_eq!(a(Aim::Top), top.into_iter().collect::<Vec<_>>());
    }
}

#[test]
fn countdowns_fire_by_elapsed_time_however_the_steps_are_cut() {
    let mut rng = Rng::new(9);
    for _ in 0..300 {
        let every = 1 + rng.below(50) as i64;
        let first = 1 + rng.below(60) as i64;
        let (mut carry, mut fresh) = (Countdown::new(first), Countdown::new(first));
        let (mut t, mut n_carry, mut n_fresh) = (0i64, 0u64, 0u64);
        for _ in 0..rng.below(40) {
            let dt = rng.below(30) as i64;
            t += dt;
            n_carry += carry.run_carry(dt, every);
            if fresh.run(dt) {
                n_fresh += 1;
                fresh.reload(every);
            }
        }
        // 第一次在 first，以后每隔 every：到 t 为止到了几次。
        let want = if t < first {
            0
        } else {
            ((t - first) / every + 1) as u64
        };
        assert_eq!(n_carry, want);
        assert!(n_fresh <= n_carry);
    }
}

#[test]
fn ratios_floor_the_exact_product() {
    let mut rng = Rng::new(13);
    for _ in 0..2000 {
        let x = rng.next_u64() as i64 >> rng.below(64);
        let r = Ratio(rng.range(-40_000, 40_000) as i64);
        let exact = x as i128 * r.0 as i128;
        let one = ratio::ONE as i128;
        let got = r.of(x) as i128;
        if got != i64::MAX as i128 && got != i64::MIN as i128 {
            assert!(got * one <= exact && exact < (got + 1) * one, "{x} {r:?}");
        }
        assert!((0..=1).contains(&(r.of_round(x) as i128 - got)));
        let n = rng.below(12);
        let small = Ratio(rng.range(5_000, 15_000) as i64);
        assert_eq!(small.pow(n + 1), small.pow(n).then(small));
    }
}

/// 和“另一个量的几成”比：整数 `v` 不超过 `m × x` 当且仅当不超过它向下取整（`x.of(m)`）；
/// 小于它当且仅当小于向上取整。所以条件式不用除法，和先乘出来再比整数的结果一样。
#[test]
fn comparing_with_a_part_agrees_with_the_product() {
    use std::cmp::Ordering;
    let mut rng = Rng::new(29);
    for _ in 0..5000 {
        let m = rng.next_u64() as i64 >> rng.below(64);
        let x = Ratio(rng.range(-40_000, 40_000) as i64);
        let floor = x.of(m);
        if floor == i64::MAX || floor == i64::MIN {
            continue;
        }
        let v = floor + rng.range(-3, 4) as i64;
        let o = x.cmp_part(v, m);
        assert_eq!(o != Ordering::Greater, v <= floor, "{v} {m} {x:?}");
        let exact = (m as i128 * x.0 as i128) % ratio::ONE as i128 == 0;
        assert_eq!(o == Ordering::Equal, exact && v == floor, "{v} {m} {x:?}");
        let text = format!(
            "\"{}{}.{:04}\"",
            if x.0 < 0 { "-" } else { "" },
            x.0.abs() / ratio::ONE,
            x.0.abs() % ratio::ONE
        );
        assert_eq!(serde_json::from_str::<Ratio>(&text).unwrap(), x, "{text}");
    }
}

/// 标签袋对照笨办法：0..12 号标签，上限 1..4，4..8 号分两组互斥，偶数号翻页抄给它加 12。
#[test]
fn a_tag_bag_matches_the_naive_table() {
    use std::collections::BTreeMap;
    struct R;
    impl TagRules for R {
        fn cap(&self, t: u32) -> i32 {
            (t % 4 + 1) as i32
        }
        fn group(&self, t: u32) -> Option<u32> {
            (4..8).contains(&t).then_some(t / 6)
        }
        fn prev(&self, t: u32) -> Option<u32> {
            (t < 12 && t % 2 == 0).then_some(t + 12)
        }
    }
    let mut rng = Rng::new(31);
    for _ in 0..300 {
        let mut b = Bag::new();
        let mut naive: BTreeMap<u32, i32> = BTreeMap::new();
        for _ in 0..60 {
            let t = rng.below(12);
            let n = rng.range(-1, 5) as i32;
            match rng.below(4) {
                0 | 1 => {
                    let a = b.add(&R, t, n);
                    if n > 0 {
                        let mut out = None;
                        if let Some(g) = R.group(t) {
                            let k = naive
                                .keys()
                                .copied()
                                .find(|&k| k != t && R.group(k) == Some(g));
                            if let Some(k) = k {
                                out = Some((k, naive.remove(&k).unwrap()));
                            }
                        }
                        let was = naive.get(&t).copied().unwrap_or(0);
                        let now = (was + n).min(R.cap(t));
                        naive.insert(t, now);
                        assert_eq!((a.now, a.over, a.out), (now, was + n - now, out));
                    }
                }
                2 => {
                    let was = naive.get(&t).copied().unwrap_or(0);
                    let got = b.take(t, n);
                    let want = if n > 0 { n.min(was) } else { 0 };
                    assert_eq!(got, want);
                    if was - want == 0 {
                        naive.remove(&t);
                    } else {
                        naive.insert(t, was - want);
                    }
                }
                _ => {
                    let tags: Vec<u32> = (0..12).collect();
                    let before = naive.clone();
                    b.page(&R, &tags);
                    for t in tags {
                        if let Some(p) = R.prev(t) {
                            match before.get(&t) {
                                Some(&n) => naive.insert(p, n.min(R.cap(p))),
                                None => naive.remove(&p),
                            };
                        }
                    }
                }
            }
            let got: Vec<(u32, i32)> = b.iter().collect();
            let want: Vec<(u32, i32)> = naive.iter().map(|(&k, &v)| (k, v)).collect();
            assert_eq!(got, want);
            assert!(got.windows(2).all(|w| w[0].0 < w[1].0));
            assert!(got.iter().all(|&(t, n)| 1 <= n && n <= R.cap(t)));
            for g in 0..2 {
                assert!(b.keys().filter(|&k| R.group(k) == Some(g)).count() <= 1);
            }
        }
        let s = serde_json::to_string(&b).unwrap();
        assert_eq!(serde_json::from_str::<Bag>(&s).unwrap(), b);
    }
}

/// 档位的小局：几个人各有一个量（上限 100），线在 25、50（不含等号）和 80（含等号）；
/// 档 0..3 的标签是 10..13（同一个互斥组），档 3 不带标签。
mod banding {
    use super::*;

    pub struct R;
    impl TagRules for R {
        fn cap(&self, _: u32) -> i32 {
            1
        }
        fn group(&self, t: u32) -> Option<u32> {
            (10..14).contains(&t).then_some(0)
        }
    }

    pub const TAGS: [Option<u32>; 4] = [Some(10), Some(11), Some(12), None];

    pub fn scale(back: bool) -> Scale {
        let line = |n: i64, incl: bool, b: i64| Line {
            at: At::Part(Ratio(n * 100)),
            incl,
            back: back.then_some(At::Part(Ratio(b * 100))),
        };
        Scale {
            lines: vec![line(25, false, 20), line(50, false, 45), line(80, true, 75)],
        }
    }

    /// 一件事：谁、改多少。跨档的事是 `cross` 为真。
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Ev {
        pub who: usize,
        pub d: i64,
        pub cross: Option<(u8, u8)>,
    }

    pub struct Game {
        pub v: Vec<i64>,
        pub band: Vec<u8>,
        pub bags: Vec<Bag>,
        pub scale: Scale,
        pub bands: Bands<usize>,
        pub rng: Rng,
        pub log: Vec<(Ev, u32)>,
        /// 这件事里每人写之前的档、写了没有（对照用）。
        pub first: Vec<Option<u8>>,
        pub c: Cascade<Ev>,
    }

    impl Game {
        pub fn new(n: usize, seed: u64, back: bool, cap: u32) -> Game {
            let scale = scale(back);
            let mut g = Game {
                v: vec![100; n],
                band: vec![0; n],
                bags: vec![Bag::new(); n],
                scale,
                bands: Bands::new(),
                rng: Rng::new(seed),
                log: Vec::new(),
                first: vec![None; n],
                c: Cascade::new(cap),
            };
            for i in 0..n {
                let b = g.scale.band(100, 100, 0);
                band::swap(&mut g.bags[i], &R, &TAGS, 0, b);
                g.bands.wrote(i, 0, b);
                g.band[i] = b;
            }
            g.bands.settle(|_| {});
            g
        }

        /// 唯一的写入口：改数、夹取、判档、换标签、记一笔。
        pub fn write(&mut self, who: usize, d: i64) {
            let was = self.band[who];
            self.first[who].get_or_insert(was);
            self.v[who] = (self.v[who] + d).clamp(0, 100);
            let now = self.scale.band(self.v[who], 100, was);
            if self.bands.wrote(who, was, now) {
                band::swap(&mut self.bags[who], &R, &TAGS, was, now);
            }
            self.band[who] = now;
            self.check(who);
        }

        pub fn check(&self, who: usize) {
            let b = self.band[who];
            let tags: Vec<u32> = self.bags[who].keys().collect();
            let want: Vec<u32> = TAGS[b as usize].into_iter().collect();
            assert_eq!(tags, want, "tags follow the band");
        }
    }

    impl Chained<Ev> for Game {
        fn cascade(&mut self) -> &mut Cascade<Ev> {
            &mut self.c
        }

        fn handle(&mut self, e: Ev) {
            self.log.push((e, self.c.depth()));
            if e.cross.is_some() {
                // 跨档的反应：有时把量往回拨（制造来回）。
                if self.rng.below(2) == 0 {
                    let d = self.rng.range(-30, 31) as i64;
                    self.write(e.who, d);
                }
                return;
            }
            for _ in 0..self.rng.below(4) {
                let d = self.rng.range(-40, 41) as i64;
                self.write(e.who, d);
            }
            for _ in 0..self.rng.below(3) {
                let who = self.rng.below(self.v.len() as u32) as usize;
                let d = self.rng.range(-20, 21) as i64;
                self.c.emit(Ev {
                    who,
                    d,
                    cross: None,
                });
            }
        }

        fn settle(&mut self) {
            let mut out: Vec<Crossed<usize>> = Vec::new();
            self.bands.settle(|x| out.push(x));
            // 交出的正好是首尾档不同的，一人一件，到的是现在的档，按人排。
            let mut want = Vec::new();
            for (who, f) in self.first.iter_mut().enumerate() {
                if let Some(from) = f.take() {
                    if from != self.band[who] {
                        want.push(Crossed {
                            key: who,
                            from,
                            to: self.band[who],
                        });
                    }
                }
            }
            assert_eq!(out, want);
            let mut again = 0;
            self.bands.settle(|_| again += 1);
            assert_eq!(again, 0, "settling twice gives nothing");
            for x in out {
                self.c.emit(Ev {
                    who: x.key,
                    d: 0,
                    cross: Some((x.from, x.to)),
                });
            }
        }
    }
}

#[test]
fn bands_report_the_net_crossing_after_each_event() {
    use banding::*;
    for seed in 0..200 {
        let cap = 1 + (seed % 5) as u32;
        let mut g = Game::new(4, seed, seed % 3 == 0, cap);
        for _ in 0..30 {
            // 顶层一段：先写几下，再发一件“打中了”。
            let who = g.rng.below(4) as usize;
            for _ in 0..g.rng.below(3) {
                let d = g.rng.range(-50, 51) as i64;
                g.write(who, d);
            }
            chain::emit(
                &mut g,
                Ev {
                    who,
                    d: 0,
                    cross: None,
                },
            );
            assert!(!g.c.busy());
            assert!(g.log.iter().all(|&(_, d)| d >= 1 && d <= cap));
            for i in 0..4 {
                g.check(i);
                assert_eq!(g.band[i], g.scale.band(g.v[i], 100, g.band[i]));
            }
        }
        // 跨档的事总是比引它的深一层：日志里第 d 层的跨档前面一定有第 d - 1 层的事。
        for (k, &(e, d)) in g.log.iter().enumerate() {
            if e.cross.is_some() && d > 1 {
                assert!(g.log[..k].iter().any(|&(_, dd)| dd == d - 1));
            }
        }
        // 同种子再跑一遍，一模一样。
        let mut h = Game::new(4, seed, seed % 3 == 0, cap);
        for _ in 0..30 {
            let who = h.rng.below(4) as usize;
            for _ in 0..h.rng.below(3) {
                let d = h.rng.range(-50, 51) as i64;
                h.write(who, d);
            }
            chain::emit(
                &mut h,
                Ev {
                    who,
                    d: 0,
                    cross: None,
                },
            );
        }
        assert_eq!(g.log, h.log);
        assert_eq!(g.c.cut(), h.c.cut());
    }
}

/// 带回线时，在回线和线之间来回动永远不换档、不报。
#[test]
fn hysteresis_never_reports_between_the_lines() {
    let s = banding::scale(true);
    let mut rng = Rng::new(5);
    let mut b = Bands::new();
    // 从 60 出发（档 2），在 46..=79 之间乱动：线 50 的回线是 45，线 80 还没到。
    let mut band = s.band(60, 100, 0);
    assert_eq!(band, 2);
    for _ in 0..1000 {
        let v = rng.range(46, 79) as i64;
        let now = s.band(v, 100, band);
        assert!(!b.wrote(0u8, band, now));
        band = now;
        b.settle(|_| panic!("no crossing between the lines"));
    }
}

#[test]
fn carrying_in_pieces_equals_carrying_at_once() {
    use engine::kernel::ratio::Carry;
    let mut rng = Rng::new(41);
    for _ in 0..2000 {
        let den = rng.range(1, 10_000) as i64;
        let start = rng.range(0, den as i32 - 1) as i64;
        let parts: Vec<i64> = (0..rng.below(20))
            .map(|_| rng.range(-5_000, 50_000) as i64)
            .collect();
        let mut once = Carry { rem: start };
        let all = once.take(parts.iter().sum(), den);
        let mut piece = Carry { rem: start };
        let got: i64 = parts.iter().map(|&p| piece.take(p, den)).sum();
        assert_eq!((got, piece), (all, once));
        assert!((0..den).contains(&piece.rem));
    }
}
