//! 数据层的通用部分（docs/design-v2-decouple.md“R8 记录”）：句式的格式，不认识任何一个游戏。
//!
//! 一个游戏用它要先给出自己的**词汇**（[`Vocab`]）：量的清单、事件种类、“对谁读”、标签、
//! “眼前这件事”怎么写、在哪里读，以及参数的规矩。通常都是它自己的枚举（`match` 没有兜底，漏写
//! 读法或执行函数编译不过）。这个游戏的词汇是 `data::vocab::Game`；`engine/tests/minigame.rs`
//! 是另一个游戏的。
//!
//! 这里只有格式：条件式（[`cond`]）、事件（[`event`]）、动词登记表的格式（[`verb`]）、读写足迹
//! （[`footprint`]）、反应表两边的标签怎么碰上（[`meet`]）、句式的壳（[`sentence`]：时机、条件、对谁、做什么、代价五段）、阵营关系表（[`sides`]）、陈述和它的语法（[`claim`]：见闻说的话）、数量的固定写法（[`amount`]）。分发、读条件、执行动词、定时、容器的读写在规则层（`rules`）。这个目录
//! 只许用本地化层、引擎层和自己（`tests/layers.rs` 拦）。

pub mod amount;
pub mod claim;
pub mod cond;
pub mod event;
pub mod footprint;
pub mod meet;
pub mod sentence;
pub mod sides;
pub mod verb;

pub use cond::{Cmp, Condition, Counted, Leaf, Reading, Rhs};
pub use event::{Event, Hears, Kind};
pub use footprint::{Footprint, Overlap, Touches};
pub use verb::{Verb, VerbSpec};

use crate::kernel::geom::Cell;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use std::fmt::Debug;

/// 一个游戏的词汇。实现它的通常是一个空结构体（这个游戏是 `data::vocab::Game`）。
pub trait Vocab: Copy + Debug + PartialEq + 'static {
    /// 量的名字（条件式的 `read`、事件里“和哪个量有关”）。
    type Qty: Copy + Eq + Debug + Serialize + DeserializeOwned;
    /// 事件种类（条件式的 `count`、订阅表）。
    type Kind: Kind;
    /// 对谁读（条件式的 `of`）。
    type Whom: Copy + Eq + Debug + Serialize + DeserializeOwned;
    /// 标签（条件式的 `tag`、事件里“和哪个标签有关”）。没有标签的游戏可以用 `()`。
    type Tag: Copy + Eq + Debug + Serialize + DeserializeOwned;
    /// “眼前这件事”（条件式的 `event`）怎么写。没有的游戏可以用 `()`。
    type Filter: Clone + Debug + PartialEq + Serialize + DeserializeOwned;
    /// 在哪里读（写法的检查按它分：比如战斗里和地图上）。
    type Scope: Copy + Debug;

    /// 说到一个标签的事件，数的是哪个量（标签层数）；没有就 None。
    const STACKS: Option<Self::Qty>;

    /// 条件式的 `tile` 怎么写：默认是下标，游戏可以认自己的写法（这个游戏还认格子的标签）。
    fn place<'de, D: Deserializer<'de>>(d: D) -> Result<Cell, D::Error> {
        Cell::deserialize(d)
    }

    /// 一个 `read` 的写法问题：量在这里读不读得到、参数缺了多了、`of` 写错。
    fn read_problems(r: &Reading<Self>, scope: Self::Scope, errs: &mut Vec<String>);
    /// 一个 `count` 的写法问题：这种事件在这里能不能数。
    fn count_problems(c: &Counted<Self>, scope: Self::Scope, errs: &mut Vec<String>);
    /// 一个 `event` 的写法问题。
    fn filter_problems(f: &Self::Filter, scope: Self::Scope, errs: &mut Vec<String>);
    /// `event` 里点名的标签。
    fn filter_tag(f: &Self::Filter) -> Option<Self::Tag>;
}
