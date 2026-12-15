//! 大数（#14）：尾数 × 10 的指数次方，给会涨过 64 位定点上限的累计量（挂机游戏的金币、总收入）。
//!
//! - 不用浮点：尾数是 18 位有效数字的 `i64`，指数是 `i32`；加减乘除中间用 `i128`，
//!   每次运算只舍入一次（一半远离零），各平台算出来一样。
//! - 规整形式：零是 `(0, 0)`；非零时尾数的绝对值在 `[10^17, 10^18)`。所以相等就是字段相等。
//! - 和定点数互转：[`Big::from_scaled`]（`raw × 10^-k`，比如万分之一为单位的定点数 k = 4）、
//!   [`Big::to_scaled`]（放不下就饱和到 `i64` 的边）。
//! - JSON 写成字符串 `"<整数>e<指数>"`（尾数去掉末尾的零），JS 的 `Number()` 能直接读；
//!   读的时候也收整数。

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::cmp::Ordering;
use std::fmt;
use std::ops::{Add, AddAssign, Div, Mul, Neg, Sub, SubAssign};

/// 尾数有效位数。
pub const DIGITS: u32 = 18;
const LO: i128 = 100_000_000_000_000_000; // 10^17
const HI: i128 = 1_000_000_000_000_000_000; // 10^18

/// 一个大数（见模块说明）。
#[derive(Copy, Clone, Default, PartialEq, Eq, Hash)]
pub struct Big {
    m: i64,
    e: i32,
}

fn pow10(k: u32) -> i128 {
    10i128.pow(k)
}

/// 十进制位数（`x > 0`）。
fn digits(x: i128) -> u32 {
    let mut n = 1;
    let mut t = x;
    while t >= 10 {
        t /= 10;
        n += 1;
    }
    n
}

/// `x / 10^k`，一半远离零。
fn div_pow10(x: i128, k: u32) -> i128 {
    if k == 0 {
        return x;
    }
    if k > 38 {
        return 0;
    }
    let d = pow10(k);
    let (q, r) = (x / d, x % d);
    if r.abs() * 2 >= d {
        q + x.signum()
    } else {
        q
    }
}

impl Big {
    pub const ZERO: Big = Big { m: 0, e: 0 };
    pub const ONE: Big = Big {
        m: LO as i64,
        e: -17,
    };

    /// `x × 10^e` 规整成 18 位尾数。
    fn norm(x: i128, e: i64) -> Big {
        if x == 0 {
            return Big::ZERO;
        }
        let a = x.abs();
        let n = digits(a) as i64;
        let shift = n - DIGITS as i64; // 正：要除，负：要乘
        let (mut m, mut e) = if shift > 0 {
            (div_pow10(x, shift as u32), e + shift)
        } else {
            (x * pow10((-shift) as u32), e + shift)
        };
        // 进位后可能多出一位（999… → 1000…）
        if m.abs() >= HI {
            m = div_pow10(m, 1);
            e += 1;
        }
        Big {
            m: m as i64,
            e: e.clamp(i32::MIN as i64, i32::MAX as i64) as i32,
        }
    }

