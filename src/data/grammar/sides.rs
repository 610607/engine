//! 阵营关系表的格式（#378）：两个阵营之间是什么态度。读法在规则层（`rules::sides`）。
//! 阵营是游戏给的任意值（这个游戏里是阵营类的标签）。

use serde::{Deserialize, Serialize};

/// 两方之间的态度。
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stance {
    Friendly,
    Neutral,
    Hostile,
}

/// 关系表的一行：这两个阵营之间（不分先后）是什么态度。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Relation<F> {
    pub a: F,
    pub b: F,
    pub is: Stance,
}
