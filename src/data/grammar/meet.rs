//! 反应表里“两边的标签碰没碰上”的写法（#207）：不认识任何一个游戏的标签。
//!
//! 一行写“这一边带甲、那一边带乙”（[`Meet::Pair`]）或“两边带同一个”（[`Meet::Any`]）。比对在
//! [`Meet::met`]；谁和谁碰面由场合给（规则层）。

use serde::{Deserialize, Serialize};

/// 哪两个标签碰上。`T` 是游戏的标签。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Meet<T> {
    /// `["甲", "乙"]`：这一边带甲，那一边带乙。
    Pair(T, T),
    /// `"same"`：两边带着同一个标签，哪个都行。
    Any(SameTag),
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SameTag {
    Same,
}

impl<T: Copy + Eq> Meet<T> {
    /// 这一边带 `ours`、那一边带不带由 `theirs` 说：碰上了的话，是那一边的哪个标签。
    pub fn met(&self, ours: &[T], theirs: impl Fn(T) -> bool) -> Option<T> {
        match self {
            Meet::Pair(a, b) => (ours.contains(a) && theirs(*b)).then_some(*b),
            Meet::Any(SameTag::Same) => ours.iter().copied().find(|t| theirs(*t)),
        }
    }

    /// 写在行里的标签（“同一个”没有）。
    pub fn tags(&self) -> Vec<T> {
        match self {
            Meet::Pair(a, b) => vec![*a, *b],
            Meet::Any(_) => vec![],
        }
    }
}