    pub fn from_i64(n: i64) -> Big {
        Big::norm(n as i128, 0)
    }
    /// `raw × 10^-k`：定点数（k 位小数）换成大数。
    pub fn from_scaled(raw: i64, k: u32) -> Big {
        Big::norm(raw as i128, -(k as i64))
    }
    /// 尾数和指数：`m × 10^e`（规整过的）。
    pub fn parts(self) -> (i64, i32) {
        (self.m, self.e)
    }
    pub fn from_parts(m: i64, e: i32) -> Big {
        Big::norm(m as i128, e as i64)
    }
    pub fn is_zero(self) -> bool {
        self.m == 0
    }
    pub fn signum(self) -> i64 {
        self.m.signum()
    }
    pub fn abs(self) -> Big {
        Big {
            m: self.m.abs(),
            e: self.e,
        }
    }
    /// 换成 k 位小数的定点数（`值 × 10^k`，一半远离零）；放不下就饱和到 `i64` 的边。
    pub fn to_scaled(self, k: u32) -> i64 {
        if self.m == 0 {
            return 0;
        }
        let e = self.e as i64 + k as i64;
        let v = if e >= 0 {
            if e > 20 {
                return if self.m > 0 { i64::MAX } else { i64::MIN };
            }
            (self.m as i128).saturating_mul(pow10(e as u32))
        } else {
            div_pow10(self.m as i128, (-e).min(39) as u32)
        };
        v.clamp(i64::MIN as i128, i64::MAX as i128) as i64
    }
    /// 整数部分（往负无穷取整），还是大数。
    pub fn floor(self) -> Big {
        if self.e >= 0 || self.m == 0 {
            return self;
        }
        let k = (-(self.e as i64)).min(39) as u32;
        let x = self.m as i128;
        let d = pow10(k);
        let q = x.div_euclid(d);
        Big::norm(q, 0)
    }
    /// 十进制位数的量级：`floor(log10 |x|)`，零是 `None`。显示“1.23e45”和“万、亿”时用。
    pub fn log10(self) -> Option<i64> {
        (self.m != 0).then(|| self.e as i64 + DIGITS as i64 - 1)
    }
    /// 科学计数写法，保留 `sig` 位有效数字（截断）：`1.23e45`。
    pub fn to_sci(self, sig: u32) -> String {
        let Some(p) = self.log10() else {
            return "0".into();
        };
        let sig = sig.clamp(1, DIGITS);
        let a = (self.m.unsigned_abs() / 10u64.pow(DIGITS - sig)).to_string();
        let sign = if self.m < 0 { "-" } else { "" };
        let (head, tail) = a.split_at(1);
        let tail = tail.trim_end_matches('0');
        if tail.is_empty() {
            format!("{sign}{head}e{p}")
        } else {
            format!("{sign}{head}.{tail}e{p}")
        }
    }
    /// 乘一个分数 `num / den`（比如万分比倍率 `r / 10000`），一次舍入。
    pub fn mul_frac(self, num: i64, den: i64) -> Big {
        assert!(den != 0, "Big::mul_frac by zero");
        self * Big::from_i64(num) / Big::from_i64(den)
    }
}

impl Ord for Big {
    fn cmp(&self, o: &Big) -> Ordering {
        let (a, b) = (self.m.signum(), o.m.signum());
        if a != b || a == 0 {
            return a.cmp(&b);
        }
        // 同号非零：规整过，指数大的绝对值大
        let mag = self.e.cmp(&o.e).then(self.m.abs().cmp(&o.m.abs()));
        if a > 0 {
            mag
        } else {
            mag.reverse()
        }
    }
}
impl PartialOrd for Big {
    fn partial_cmp(&self, o: &Big) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

impl Add for Big {
    type Output = Big;
    fn add(self, o: Big) -> Big {
        if self.m == 0 {
            return o;
        }
        if o.m == 0 {
            return self;
        }
        let (hi, lo) = if self.e >= o.e { (self, o) } else { (o, self) };
        let shift = hi.e as i64 - lo.e as i64;
        if shift > DIGITS as i64 + 1 {
            // 小的那个不到大的最后一位的一半
            return hi;
        }
        let x = hi.m as i128 * pow10(shift as u32) + lo.m as i128;
        Big::norm(x, lo.e as i64)
    }
}
impl Sub for Big {
    type Output = Big;
    fn sub(self, o: Big) -> Big {
        self + (-o)
    }
}
impl Neg for Big {
    type Output = Big;
    fn neg(self) -> Big {
        Big {
            m: -self.m,
            e: self.e,
        }
    }
}
impl AddAssign for Big {
    fn add_assign(&mut self, o: Big) {
        *self = *self + o;
    }
}
impl SubAssign for Big {
    fn sub_assign(&mut self, o: Big) {
        *self = *self - o;
    }
}
impl Mul for Big {
    type Output = Big;
    fn mul(self, o: Big) -> Big {
        Big::norm(self.m as i128 * o.m as i128, self.e as i64 + o.e as i64)
    }
}
impl Div for Big {
    type Output = Big;
    fn div(self, o: Big) -> Big {
        assert!(o.m != 0, "Big division by zero");
        if self.m == 0 {
            return Big::ZERO;
        }
        // 尾数先放大 10^19，商有 19 位以上，再规整（规整只舍入一次）
        let a = self.m as i128 * pow10(19);
        let b = o.m as i128;
        let (q, r) = (a / b, a % b);
        let q = if r.abs() * 2 >= b.abs() {
            q + (a.signum() * b.signum())
        } else {
            q
        };
        Big::norm(q, self.e as i64 - o.e as i64 - 19)
    }
}

impl fmt::Debug for Big {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self}")
    }
}
/// `"<整数>e<指数>"`，尾数去掉末尾的零；零写成 `"0"`。
impl fmt::Display for Big {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.m == 0 {
            return write!(f, "0");
        }
        let (mut m, mut e) = (self.m, self.e as i64);
        while m % 10 == 0 {
            m /= 10;
            e += 1;
        }
        if e == 0 {
            write!(f, "{m}")
        } else {
            write!(f, "{m}e{e}")
        }
    }
}

