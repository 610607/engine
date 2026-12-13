//! 引擎层：不认识任何游戏规则的基础设施。棋盘几何（不知道尺寸，尺寸在 `data::board`）、种子随机、离散事件时钟、存档信封、哈希和实体表，
//! 还有只认整数的查表算法（成对索引 [`pairs`]、待算名单和组合编号 [`dirty`]）和定点倍率（[`ratio`]）。
//! Nothing here names a resource, a tile kind or a mechanic; the mechanics layer plugs into the
//! clock through [`clock::Timeline`], into the save envelope through [`save::Saved`] and keeps its
//! entities in [`entity::Store`] with a state type of its own.

pub mod clock;
pub mod cols;
pub mod dirty;
pub mod entity;
pub mod geom;
pub mod hash;
pub mod pairs;
pub mod ratio;
pub mod rng;
pub mod save;
