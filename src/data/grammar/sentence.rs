//! 句式的壳（重构第 9 步）：一条规则 = **什么时候**（`when`）、**条件**（`if`）、**对谁**（`who`）、
//! **做什么**（`do`）、**代价**（`cost`）。每一段是什么由游戏给（自己的类型），这里只管这五段怎么
//! 写进内容文件、怎么读出来：段名、哪段可以不写、写出来时哪段可以省。
//!
//! 每一段的类型实现 [`Part`]：不写时是什么（`absent`，`None` 就是必须写）、写出来时能不能省
//! （`blank`）。用不到的段给 `()`（不写、不出现）。认不出的段名是错（写错字不会被悄悄丢掉）。
//!
//! 这个游戏的句式是 `data::sentence::Sentence`（五段都用）；`engine/tests/minigame.rs` 的菜地只用
//! 时机、条件、做什么三段。

use serde::de::{self, Deserializer, MapAccess, Visitor};
use serde::ser::{SerializeStruct, Serializer};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::marker::PhantomData;

/// 句式的一段。
pub trait Part: Sized {
    /// 内容里没写这一段时取什么；`None` 是必须写。
    fn absent() -> Option<Self> {
        None
    }
    /// 写出来时能不能省掉这一段（省掉以后读回来要等于 [`Part::absent`]）。
    fn blank(&self) -> bool {
        false
    }
}

/// 不用的段：不写、不出现。
impl Part for () {
    fn absent() -> Option<Self> {
        Some(())
    }
    fn blank(&self) -> bool {
        true
    }
}

/// 一串（一串步、一串条件）：必须写，写出来不省。
impl<T> Part for Vec<T> {}

/// 条件式：不写是“总成立”，总成立时不写出来。
impl<V: super::Vocab> Part for super::Condition<V> {
    fn absent() -> Option<Self> {
        Some(super::Condition::Always)
    }
    fn blank(&self) -> bool {
        matches!(self, super::Condition::Always)
    }
}

/// 一条句式。`W` 时机、`C` 条件、`O` 对谁、`D` 做什么、`K` 代价。
#[derive(Clone, Debug, PartialEq)]
pub struct Sentence<W, C, O, D, K> {
    pub when: W,
    pub conds: C,
    pub who: O,
    pub then: D,
    pub cost: K,
}

const FIELDS: [&str; 5] = ["when", "if", "who", "do", "cost"];

impl<W, C, O, D, K> Serialize for Sentence<W, C, O, D, K>
where
    W: Serialize + Part,
    C: Serialize + Part,
    O: Serialize + Part,
    D: Serialize + Part,
    K: Serialize + Part,
{
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let shown = [
            !self.when.blank(),
            !self.conds.blank(),
            !self.who.blank(),
            !self.then.blank(),
            !self.cost.blank(),
        ];
        let mut st = s.serialize_struct("Sentence", shown.iter().filter(|&&b| b).count())?;
        let put = |i: usize, st: &mut S::SerializeStruct| -> Result<(), S::Error> {
            if shown[i] {
                match i {
                    0 => st.serialize_field(FIELDS[0], &self.when),
                    1 => st.serialize_field(FIELDS[1], &self.conds),
                    2 => st.serialize_field(FIELDS[2], &self.who),
                    3 => st.serialize_field(FIELDS[3], &self.then),
                    _ => st.serialize_field(FIELDS[4], &self.cost),
                }?;
            } else {
                st.skip_field(FIELDS[i])?;
            }
            Ok(())
        };
        for i in 0..5 {
            put(i, &mut st)?;
        }
        st.end()
    }
}

impl<'de, W, C, O, D, K> Deserialize<'de> for Sentence<W, C, O, D, K>
where
    W: Deserialize<'de> + Part,
    C: Deserialize<'de> + Part,
    O: Deserialize<'de> + Part,
    D: Deserialize<'de> + Part,
    K: Deserialize<'de> + Part,
{
    fn deserialize<De: Deserializer<'de>>(d: De) -> Result<Self, De::Error> {
        struct V<W, C, O, D, K>(PhantomData<(W, C, O, D, K)>);

        impl<'de, W, C, O, D, K> Visitor<'de> for V<W, C, O, D, K>
        where
            W: Deserialize<'de> + Part,
            C: Deserialize<'de> + Part,
            O: Deserialize<'de> + Part,
            D: Deserialize<'de> + Part,
            K: Deserialize<'de> + Part,
        {
            type Value = Sentence<W, C, O, D, K>;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a sentence (when, if, who, do, cost)")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut m: A) -> Result<Self::Value, A::Error> {
                let (mut when, mut conds, mut who, mut then, mut cost) =
                    (None, None, None, None, None);
                while let Some(key) = m.next_key::<String>()? {
                    match key.as_str() {
                        "when" if when.is_none() => when = Some(m.next_value()?),
                        "if" if conds.is_none() => conds = Some(m.next_value()?),
                        "who" if who.is_none() => who = Some(m.next_value()?),
                        "do" if then.is_none() => then = Some(m.next_value()?),
                        "cost" if cost.is_none() => cost = Some(m.next_value()?),
                        k if FIELDS.contains(&k) => {
                            let name = FIELDS.iter().find(|&&f| f == k).unwrap();
                            return Err(de::Error::duplicate_field(name));
                        }
                        other => return Err(de::Error::unknown_field(other, &FIELDS)),
                    }
                }
                fn need<T: Part, E: de::Error>(v: Option<T>, name: &'static str) -> Result<T, E> {
                    v.or_else(T::absent)
                        .ok_or_else(|| de::Error::missing_field(name))
                }
                Ok(Sentence {
                    when: need(when, "when")?,
                    conds: need(conds, "if")?,
                    who: need(who, "who")?,
                    then: need(then, "do")?,
                    cost: need(cost, "cost")?,
                })
            }
        }

        d.deserialize_struct("Sentence", &FIELDS, V(PhantomData))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Every(i64);
    impl Part for Every {}

    #[derive(Debug, PartialEq, Default, Serialize, Deserialize)]
    struct Steps(Vec<String>);
    impl Part for Steps {
        fn absent() -> Option<Self> {
            Some(Steps::default())
        }
        fn blank(&self) -> bool {
            self.0.is_empty()
        }
    }

    type Rule = Sentence<Every, (), (), Steps, ()>;

    #[test]
    fn unused_parts_are_neither_written_nor_read() {
        let r: Rule = serde_json::from_str(r#"{"when": 30, "do": ["grow"]}"#).unwrap();
        assert_eq!(r.then.0, vec!["grow"]);
        assert_eq!(
            serde_json::to_string(&r).unwrap(),
            r#"{"when":30,"do":["grow"]}"#
        );
        let bare: Rule = serde_json::from_str(r#"{"when": 5}"#).unwrap();
        assert_eq!(serde_json::to_string(&bare).unwrap(), r#"{"when":5}"#);
    }

    #[test]
    fn missing_and_unknown_parts_are_errors() {
        assert!(serde_json::from_str::<Rule>(r#"{"do": []}"#).is_err());
        assert!(serde_json::from_str::<Rule>(r#"{"when": 1, "who": 3}"#).is_err());
        assert!(serde_json::from_str::<Rule>(r#"{"when": 1, "dd": 3}"#).is_err());
    }
}
