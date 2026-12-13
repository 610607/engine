//! 条件式（docs/design-v2-decouple.md“第二阶段”R5，“R5 记录”；R8 起是数据层的通用部分）。
//!
//! 内容里所有“什么时候算成立”都写成同一种条件式（[`Condition`]）：
//!
//! - 常量：`"always"`、`"never"`；
//! - 组合：`{"all": [...]}`、`{"any": [...]}`、`{"not": {...}}`；
//! - 读一个量和一个数比：`{"read": "<量>", "at_least": 4}`，量的名字是游戏登记的
//!   （[`Vocab::Qty`]），参数（`of` 对谁读、`tag`、`tile`、`id`）看量要什么，比较是
//!   `at_least`、`at_most`、`below`、`above` 里的一个；读数是 `i64`；
//! - 读一个量和**另一个量的几成**比（门①）：`{"read": "hp", "at_most": {"of": "hp_max", "x": "0.5"}}`。
//!   另一个量用同样的参数（`of`、`tag`、`tile`、`id`）读，比的时候交叉相乘（[`Ratio::cmp_part`]），
//!   不做除法；
//! - 某种事件发生过几次：`{"count": "<事件>", "at_least": 5}`，事件种类是游戏登记的
//!   （[`Vocab::Kind`]），计数由规则层的事件总线（`rules::bus`）记；
//! - 眼前这件事：`{"event": {...}}`，里面写什么由游戏定（[`Vocab::Filter`]）。
//!
//! 这里只管写法、组合、比较和进度，不认识任何一个量、事件的意思：量的清单、参数的规矩、怎么读
//! 都是游戏的（这个游戏的在 `data::condition`、`mech/measure.rs`、`battle/effects.rs`）。

use super::Vocab;
use crate::kernel::geom::Cell;
use crate::kernel::ratio::Ratio;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::cmp::Ordering;

/// 和一个数怎么比。
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Cmp {
    /// ≥
    AtLeast,
    /// ≤
    AtMost,
    /// <
    Below,
    /// >
    Above,
}

impl Cmp {
    pub fn test(self, v: i64, n: i64) -> bool {
        self.holds(v.cmp(&n))
    }

    /// 左边比右边小、相等、大时成不成立。
    pub fn holds(self, o: Ordering) -> bool {
        match self {
            Cmp::AtLeast => o != Ordering::Less,
            Cmp::AtMost => o != Ordering::Greater,
            Cmp::Below => o == Ordering::Less,
            Cmp::Above => o == Ordering::Greater,
        }
    }

    /// 一群里拿谁来比：往上比取最大的，往下比取最小的（“有人满足”）。
    pub fn pick(self, vs: impl Iterator<Item = i64>) -> Option<i64> {
        match self {
            Cmp::AtLeast | Cmp::Above => vs.max(),
            Cmp::AtMost | Cmp::Below => vs.min(),
        }
    }
}

/// 比较的右边：一个数，或者另一个量的几成（门①）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rhs<V: Vocab> {
    /// 一个数。
    N(i64),
    /// 另一个量 `of`（参数和左边一样）乘 `x`：`{"of": "hp_max", "x": "0.5"}`。
    Part { of: V::Qty, x: Ratio },
}

impl<V: Vocab> Rhs<V> {
    /// 右边是一个数时是几。
    pub fn n(&self) -> Option<i64> {
        match self {
            Rhs::N(n) => Some(*n),
            Rhs::Part { .. } => None,
        }
    }
}

/// 读一个量和右边比。`tile` 是一个位置（下标；内容里怎么写由 [`Vocab::place`] 认）。
#[derive(Clone, Debug, PartialEq)]
pub struct Reading<V: Vocab> {
    pub q: V::Qty,
    pub of: Option<V::Whom>,
    pub tag: Option<V::Tag>,
    pub tile: Option<Cell>,
    pub id: Option<String>,
    pub cmp: Cmp,
    pub rhs: Rhs<V>,
}

/// 某种事件发生过几次，和一个数比。
#[derive(Clone, Debug, PartialEq)]
pub struct Counted<V: Vocab> {
    pub event: V::Kind,
    pub cmp: Cmp,
    pub n: i64,
}

/// 条件式。
#[derive(Clone, Debug, PartialEq)]
pub enum Condition<V: Vocab> {
    Always,
    Never,
    All(Vec<Condition<V>>),
    Any(Vec<Condition<V>>),
    Not(Box<Condition<V>>),
    Read(Reading<V>),
    Count(Counted<V>),
    Event(V::Filter),
}

