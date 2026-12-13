//! 定点倍率（tower #653 写回）：引擎层和规则层不用浮点，倍率、概率、加成都用万分比整数，
//! 会涨很大的量（魔力、生命、伤害）用 `i64`。各平台算出来一样，存档和重放不会因为舍入分叉。
//!
//! - 倍率是 [`Ratio`]：`Ratio(10_000)` 是 ×1，`Ratio(11_300)` 是 ×1.13，`Ratio(5_000)` 是 ×0.5。
//! - 一个量乘倍率（[`Ratio::of`]）中间用 `i128`，不会溢出；结果向下取整（往负无穷），
//!   要四舍五入的用 [`Ratio::of_round`]（一半往正无穷进，和常见脚本语言的四舍五入一样）。
//! - 倍率连乘（[`Ratio::then`]）、乘方（[`Ratio::pow`]）每一步都向下取整到万分之一，
//!   所以先后固定、结果固定；和浮点比会差最后一位上的一点。
//! - 内容数据里写成小数的倍率，读内容时换成万分比（[`Ratio::from_milli`] 等），之后不再碰小数。

use serde::{Deserialize, Serialize};

/// 万分比的分母。
pub const ONE: i64 = 10_000;

/// 一个倍率，单位万分之一（见模块说明）。
#[derive(
    Copy, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct Ratio(pub i64);

impl Ratio {
    /// ×1。
    pub const ONE: Ratio = Ratio(ONE);
    /// ×0。
    pub const ZERO: Ratio = Ratio(0);

    /// 百分比：`percent(150)` 是 ×1.5。
    pub const fn percent(p: i64) -> Ratio {
        Ratio(p * 100)
    }

    /// 千分比：`from_milli(1130)` 是 ×1.13。
    pub const fn from_milli(m: i64) -> Ratio {
        Ratio(m * 10)
    }

    /// `n / d`，向下取整到万分之一（`d` 不为 0）。
    pub fn frac(n: i64, d: i64) -> Ratio {
        assert!(d != 0, "ratio denominator is zero");
        Ratio(floor_div(n as i128 * ONE as i128, d as i128) as i64)
    }

    /// `x` 乘这个倍率，向下取整。
    pub fn of(self, x: i64) -> i64 {
        clamp(floor_div(x as i128 * self.0 as i128, ONE as i128))
    }

    /// `x` 乘这个倍率，四舍五入（一半往正无穷进）。
    pub fn of_round(self, x: i64) -> i64 {
        clamp(floor_div(
            2 * x as i128 * self.0 as i128 + ONE as i128,
            2 * ONE as i128,
        ))
    }

    /// 先乘这个再乘 `next`，向下取整到万分之一。
    pub fn then(self, next: Ratio) -> Ratio {
        Ratio(next.of(self.0))
    }

    /// 两个加成相加：×1.2 和 ×1.3 加起来是 ×1.5（各自超出 ×1 的部分相加）。
    pub fn stack(self, other: Ratio) -> Ratio {
        Ratio(self.0 + other.0 - ONE)
    }

    /// 自乘 `n` 次（`n` 为 0 是 ×1），每一步向下取整；太大时停在 `i64` 的上限。
    pub fn pow(self, n: u32) -> Ratio {
        let mut r = Ratio::ONE;
        for _ in 0..n {
            r = r.then(self);
        }
        r
    }

    /// 掷一次：概率是这个倍率（×1 及以上必中，0 及以下必不中）。`roll` 是游戏的随机数
    /// 在 `0..ONE` 里取的一个（比如 `kernel::rng::Rng::below(10_000)`）。
    pub fn hits(self, roll: i64) -> bool {
        roll < self.0
    }
}

/// 向下取整的整除（往负无穷）。
fn floor_div(n: i128, d: i128) -> i128 {
    n.div_euclid(d) - if d < 0 && n.rem_euclid(d) != 0 { 1 } else { 0 }
}

fn clamp(x: i128) -> i64 {
    x.clamp(i64::MIN as i128, i64::MAX as i128) as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn of_floors_and_rounds() {
        let r = Ratio::from_milli(1130);
        assert_eq!(r.of(100), 113);
        assert_eq!(Ratio(5_000).of(7), 3);
        assert_eq!(Ratio(5_000).of_round(7), 4);
        assert_eq!(Ratio(5_000).of(-7), -4);
        assert_eq!(Ratio(5_000).of_round(-7), -3); // 一半往正无穷进
        assert_eq!(Ratio::percent(300).of(i64::MAX / 2 + 1), i64::MAX);
    }

    #[test]
    fn pow_steps_down_each_time() {
        assert_eq!(Ratio::from_milli(1130).pow(0), Ratio::ONE);
        assert_eq!(Ratio::from_milli(1130).pow(2), Ratio(12_769));
        // 1.13^3 = 1.442897 → 每步取整 1.4428
        assert_eq!(Ratio::from_milli(1130).pow(3), Ratio(14_428));
        assert_eq!(Ratio(9_500).pow(2), Ratio(9_025));
    }

    #[test]
    fn frac_stack_and_hits() {
        assert_eq!(Ratio::frac(1, 3), Ratio(3_333));
        assert_eq!(Ratio::frac(-1, 3), Ratio(-3_334));
        assert_eq!(Ratio::frac(1, -3), Ratio(-3_334));
        assert_eq!(
            Ratio::percent(120).stack(Ratio::percent(130)),
            Ratio::percent(150)
        );
        assert!(Ratio(2_500).hits(2_499) && !Ratio(2_500).hits(2_500));
        assert!(!Ratio::ZERO.hits(0));
    }
}