impl Big {
    /// 读 `"<整数>"`、`"<整数>e<指数>"`、`"<小数>e<指数>"`（如 `"9.3e14"`、`"-1.5"`，指数可带正负号）。
    /// 小数点按字符处理，不经过浮点。
    pub fn parse(s: &str) -> Option<Big> {
        let s = s.trim();
        let (m, mut e) = match s.find(['e', 'E']) {
            Some(i) => (&s[..i], s[i + 1..].parse::<i64>().ok()?),
            None => (s, 0),
        };
        let neg = m.starts_with('-');
        let body = m.trim_start_matches(['-', '+']);
        let (int, frac) = match body.split_once('.') {
            Some((a, b)) => (a, b),
            None => (body, ""),
        };
        if (int.is_empty() && frac.is_empty())
            || !int.bytes().chain(frac.bytes()).all(|b| b.is_ascii_digit())
        {
            return None;
        }
        e -= frac.len() as i64;
        let all = format!("{int}{frac}");
        let ds = all.trim_start_matches('0');
        if ds.is_empty() {
            return Some(Big::ZERO);
        }
        // 只取前 19 位，其余的位数并进指数（第 20 位起只影响舍入，按截断处理前先看第 20 位）
        let take = ds.len().min(19);
        let mut x: i128 = ds[..take].parse().ok()?;
        let rest = (ds.len() - take) as i64;
        if rest > 0 && ds.as_bytes()[take] >= b'5' {
            x += 1;
        }
        if neg {
            x = -x;
        }
        Some(Big::norm(x, e + rest))
    }
}