/// 条件式最底下的一样：读出来的数交给 [`Condition::holds`] 和 [`Condition::progress`] 去比。
#[derive(Clone, Copy, Debug)]
pub enum Leaf<'a, V: Vocab> {
    Read(&'a Reading<V>),
    /// 用这一样的参数读另一个量（右边是“另一个量的几成”时）。
    Other(&'a Reading<V>, V::Qty),
    Count(&'a Counted<V>),
    /// 读出来是 1（是这件事）或 0。
    Event(&'a V::Filter),
}

impl<V: Vocab> Condition<V> {
    /// 成立没有。`value` 给每一样底下的读数（`None`：没有可读的，比如一个人也没有）。
    pub fn holds(&self, value: &mut dyn FnMut(Leaf<V>) -> Option<i64>) -> bool {
        match self {
            Condition::Always => true,
            Condition::Never => false,
            Condition::All(xs) => xs.iter().all(|x| x.holds(value)),
            Condition::Any(xs) => xs.iter().any(|x| x.holds(value)),
            Condition::Not(x) => !x.holds(value),
            Condition::Read(r) => {
                let Some(v) = value(Leaf::Read(r)) else {
                    return false;
                };
                match r.rhs {
                    Rhs::N(n) => r.cmp.test(v, n),
                    Rhs::Part { of, x } => {
                        value(Leaf::Other(r, of)).is_some_and(|m| r.cmp.holds(x.cmp_part(v, m)))
                    }
                }
            }
            Condition::Count(c) => value(Leaf::Count(c)).is_some_and(|v| c.cmp.test(v, c.n)),
            Condition::Event(e) => value(Leaf::Event(e)).is_some_and(|v| v >= 1),
        }
    }

    /// 进度 (有, 要)，“有”不超过“要”；`never` 是 None。往上数的读数和计数（`at_least`）给
    /// 读数和门槛；别的比法、事件和“不”只给成立没有（1/1 或 0/1）；`all` 给成立了几项、一共
    /// 几项；`any` 给成立没有。
    /// 右边是另一个量的几成时只给成立没有。
    pub fn progress(&self, value: &mut dyn FnMut(Leaf<V>) -> Option<i64>) -> Option<(i64, i64)> {
        let flag = |b: bool| Some((b as i64, 1));
        match self {
            Condition::Never => None,
            Condition::Always => flag(true),
            Condition::Read(r) if r.cmp == Cmp::AtLeast && r.rhs.n().is_some() => {
                let n = r.rhs.n().unwrap();
                let v = value(Leaf::Read(r)).unwrap_or(0);
                Some((v.min(n), n))
            }
            Condition::Count(c) if c.cmp == Cmp::AtLeast => {
                let v = value(Leaf::Count(c)).unwrap_or(0);
                Some((v.min(c.n), c.n))
            }
            Condition::All(xs) => {
                let have = xs.iter().filter(|x| x.holds(value)).count() as i64;
                Some((have, xs.len() as i64))
            }
            _ => flag(self.holds(value)),
        }
    }

    /// 要多少（和 [`Condition::progress`] 的“要”一样），不读局面。
    pub fn need(&self) -> i64 {
        match self {
            Condition::Read(r) if r.cmp == Cmp::AtLeast && r.rhs.n().is_some() => {
                r.rhs.n().unwrap()
            }
            Condition::Count(c) if c.cmp == Cmp::AtLeast => c.n,
            Condition::All(xs) => xs.len() as i64,
            _ => 1,
        }
    }

    /// 自己和底下的每一项，先根后子。
    pub fn walk(&self) -> Vec<&Condition<V>> {
        let mut out = vec![self];
        let mut k = 0;
        while k < out.len() {
            match out[k] {
                Condition::All(xs) | Condition::Any(xs) => out.extend(xs.iter()),
                Condition::Not(x) => out.push(x),
                _ => {}
            }
            k += 1;
        }
        out
    }

    /// 底下数的事件（事件总线按它订阅计数）。
    pub fn counts(&self) -> impl Iterator<Item = V::Kind> + '_ {
        self.walk().into_iter().filter_map(|c| match c {
            Condition::Count(x) => Some(x.event),
            _ => None,
        })
    }

    /// 底下读的量（`read`，按先根后子的顺序，不去重；右边是另一个量的，跟在左边后面）。
    /// `count` 读的是事件总线的计数，`event` 读眼前这件事，都不是量，不在里面。
    pub fn reads(&self) -> impl Iterator<Item = V::Qty> + '_ {
        self.walk()
            .into_iter()
            .flat_map(|c| match c {
                Condition::Read(r) => match r.rhs {
                    Rhs::N(_) => [Some(r.q), None],
                    Rhs::Part { of, .. } => [Some(r.q), Some(of)],
                },
                _ => [None, None],
            })
            .flatten()
    }

    /// 底下点名的标签。
    pub fn tags(&self) -> Vec<V::Tag> {
        self.walk()
            .into_iter()
            .filter_map(|c| match c {
                Condition::Read(r) => r.tag,
                Condition::Event(e) => V::filter_tag(e),
                _ => None,
            })
            .collect()
    }

    /// 写法上的问题（量放错了地方、参数缺了或多了、`of` 写错……）：每一样底下的由游戏的
    /// 词汇查（[`Vocab::read_problems`] 等）。
    pub fn problems(&self, scope: V::Scope) -> Vec<String> {
        let mut errs = Vec::new();
        for c in self.walk() {
            match c {
                Condition::Read(r) => V::read_problems(r, scope, &mut errs),
                Condition::Count(x) => V::count_problems(x, scope, &mut errs),
                Condition::Event(e) => V::filter_problems(e, scope, &mut errs),
                _ => {}
            }
        }
        errs
    }

    /// `n` 以上（一个量）。
    pub fn at_least(q: V::Qty, n: i64) -> Condition<V> {
        Condition::Read(Reading {
            q,
            of: None,
            tag: None,
            tile: None,
            id: None,
            cmp: Cmp::AtLeast,
            rhs: Rhs::N(n),
        })
    }
}

// ---------------------------------------------------------------------------
// 写法（JSON）

/// 写法里的右边：一个数，或 `{"of": 量, "x": 倍率}`。
#[derive(Serialize, Deserialize)]
#[serde(untagged, bound = "")]
enum RawRhs<V: Vocab> {
    N(i64),
    Part(RawPart<V>),
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound = "")]
struct RawPart<V: Vocab> {
    of: V::Qty,
    x: Ratio,
}

