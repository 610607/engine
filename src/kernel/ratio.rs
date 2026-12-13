//! 定点倍率（tower #653 写回）：引擎层和规则层不用浮点，倍率、概率、加成都用万分比整数，
//! 会涨很大的量（魔力、生命、伤害）用 `i64`。各平台算出来一样，存档和重放不会因为舍入分叉。
//!
//! - 倍率是 [`Ratio`]：`Ratio(10_000)` 是 ×1，`Ratio(11_300)` 是 ×1.13，`Ratio(5_000)` 是 ×0.5。
//! - 一个量乘倍率（[`Ratio::of`]）中间用 `i128`，不会溢出；结果向下取整（往负无穷），
//!   要四舍五入的用 [`Ratio::of_round`]（一半往正无穷进，和常见脚本语言的四舍五入一样）。
//! - 倍率连乘（[`Ratio::then`]）、乘方（[`Ratio::pow`]）每一步都向下取整到万分之一，
//!   所以先后固定、结果固定；和浮点比会差最后一位上的一点。
//! - 内容数据里写成小数的倍率，读内容时换成万分比（[`Ratio::from_milli`] 等），之后不再碰小数。
//!   JSON 里也可以直接写成字符串 `"0.5"`、`"1.13"`（最多四位小数，按整数解析，不经过浮点），
//!   或者写万分比整数 `5000`。写出来总是整数。
//! - 一个量和“另一个量的几成”比（[`Ratio::cmp_part`]）用交叉相乘，不做除法。
//!
//! 在引擎层，因为数据层的条件式和数量写法也要用它；`rules::ratio` 原样转出。

use serde::{Deserialize, Deserializer, Serialize};
use std::cmp::Ordering;

/// 万分比的分母。
pub const ONE: i64 = 10_000;

/// 一个倍率，单位万分之一（见模块说明）。
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct Ratio(pub i64);

impl<'de> Deserialize<'de> for Ratio {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            N(i64),
            S(String),
        }
        match Raw::deserialize(d)? {
            Raw::N(n) => Ok(Ratio(n)),
            Raw::S(s) => Ratio::parse(&s).ok_or_else(|| {
                serde::de::Error::custom(format!(
                    "ratio {s:?}: a decimal with at most four places, like \"0.5\" or \"1.13\""
                ))
            }),
        }
    }
}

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
        if fits(x, self.0, 62) {
            return (x * self.0).div_euclid(ONE);
        }
        clamp(floor_div(x as i128 * self.0 as i128, ONE as i128))
    }

    /// `x` 乘这个倍率，四舍五入（一半往正无穷进）。
    pub fn of_round(self, x: i64) -> i64 {
        if fits(x, self.0, 60) {
            return (2 * x * self.0 + ONE).div_euclid(2 * ONE);
        }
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

    /// 读一个十进制小数（`"0.5"`、`"-1.25"`、`"2"`），最多四位小数，按整数算，不经过浮点。
    pub fn parse(s: &str) -> Option<Ratio> {
        let (neg, s) = match s.strip_prefix('-') {
            Some(r) => (true, r),
            None => (false, s),
        };
        let (int, frac) = s.split_once('.').unwrap_or((s, ""));
        if int.is_empty() && frac.is_empty()
            || frac.len() > 4
            || !int.bytes().chain(frac.bytes()).all(|b| b.is_ascii_digit())
        {
            return None;
        }
        let int: i64 = if int.is_empty() { 0 } else { int.parse().ok()? };
        let mut f: i64 = if frac.is_empty() {
            0
        } else {
            frac.parse().ok()?
        };
        for _ in frac.len()..4 {
            f *= 10;
        }
        let v = int.checked_mul(ONE)?.checked_add(f)?;
        Some(Ratio(if neg { -v } else { v }))
    }

    /// `v` 和 `of` 的这个倍率比：`v` 比 `of × 这个倍率` 小、相等还是大。交叉相乘（中间 `i128`），
    /// 不做除法，所以没有取整。
    pub fn cmp_part(self, v: i64, of: i64) -> Ordering {
        if v.unsigned_abs().leading_zeros() >= 16 && fits(of, self.0, 62) {
            return (v * ONE).cmp(&(of * self.0));
        }
        (v as i128 * ONE as i128).cmp(&(of as i128 * self.0 as i128))
    }

    /// 掷一次：概率是这个倍率（×1 及以上必中，0 及以下必不中）。`roll` 是游戏的随机数
    /// 在 `0..ONE` 里取的一个（比如 `kernel::rng::Rng::below(10_000)`）。
    pub fn hits(self, roll: i64) -> bool {
        roll < self.0
    }
}