impl Serialize for Big {
    fn serialize<S: Serializer>(&self, se: S) -> Result<S::Ok, S::Error> {
        se.serialize_str(&self.to_string())
    }
}
impl<'de> Deserialize<'de> for Big {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Big, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            I(i64),
            S(String),
        }
        match Raw::deserialize(d)? {
            Raw::I(n) => Ok(Big::from_i64(n)),
            Raw::S(s) => Big::parse(&s).ok_or_else(|| {
                serde::de::Error::custom(format!(
                    "big number {s:?}: an integer, optionally with e<exponent>, like \"123e45\""
                ))
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(s: &str) -> Big {
        Big::parse(s).unwrap()
    }

    #[test]
    fn small_integers_are_exact() {
        // 18 位以内是准的；19 位的整数只留 18 位有效数字
        for n in [
            0i64,
            1,
            -1,
            7,
            999,
            123_456_789,
            999_999_999_999_999_999,
            -999_999_999_999_999_999,
        ] {
            assert_eq!(Big::from_i64(n).to_scaled(0), n, "{n}");
        }
        assert_eq!(Big::from_i64(2) + Big::from_i64(3), Big::from_i64(5));
        assert_eq!(Big::from_i64(6) * Big::from_i64(7), Big::from_i64(42));
        assert_eq!(Big::from_i64(7) - Big::from_i64(7), Big::ZERO);
        assert_eq!(Big::from_i64(i64::MAX).to_string(), "922337203685477581e1");
        assert_eq!(Big::from_i64(i64::MAX).to_scaled(0), i64::MAX);
    }

    #[test]
    fn goes_past_the_fixed_point_cap() {
        let mut x = Big::from_i64(9_200_000_000_000_000);
        for _ in 0..30 {
            x = x * Big::from_i64(1000);
        }
        assert_eq!(x.log10(), Some(15 + 90));
        assert_eq!(x.to_string(), "92e104");
        assert_eq!(x.to_sci(3), "9.2e105");
        assert!(x > Big::from_i64(i64::MAX));
        assert_eq!(x.to_scaled(0), i64::MAX);
    }

    #[test]
    fn rounds_once_half_away_from_zero() {
        // 10^18 + 5：19 位，落回 18 位时末位 5 进上去
        assert_eq!(b("1000000000000000005").to_string(), "100000000000000001e1");
        assert_eq!(
            b("-1000000000000000005").to_string(),
            "-100000000000000001e1"
        );
        assert_eq!(
            (Big::from_i64(1) / Big::from_i64(3)).to_sci(18),
            "3.33333333333333333e-1"
        );
        assert_eq!(
            (Big::from_i64(2) / Big::from_i64(3)).to_sci(18),
            "6.66666666666666667e-1"
        );
        // 999…9 进位多出一位
        assert_eq!(b("9999999999999999999").to_string(), "1e19");
    }

    #[test]
    fn tiny_addend_is_dropped_whole() {
        let big = b("1e40");
        assert_eq!(big + Big::ONE, big);
        assert_eq!(big - Big::ONE, big);
    }

    #[test]
    fn order_matches_value() {
        let xs = ["-5e30", "-1", "0", "1e-3", "1", "99", "1e2", "5e30"].map(b);
        for w in xs.windows(2) {
            assert!(w[0] < w[1], "{:?} < {:?}", w[0], w[1]);
        }
    }

    #[test]
    fn fixed_point_round_trip() {
        // 万分之一为单位：12.3456
        let x = Big::from_scaled(123_456, 4);
        assert_eq!(x.to_scaled(4), 123_456);
        assert_eq!(x.to_scaled(0), 12);
        assert_eq!(x.floor(), Big::from_i64(12));
        assert_eq!(Big::from_scaled(-123_456, 4).floor(), Big::from_i64(-13));
        assert_eq!(x.mul_frac(15_000, 10_000).to_scaled(4), 185_184);
    }

    #[test]
    fn json_is_a_string_js_can_read() {
        let x = b("123e45");
        let s = serde_json::to_string(&x).unwrap();
        assert_eq!(s, "\"123e45\"");
        assert_eq!(serde_json::from_str::<Big>(&s).unwrap(), x);
        assert_eq!(
            serde_json::from_str::<Big>("42").unwrap(),
            Big::from_i64(42)
        );
        assert_eq!(serde_json::to_string(&Big::from_i64(42)).unwrap(), "\"42\"");
        assert!(serde_json::from_str::<Big>("\"1.x\"").is_err());
        assert_eq!(
            Big::parse("9.3e14"),
            Some(Big::from_i64(930_000_000_000_000))
        );
        assert_eq!(Big::parse("-1.5"), Some(Big::from_scaled(-15, 1)));
        assert_eq!(Big::parse("0.000"), Some(Big::ZERO));
    }
}