impl<V: Vocab> RawRhs<V> {
    fn of(r: &Rhs<V>) -> RawRhs<V> {
        match *r {
            Rhs::N(n) => RawRhs::N(n),
            Rhs::Part { of, x } => RawRhs::Part(RawPart { of, x }),
        }
    }
    fn rhs(self) -> Rhs<V> {
        match self {
            RawRhs::N(n) => Rhs::N(n),
            RawRhs::Part(p) => Rhs::Part { of: p.of, x: p.x },
        }
    }
}

/// 内容里的一个条件式：一个词（`always`、`never`），或者一个对象。
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound = "")]
struct Raw<V: Vocab> {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    read: Option<V::Qty>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    count: Option<V::Kind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    event: Option<V::Filter>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    all: Option<Vec<Condition<V>>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    any: Option<Vec<Condition<V>>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    not: Option<Box<Condition<V>>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    of: Option<V::Whom>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tag: Option<V::Tag>,
    #[serde(
        default,
        deserialize_with = "place_opt::<V, _>",
        skip_serializing_if = "Option::is_none"
    )]
    tile: Option<Cell>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    at_least: Option<RawRhs<V>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    at_most: Option<RawRhs<V>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    below: Option<RawRhs<V>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    above: Option<RawRhs<V>>,
}

fn place_opt<'de, V: Vocab, D: Deserializer<'de>>(d: D) -> Result<Option<Cell>, D::Error> {
    V::place(d).map(Some)
}

impl<V: Vocab> Raw<V> {
    fn empty() -> Raw<V> {
        Raw {
            read: None,
            count: None,
            event: None,
            all: None,
            any: None,
            not: None,
            of: None,
            tag: None,
            tile: None,
            id: None,
            at_least: None,
            at_most: None,
            below: None,
            above: None,
        }
    }

