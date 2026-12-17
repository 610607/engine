//! 炼药锅：用标签池（`rules::pool`）搭的小游戏，证明它不认识提需求的那个游戏。
//!
//! 几口锅，往里投药材（标签和层数）。配方表：两味药在同一口锅里相遇就起变化——有的吃掉一味、
//! 生出另一味，有的翻倍，有的只是“同在时药性稳定”。出锅时按锅里剩下的东西算分。
//! 游戏自己的效果只有一样：起变化时冒的烟（按消耗前的层数算）。
//!
//! 另有性质测试：随便一张表、随便一串投料，层数总在 0 到上限之间，嵌套归零，同样的输入两遍
//! 结果逐条相同；照着报上来的每一次层数变化另记一本账，和袋子永远一样。

use engine::kernel::rng::Rng;
use engine::rules::pool::{self, Done, Host, How, Nest, Row, Table, When};
use engine::rules::ratio::Ratio;
use engine::rules::tags::Bag;
use engine::rules::uses::Uses;

const MOSS: u32 = 0;
const SALT: u32 = 1;
const EMBER: u32 = 2;
const DEW: u32 = 3;
const CAP: i32 = 9;

struct Kitchen {
    pots: Vec<Bag>,
    /// 盖了盖的锅不收料。
    lidded: Vec<bool>,
    nest: Nest<usize>,
    smoke: i64,
    /// 学徒的手艺：每口锅每种变化头一回不耗料。
    deft: bool,
    firsts: Uses<(usize, u32)>,
    cut: u32,
    log: Vec<(usize, u32, Done)>,
    /// 每口锅照着报上来的变化另记的一本账。
    ledger: Vec<Bag>,
}

impl Host for Kitchen {
    type Who = usize;
    type Note = ();
    type Carry = i64;
    fn nest(&mut self) -> &mut Nest<usize> {
        &mut self.nest
    }
    fn nest_cap(&self) -> u32 {
        4
    }
    fn cut(&mut self) {
        self.cut += 1;
    }
    fn moved(&mut self, pot: usize, tag: u32, was: i32, now: i32, _: How) {
        assert_eq!(self.ledger[pot].n(tag), was);
        assert_ne!(was, now);
        self.ledger[pot].drain(tag);
        if now > 0 {
            self.ledger[pot].add(&Loose, tag, now);
        }
    }
    fn alive(&self, pot: usize) -> bool {
        !self.lidded[pot]
    }
    fn bag(&mut self, pot: usize) -> Option<&mut Bag> {
        self.pots.get_mut(pot)
    }
    fn cap(&self, _: u32) -> i32 {
        CAP
    }
    fn free(&mut self, pot: usize, row: u32) -> bool {
        self.deft && self.firsts.take(1, (pot, row))
    }
    fn before(&mut self, pot: usize, _: u32) -> i64 {
        self.pots[pot].iter().map(|(_, n)| n as i64).sum()
    }
    fn after(&mut self, _: usize, _: u32, _: Done, puff: &mut i64) {
        self.smoke += *puff;
    }
    fn fired(&mut self, pot: usize, row: u32, done: Done, _: Option<i64>) {
        self.log.push((pot, row, done));
    }
}

struct Loose;
impl engine::rules::tags::TagRules for Loose {
    fn cap(&self, _: u32) -> i32 {
        CAP
    }
}

fn kitchen(pots: usize, deft: bool) -> Kitchen {
    Kitchen {
        pots: vec![Bag::new(); pots],
        lidded: vec![false; pots],
        nest: Nest::default(),
        smoke: 0,
        deft,
        firsts: Uses::default(),
        cut: 0,
        log: Vec::new(),
        ledger: vec![Bag::new(); pots],
    }
}

/// 苔遇火：苔烧光，多两层火。火遇露：火灭，至少留一层露。盐遇露：露翻倍。苔和盐同在：稳定。
fn recipes() -> Table {
    Table::new(vec![
        Row {
            eat: Some(MOSS),
            add: vec![(EMBER, 2)],
            ..Row::new((MOSS, 1), (EMBER, 1), When::Gain)
        },
        Row {
            eat: Some(EMBER),
            floor: vec![(DEW, 1)],
            sub: vec![(DEW, 2)],
            ..Row::new((EMBER, 3), (DEW, 1), When::Gain)
        },
        Row {
            eat: Some(SALT),
            mul: vec![(DEW, Ratio(20_000))],
            ..Row::new((SALT, 1), (DEW, 1), When::Gain)
        },
        Row::new((MOSS, 1), (SALT, 1), When::While),
    ])
}

