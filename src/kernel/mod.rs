//! 引擎层：不认识任何游戏规则的基础设施。种子随机、离散事件时钟、存档信封、哈希和实体表，
//! 还有定点倍率（[`ratio`]）和大数（[`big`]，会涨过定点上限的累计量）。
//! Nothing here names a resource, a tile kind or a mechanic; the mechanics layer plugs into the
//! clock through [`clock::Timeline`], into the save envelope through [`save::Saved`] and keeps its
//! entities in [`entity::Store`] with a state type of its own.

pub mod big;
#[cfg(feature = "store")]
pub mod clock;
pub mod cols;
#[cfg(feature = "store")]
pub mod entity;
pub mod hash;
pub mod machine;
pub mod ratio;
pub mod rng;
#[cfg(feature = "store")]
pub mod save;
