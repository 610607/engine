//! 翻面：一件东西身上的标签，谁看得出来。卡牌的盖牌、RPG 里没鉴定的道具、伪装的人、暗藏的通缉
//! 都是同一种写法，不另做“卡牌”：
//!
//! - 朝上（[`Face::Up`]）：明的标签谁都看得出；暗的（游戏说哪些是暗的）要知道它是怎么来的。
//! - 盖着（[`Face::Covered`]）：只看得出盖面上的（卡背、伪装的身份）；知道它是什么的人（看过牌、
//!   鉴定过、认出来了）照朝上的读。
//!
//! “知道”由游戏回答，通常问见闻（`rules::lore`）。

use serde::{Deserialize, Serialize};

/// 朝上还是盖着。
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Face {
    #[default]
    Up,
    Covered,
}

impl Face {
    pub fn is_up(&self) -> bool {
        *self == Face::Up
    }

    /// 翻过来。
    pub fn flip(self) -> Face {
        match self {
            Face::Up => Face::Covered,
            Face::Covered => Face::Up,
        }
    }
}

/// 游戏给的：一件东西的标签哪些在盖面上、哪些是暗的，看的人知道些什么。
pub trait Sight<T> {
    /// 盖着时露在外面的（卡背、伪装的身份）。
    fn cover(&self, tag: T) -> bool;
    /// 朝上时也要知道来历才看得出的。
    fn secret(&self, tag: T) -> bool;
    /// 看的人知不知道这件东西是什么（盖着时用）。
    fn knows_what(&self) -> bool;
    /// 看的人知不知道这个暗标签是怎么来的。
    fn knows_tag(&self, tag: T) -> bool;
}

/// 这个标签看不看得出来。
pub fn shows<T: Copy>(tag: T, face: Face, s: &impl Sight<T>) -> bool {
    if face == Face::Covered && !s.knows_what() {
        return s.cover(tag);
    }
    !s.secret(tag) || s.knows_tag(tag)
}

/// `tags` 里看得出来的，按原来的先后。
pub fn shown<T: Copy>(tags: &[T], face: Face, s: &impl Sight<T>) -> Vec<T> {
    tags.iter()
        .copied()
        .filter(|&t| shows(t, face, s))
        .collect()
}
