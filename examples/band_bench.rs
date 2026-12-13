//! 档位和查档的开销（#1）：`cargo run --profile fast --example band_bench`。
//! 一百个人各一个量，三条线；每件事写三次、一半引出一件事，办完查档。和不判档、不查档的同样一串比
//! （跨档只数不发，两边办的事一样多）。
use engine::kernel::ratio::Ratio;
use engine::kernel::rng::Rng;
use engine::rules::band::{self, At, Bands, Line, Scale};
use engine::rules::chain::{self, Cascade, Chained};
use engine::rules::tags::{Bag, TagRules};
use std::time::Instant;

struct R;
impl TagRules for R {
    fn cap(&self, _: u32) -> i32 {
        1
    }
    fn group(&self, t: u32) -> Option<u32> {
        (t < 4).then_some(0)
    }
}
const TAGS: [Option<u32>; 4] = [Some(0), Some(1), Some(2), None];

struct G {
    v: Vec<i64>,
    band: Vec<u8>,
    bags: Vec<Bag>,
    scale: Scale,
    bands: Bands<u32>,
    rng: Rng,
    banded: bool,
    sum: i64,
    crossed: u64,
    c: Cascade<u32>,
}

impl G {
    fn write(&mut self, who: usize, d: i64) {
        self.v[who] = (self.v[who] + d).clamp(0, 1000);
        if self.banded {
            let was = self.band[who];
            let now = self.scale.band(self.v[who], 1000, was);
            if self.bands.wrote(who as u32, was, now) {
                band::swap(&mut self.bags[who], &R, &TAGS, was, now);
            }
            self.band[who] = now;
        }
    }
}

impl Chained<u32> for G {
    fn cascade(&mut self) -> &mut Cascade<u32> {
        &mut self.c
    }
    fn handle(&mut self, e: u32) {
        let who = e as usize % self.v.len();
        for _ in 0..3 {
            let d = self.rng.range(-60, 50) as i64;
            self.write(who, d);
        }
        if self.rng.below(2) == 0 {
            let e = self.rng.below(100);
            self.c.emit(e);
        }
        self.sum += self.v[who];
    }
    fn settle(&mut self) {
        if !self.banded {
            return;
        }
        // 只数跨档，不发进连锁：两边办的事一样多，差的就是判档、换标签、查档的开销。
        let mut n = 0;
        self.bands.settle(|_| n += 1);
        self.crossed += n;
    }
}

fn run(banded: bool) -> (f64, u64, u32) {
    let line = |n| Line {
        at: At::Part(Ratio(n)),
        incl: false,
        back: None,
    };
    let mut g = G {
        v: vec![1000; 100],
        band: vec![3; 100],
        bags: vec![Bag::new(); 100],
        scale: Scale {
            lines: vec![line(2_500), line(5_000), line(8_000)],
        },
        bands: Bands::new(),
        rng: Rng::new(1),
        banded,
        sum: 0,
        crossed: 0,
        c: Cascade::new(3),
    };
    let n = 1_000_000;
    let t = Instant::now();
    for i in 0..n {
        chain::emit(&mut g, i % 100);
    }
    (
        t.elapsed().as_nanos() as f64 / n as f64,
        g.crossed,
        g.c.cut(),
    )
}

fn main() {
    for _ in 0..2 {
        let (plain, _, _) = run(false);
        let (banded, crossed, cut) = run(true);
        println!(
            "一百万件顶层事（平均每件引出约一件、写约六次）：不判档 {plain:.0} ns/件，判档+换标签+查档 {banded:.0} ns/件；跨档 {crossed} 次，截断 {cut}"
        );
    }
}
