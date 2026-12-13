//! 数量的固定写法（#1 E4，门④）：动词的“多少”只有这五种写法，不做通用式子。读法在
//! `rules::amount`（游戏给出读量、读层数、消耗层数、这件事的数）。
//!
//! | 写法 | 意思 |
//! |---|---|
//! | `5` | 常数 |
//! | `{"of": "atk", "x": "1.5"}` | 某个量 × 倍率（向下取整，只取整一次） |
//! | `{"per": "burn", "each": 2}` | 某个标签每层多少（不消耗） |
//! | `{"drain": "poison", "each": 3}` | 消耗某个标签的全部层数，每层多少（读和清是一步） |
//! | `{"event": "0.5"}` | 眼前这件事带的数 × 倍率（打了多少、溢出多少） |
//!
//! 量和标签的名字是游戏的（[`Vocab::Qty`]、[`Vocab::Tag`]）。

use super::Vocab;
use crate::kernel::ratio::Ratio;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// 一个数量。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Amount<V: Vocab> {
    /// 常数。
    Flat(i64),
    /// 某个量 × 倍率。
    Times { of: V::Qty, x: Ratio },
    /// 某个标签每层多少。
    PerStack { tag: V::Tag, each: i64 },
    /// 消耗某个标签的全部层数，每层多少。
    Drain { tag: V::Tag, each: i64 },
    /// 眼前这件事带的数 × 倍率。
    OfEvent { x: Ratio },
}

impl<V: Vocab> Amount<V> {
    /// 读的时候会不会改局面（消耗层数）。
    pub fn drains(&self) -> bool {
        matches!(self, Amount::Drain { .. })
    }

    /// 点名的标签。
    pub fn tag(&self) -> Option<V::Tag> {
        match self {
            Amount::PerStack { tag, .. } | Amount::Drain { tag, .. } => Some(*tag),
            _ => None,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(untagged, bound = "")]
enum Raw<V: Vocab> {
    Flat(i64),
    Times { of: V::Qty, x: Ratio },
    Per { per: V::Tag, each: i64 },
    Drain { drain: V::Tag, each: i64 },
    Event { event: Ratio },
}

impl<V: Vocab> Serialize for Amount<V> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let raw: Raw<V> = match *self {
            Amount::Flat(n) => Raw::Flat(n),
            Amount::Times { of, x } => Raw::Times { of, x },
            Amount::PerStack { tag, each } => Raw::Per { per: tag, each },
            Amount::Drain { tag, each } => Raw::Drain { drain: tag, each },
            Amount::OfEvent { x } => Raw::Event { event: x },
        };
        raw.serialize(s)
    }
}

impl<'de, V: Vocab> Deserialize<'de> for Amount<V> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        // 先看键，认不出的键报错（untagged 会悄悄吞掉多写的键）。
        let v = serde_json::Value::deserialize(d)?;
        if let serde_json::Value::Object(m) = &v {
            let ok: &[&[&str]] = &[
                &["of", "x"],
                &["per", "each"],
                &["drain", "each"],
                &["event"],
            ];
            let mut keys: Vec<&str> = m.keys().map(|k| k.as_str()).collect();
            keys.sort_unstable();
            if !ok.iter().any(|want| {
                let mut w = want.to_vec();
                w.sort_unstable();
                w == keys
            }) {
                return Err(D::Error::custom(format!(
                    "amount: {keys:?} is none of a number, {{of, x}}, {{per, each}}, {{drain, each}}, {{event}}"
                )));
            }
        }
        let raw: Raw<V> = serde_json::from_value(v).map_err(D::Error::custom)?;
        Ok(match raw {
            Raw::Flat(n) => Amount::Flat(n),
            Raw::Times { of, x } => Amount::Times { of, x },
            Raw::Per { per, each } => Amount::PerStack { tag: per, each },
            Raw::Drain { drain, each } => Amount::Drain { tag: drain, each },
            Raw::Event { event } => Amount::OfEvent { x: event },
        })
    }
}
