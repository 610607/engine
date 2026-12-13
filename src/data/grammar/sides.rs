//! 阵营关系表的格式（#378）：两个阵营之间是什么态度。读法在规则层（`rules::sides`）。
//! 阵营是游戏给的任意值（这个游戏里是阵营类的标签）。还有参战条件（[`Join`]）：一个角色什么时候
//! 加入一场战斗。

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

/// 参战条件（#378）：一个角色什么时候加入一场战斗。自动战斗只问这个，回合里怎么打照旧。
/// 读法在规则层（`rules::sides::joins`）。
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Join {
    /// 附近有敌对的就上（敌人、守军的默认）。
    HostileNear,
    /// 跟着自己的小队打（队员的默认）；不在小队里时只在挨打时还手。
    InParty,
    /// 挨了打才还手（NPC 的默认）。
    Attacked,
    /// 不参战。
    Never,
}

/// 相对的说法（tower #653 写回）：一句话的对象，按说话的人算。读法在规则层（`rules::sides::aim`）。
/// “同伴”含自己；中立的两边都不算。对方一个都没有时，挑一个的说法什么也挑不到。
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Aim {
    /// 自己。
    #[serde(rename = "self")]
    Me,
    /// 所有友好的（含自己）。
    Ally,
    /// 所有敌对的。
    Foe,
    /// 敌对的里最前面的：游戏说“该先打”的第一个，没有就排第一的。
    Front,
    /// 敌对的里排最后的。
    Last,
    /// 敌对的里某个量最高的（量由游戏给），一样高取靠前的。
    Top,
    /// 敌对的首领（游戏说谁是），没有就排第一的。
    Lord,
}