#[test]
fn a_brew_follows_the_recipe_order() {
    let t = recipes();
    let mut k = kitchen(2, false);
    pool::gain(&mut k, &t, 0, DEW, 2, None);
    pool::gain(&mut k, &t, 0, EMBER, 1, None);
    assert!(k.log.is_empty(), "火不到三层，不灭");
    // 投苔：烧光，火到三层，碰上露就灭。保底在减之前办，露两层减两层，没了。
    pool::gain(&mut k, &t, 0, MOSS, 1, None);
    assert_eq!(k.log.iter().map(|l| l.1).collect::<Vec<_>>(), [1, 0]);
    assert_eq!(k.pots[0].iter().collect::<Vec<_>>(), []);
    assert_eq!(k.smoke, 5 + 4, "各按消耗前锅里的层数");
    // 另一口锅各管各的。
    pool::gain(&mut k, &t, 1, MOSS, 1, None);
    pool::gain(&mut k, &t, 1, SALT, 1, None);
    assert_eq!(k.log.last().unwrap().1, 3);
    assert!(t.row(3).met(&k.pots[1]));
    k.lidded[1] = true;
    assert_eq!(pool::gain(&mut k, &t, 1, DEW, 1, None), 0, "盖了盖不收料");
}

#[test]
fn a_deft_hand_keeps_the_first_ingredient() {
    let t = recipes();
    let mut k = kitchen(1, true);
    pool::gain(&mut k, &t, 0, DEW, 2, None);
    pool::gain(&mut k, &t, 0, SALT, 1, None);
    assert_eq!((k.pots[0].n(SALT), k.pots[0].n(DEW)), (1, 4));
    assert!(k.log[0].2.free && k.log[0].2.eaten.is_none());
    // 盐还在，但只有新投的料才引出变化；再投一撮盐，这回照常耗掉。
    pool::gain(&mut k, &t, 0, SALT, 1, None);
    assert_eq!((k.pots[0].n(SALT), k.pots[0].n(DEW)), (0, 8));
    assert_eq!(k.log[1].2.eaten, Some((SALT, 2)));
}

fn random_table(rng: &mut Rng) -> Table {
    let pick = |rng: &mut Rng| (rng.below(5), rng.range(1, 4));
    let some = |rng: &mut Rng, hi: i32| -> Vec<(u32, i32)> {
        (0..rng.below(3))
            .map(|_| (rng.below(5), rng.range(1, hi)))
            .collect()
    };
    let rows = (0..rng.range(1, 7))
        .map(|_| {
            let when = if rng.below(4) == 0 {
                When::While
            } else {
                When::Gain
            };
            Row {
                eat: (rng.below(2) == 0).then(|| rng.below(5)),
                floor: some(rng, 3),
                sub: some(rng, 4),
                mul: (0..rng.below(2))
                    .map(|_| (rng.below(5), Ratio(rng.range(5_000, 30_000) as i64)))
                    .collect(),
                add: some(rng, 4),
                ..Row::new(pick(rng), pick(rng), when)
            }
        })
        .collect();
    let mut t = Table::new(rows);
    t.recheck = rng.below(2) == 0;
    t.no_repeat = rng.below(2) == 0;
    t
}

#[test]
fn any_table_stays_in_bounds_and_replays_the_same() {
    for seed in 0..300 {
        let mut rng = Rng::new(seed);
        let t = random_table(&mut rng);
        let throws: Vec<(usize, u32, i32)> = (0..60)
            .map(|_| (rng.below(3) as usize, rng.below(5), rng.range(-1, 6)))
            .collect();
        let run = || {
            let mut k = kitchen(3, seed % 2 == 0);
            for &(pot, tag, n) in &throws {
                let before = k.pots[pot].n(tag);
                let got = if n == 5 {
                    -pool::take(&mut k, pot, tag, 2)
                } else {
                    pool::gain(&mut k, &t, pot, tag, n, None)
                };
                assert!(got <= n.max(0) && before + got <= CAP && before + got >= 0);
                assert_eq!(k.ledger, k.pots, "报上来的变化和袋子对不上");
                assert_eq!(k.nest.depth(), 0);
                for b in &k.pots {
                    assert!(b.iter().all(|(_, n)| (1..=CAP).contains(&n)));
                }
            }
            (k.pots, k.log, k.smoke, k.cut)
        };
        assert_eq!(run(), run(), "种子 {seed}");
    }
}

/// 提到某个标签的行就是逐行看出来的那些，按表的先后、不重复。
#[test]
fn the_index_lists_rows_that_mention_a_tag() {
    for seed in 0..100 {
        let t = random_table(&mut Rng::new(seed));
        for tag in 0..6 {
            let plain: Vec<u32> = (0..t.rows().len() as u32)
                .filter(|&i| t.row(i).a.0 == tag || t.row(i).b.0 == tag)
                .collect();
            assert_eq!(t.about(tag), plain);
        }
    }
}
