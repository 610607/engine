//! 大数（`kernel::big`）的性质：和 `i128` 精确算的比，以及运算的基本规律。

use engine::kernel::big::Big;
use engine::kernel::rng::Rng;

fn rnd(r: &mut Rng, digits: u32) -> i64 {
    let mut x: i64 = 0;
    for _ in 0..digits {
        x = x * 10 + r.below(10) as i64;
    }
    if r.below(2) == 0 {
        -x
    } else {
        x
    }
}

#[test]
fn exact_while_it_fits_in_eighteen_digits() {
    let mut r = Rng::new(3);
    for _ in 0..5000 {
        let (a, b) = (rnd(&mut r, 8), rnd(&mut r, 8));
        let (x, y) = (Big::from_i64(a), Big::from_i64(b));
        assert_eq!((x + y).to_scaled(0), a + b);
        assert_eq!((x - y).to_scaled(0), a - b);
        assert_eq!((x * y).to_scaled(0), a * b);
        assert_eq!(x.cmp(&y), a.cmp(&b));
    }
}

#[test]
fn order_is_consistent_and_relative_error_is_tiny() {
    let mut r = Rng::new(5);
    for _ in 0..3000 {
        let a = Big::from_parts(rnd(&mut r, 18), r.range(-40, 60));
        let b = Big::from_parts(rnd(&mut r, 18), r.range(-40, 60));
        // 加法交换
        assert_eq!(a + b, b + a);
        assert_eq!(a * b, b * a);
        // 比大小和减法的符号一致
        assert_eq!(a.cmp(&b), (a - b).signum().cmp(&0));
        // 乘了再除回来，相对误差不超过末位附近
        if !b.is_zero() {
            let back = a * b / b;
            let err = (back - a).abs();
            assert!(
                err.is_zero() || err * Big::from_parts(1, 16) <= a.abs(),
                "{a:?} * {b:?} / {b:?} = {back:?}"
            );
        }
    }
}

#[test]
fn text_round_trips() {
    let mut r = Rng::new(9);
    for _ in 0..2000 {
        let a = Big::from_parts(rnd(&mut r, 18), r.range(-30, 300));
        assert_eq!(Big::parse(&a.to_string()), Some(a));
    }
}