    fn into_condition(self) -> Result<Condition<V>, String> {
        let heads = self.read.is_some() as u8
            + self.count.is_some() as u8
            + self.event.is_some() as u8
            + self.all.is_some() as u8
            + self.any.is_some() as u8
            + self.not.is_some() as u8;
        if heads != 1 {
            return Err(
                "a condition is exactly one of read, count, event, all, any, not".to_string(),
            );
        }
        let cmps: Vec<(Cmp, RawRhs<V>)> = [
            (Cmp::AtLeast, self.at_least),
            (Cmp::AtMost, self.at_most),
            (Cmp::Below, self.below),
            (Cmp::Above, self.above),
        ]
        .into_iter()
        .filter_map(|(c, n)| Some((c, n?)))
        .collect();
        let compares = self.read.is_some() || self.count.is_some();
        let params = self.of.is_some() || self.tag.is_some() || self.tile.is_some();
        if !compares && (!cmps.is_empty() || params || self.id.is_some()) {
            return Err("only read and count take of, tag, tile, id or a comparison".into());
        }
        if self.count.is_some() && (params || self.id.is_some()) {
            return Err("count takes only a comparison".into());
        }
        let mut cmps = cmps;
        let mut cmp = || -> Result<(Cmp, Rhs<V>), String> {
            match (cmps.pop(), cmps.is_empty()) {
                (Some((c, r)), true) => Ok((c, r.rhs())),
                _ => {
                    Err("read and count take exactly one of at_least, at_most, below, above".into())
                }
            }
        };
        Ok(if let Some(q) = self.read {
            let (cmp, rhs) = cmp()?;
            Condition::Read(Reading {
                q,
                of: self.of,
                tag: self.tag,
                tile: self.tile,
                id: self.id,
                cmp,
                rhs,
            })
        } else if let Some(event) = self.count {
            let (cmp, rhs) = cmp()?;
            let Rhs::N(n) = rhs else {
                return Err("count compares with a number, not with a part of another".into());
            };
            Condition::Count(Counted { event, cmp, n })
        } else if let Some(e) = self.event {
            Condition::Event(e)
        } else if let Some(xs) = self.all {
            Condition::All(xs)
        } else if let Some(xs) = self.any {
            Condition::Any(xs)
        } else {
            Condition::Not(self.not.unwrap())
        })
    }

    fn of(c: &Condition<V>) -> Raw<V> {
        let with = |cmp: Cmp, n: RawRhs<V>, mut r: Raw<V>| {
            match cmp {
                Cmp::AtLeast => r.at_least = Some(n),
                Cmp::AtMost => r.at_most = Some(n),
                Cmp::Below => r.below = Some(n),
                Cmp::Above => r.above = Some(n),
            }
            r
        };
        match c {
            Condition::Always | Condition::Never => unreachable!("words"),
            Condition::All(xs) => Raw {
                all: Some(xs.clone()),
                ..Raw::empty()
            },
            Condition::Any(xs) => Raw {
                any: Some(xs.clone()),
                ..Raw::empty()
            },
            Condition::Not(x) => Raw {
                not: Some(x.clone()),
                ..Raw::empty()
            },
            Condition::Event(e) => Raw {
                event: Some(e.clone()),
                ..Raw::empty()
            },
            Condition::Count(x) => with(
                x.cmp,
                RawRhs::N(x.n),
                Raw {
                    count: Some(x.event),
                    ..Raw::empty()
                },
            ),
            Condition::Read(r) => with(
                r.cmp,
                RawRhs::of(&r.rhs),
                Raw {
                    read: Some(r.q),
                    of: r.of,
                    tag: r.tag,
                    tile: r.tile,
                    id: r.id.clone(),
                    ..Raw::empty()
                },
            ),
        }
    }
}

impl<V: Vocab> Serialize for Condition<V> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Condition::Always => s.serialize_str("always"),
            Condition::Never => s.serialize_str("never"),
            c => Raw::of(c).serialize(s),
        }
    }
}

impl<'de, V: Vocab> Deserialize<'de> for Condition<V> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let v = serde_json::Value::deserialize(d)?;
        match v {
            serde_json::Value::String(w) => match w.as_str() {
                "always" => Ok(Condition::Always),
                "never" => Ok(Condition::Never),
                _ => Err(D::Error::custom(format!(
                    "condition: unknown word {w:?} (always, never, or an object)"
                ))),
            },
            v => {
                let raw: Raw<V> = serde_json::from_value(v).map_err(D::Error::custom)?;
                raw.into_condition().map_err(D::Error::custom)
            }
        }
    }
}