/// 余数累加：按时间攒的小数（回复 = 上限 × 系数 × 时间）不丢零头，够 1 才交出 1。一口气攒一大段
/// 和一小段一小段攒，交出去的总数一样。存档要存 `rem`。
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Carry {
    /// 攒着还没交出去的，单位是 `1 / den`。
    pub rem: i64,
}

impl Carry {
    /// 攒 `num / den`（`den` 大于 0，每次用同一个 `den`），交出整数部分，零头留着。
    pub fn take(&mut self, num: i64, den: i64) -> i64 {
        assert!(den > 0, "carry denominator must be positive");
        if let Some(total) = self.rem.checked_add(num) {
            self.rem = total.rem_euclid(den);
            return total.div_euclid(den);
        }
        let total = self.rem as i128 + num as i128;
        let out = total.div_euclid(den as i128);
        self.rem = total.rem_euclid(den as i128) as i64;
        clamp(out)
    }
}

/// `a × b` 的绝对值小于 2 的 `bits` 次方：两个数的位数加起来不超过 `bits`。够小就用 64 位算，
/// 结果和 128 位的一样；wasm 没有 128 位指令，慢十倍。不用 `checked_mul`：它在 wasm 上也走 128 位。
#[inline]
fn fits(a: i64, b: i64, bits: u32) -> bool {
    a.unsigned_abs().leading_zeros() + b.unsigned_abs().leading_zeros() >= 128 - bits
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
    fn parse_and_read_from_json() {
        assert_eq!(Ratio::parse("0.5"), Some(Ratio(5_000)));
        assert_eq!(Ratio::parse("1.13"), Some(Ratio(11_300)));
        assert_eq!(Ratio::parse("-1.2345"), Some(Ratio(-12_345)));
        assert_eq!(Ratio::parse(".25"), Some(Ratio(2_500)));
        assert_eq!(Ratio::parse("3"), Some(Ratio(30_000)));
        for bad in ["", ".", "1.23456", "1e3", "+1", "1.-2", "a"] {
            assert_eq!(Ratio::parse(bad), None, "{bad}");
        }
        let r: Ratio = serde_json::from_str("\"0.5\"").unwrap();
        assert_eq!(r, Ratio(5_000));
        let r: Ratio = serde_json::from_str("7500").unwrap();
        assert_eq!(serde_json::to_string(&r).unwrap(), "7500");
    }

    #[test]
    fn cmp_part_cross_multiplies() {
        let half = Ratio(5_000);
        assert_eq!(half.cmp_part(50, 100), Ordering::Equal);
        assert_eq!(half.cmp_part(49, 99), Ordering::Less); // 49 < 49.5
        assert_eq!(half.cmp_part(50, 99), Ordering::Greater);
        assert_eq!(Ratio(3_333).cmp_part(i64::MAX, i64::MAX), Ordering::Greater);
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

    /// 64 位快路和 128 位的老算法逐个对得上，含边界上的大数和负数。
    #[test]
    fn fast_paths_match_the_wide_ones() {
        let wide_of = |r: i64, x: i64| clamp(floor_div(x as i128 * r as i128, ONE as i128));
        let wide_round = |r: i64, x: i64| {
            clamp(floor_div(
                2 * x as i128 * r as i128 + ONE as i128,
                2 * ONE as i128,
            ))
        };
        let wide_cmp =
            |r: i64, v: i64, of: i64| (v as i128 * ONE as i128).cmp(&(of as i128 * r as i128));
        let mut rng = crate::kernel::rng::Rng::new(9);
        let pick = |rng: &mut crate::kernel::rng::Rng| -> i64 {
            let bits = rng.below(64);
            let v = (rng.next_u64() >> (63 - bits.min(63))) as i64;
            match rng.below(8) {
                0 => i64::MAX,
                1 => i64::MIN,
                2 => 0,
                3 | 4 => v.wrapping_neg(),
                _ => v,
            }
        };
        for _ in 0..200_000 {
            let (r, x, y) = (pick(&mut rng), pick(&mut rng), pick(&mut rng));
            assert_eq!(Ratio(r).of(x), wide_of(r, x), "{r} of {x}");
            assert_eq!(Ratio(r).of_round(x), wide_round(r, x), "{r} round {x}");
            assert_eq!(
                Ratio(r).cmp_part(x, y),
                wide_cmp(r, x, y),
                "{r} cmp {x} {y}"
            );
            let den = (y.unsigned_abs() >> 1).max(1) as i64;
            let mut c = Carry {
                rem: r.rem_euclid(den),
            };
            let total = c.rem as i128 + x as i128;
            let got = c.take(x, den);
            assert_eq!(got, clamp(total.div_euclid(den as i128)));
            assert_eq!(c.rem as i128, total.rem_euclid(den as i128));
        }
    }
}
