//! Save codec owned by the engine, so web and iOS write byte-compatible saves.
//!
//! A save is a JSON envelope: format tag, save version, revision, device, time, checksum and the
//! state itself. While the game is iterating fast there are no migrations: when the state's shape
//! changes, its [`Saved::VERSION`] goes up and older saves are refused (the web starts a new game).
//! The envelope knows nothing about what the state holds; the mechanics layer implements
//! [`Saved`] for its state.

use crate::kernel::hash::fnv64;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A state the envelope can carry.
pub trait Saved: Serialize + DeserializeOwned {
    /// The game's format tag: a save with another tag is someone else's and is refused.
    const FORMAT: &'static str;
    /// The state's shape version; saves of any other version are refused.
    const VERSION: u32;
    fn revision(&self) -> u64;
    fn device(&self) -> &str;
    /// Game time of the save (unix seconds).
    fn saved_at(&self) -> i64;
}

#[derive(Serialize, Deserialize)]
pub struct Envelope {
    pub format: String,
    pub version: u32,
    pub revision: u64,
    pub device: String,
    pub saved_at: i64,
    pub checksum: String,
    pub state: Value,
}

/// Header without the state, for "which save is newer" decisions in a future sync.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SaveInfo {
    pub version: u32,
    pub revision: u64,
    pub device: String,
    pub saved_at: i64,
}

/// Why a save was refused. The engine layer carries no text: [`SaveError::key`] is the catalog
/// key (the engine's own `locales/<lang>/core.json` has a sentence for each), the fields are its
/// arguments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveError {
    /// Not a save envelope at all (`err`: what the parser said).
    Unreadable {
        err: String,
    },
    /// Another game's format tag.
    NotOurs,
    TooNew {
        version: u32,
        current: u32,
    },
    TooOld {
        version: u32,
        current: u32,
    },
    Checksum,
    /// The envelope is fine but the state inside does not fit the game's type.
    BadShape {
        err: String,
    },
}

impl SaveError {
    pub fn key(&self) -> &'static str {
        match self {
            SaveError::Unreadable { .. } => "err.save.unreadable",
            SaveError::NotOurs => "err.save.not_ours",
            SaveError::TooNew { .. } => "err.save.too_new",
            SaveError::TooOld { .. } => "err.save.too_old",
            SaveError::Checksum => "err.save.checksum",
            SaveError::BadShape { .. } => "err.save.bad_shape",
        }
    }
}

fn unreadable(e: serde_json::Error) -> SaveError {
    SaveError::Unreadable { err: e.to_string() }
}

pub fn encode<S: Saved>(state: &S) -> String {
    let value = serde_json::to_value(state).expect("state serialises");
    let body = serde_json::to_string(&value).expect("value serialises");
    let env = Envelope {
        format: S::FORMAT.into(),
        version: S::VERSION,
        revision: state.revision(),
        device: state.device().to_string(),
        saved_at: state.saved_at(),
        checksum: fnv64(body.as_bytes()),
        state: value,
    };
    serde_json::to_string(&env).expect("envelope serialises")
}

pub fn info(json: &str) -> Result<SaveInfo, SaveError> {
    let env: Envelope = serde_json::from_str(json).map_err(unreadable)?;
    Ok(SaveInfo {
        version: env.version,
        revision: env.revision,
        device: env.device,
        saved_at: env.saved_at,
    })
}

pub fn decode<S: Saved>(json: &str) -> Result<S, SaveError> {
    let env: Envelope = serde_json::from_str(json).map_err(unreadable)?;
    if env.format != S::FORMAT {
        return Err(SaveError::NotOurs);
    }
    let (version, current) = (env.version, S::VERSION);
    if version > current {
        return Err(SaveError::TooNew { version, current });
    }
    if version < current {
        return Err(SaveError::TooOld { version, current });
    }
    let body = serde_json::to_string(&env.state).map_err(unreadable)?;
    if fnv64(body.as_bytes()) != env.checksum {
        return Err(SaveError::Checksum);
    }
    serde_json::from_value(env.state).map_err(|e| SaveError::BadShape { err: e.to_string() })
}

/// Later of two saves of the same game: higher revision wins, then later time, then device name
/// (only so the choice is deterministic).
pub fn newer<'a>(a: &'a SaveInfo, b: &'a SaveInfo) -> &'a SaveInfo {
    let ka = (a.revision, a.saved_at, &a.device);
    let kb = (b.revision, b.saved_at, &b.device);
    if kb > ka {
        b
    } else {
        a
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newer_prefers_revision() {
        let a = SaveInfo {
            version: 1,
            revision: 5,
            device: "web".into(),
            saved_at: 100,
        };
        let b = SaveInfo {
            version: 1,
            revision: 6,
            device: "ios".into(),
            saved_at: 50,
        };
        assert_eq!(newer(&a, &b), &b);
    }

    #[derive(Serialize, Deserialize)]
    struct One(u32);
    impl Saved for One {
        const FORMAT: &'static str = "one";
        const VERSION: u32 = 2;
        fn revision(&self) -> u64 {
            0
        }
        fn device(&self) -> &str {
            ""
        }
        fn saved_at(&self) -> i64 {
            0
        }
    }

    #[test]
    fn refusals_say_why() {
        let good = encode(&One(7));
        assert_eq!(decode::<One>(&good).unwrap().0, 7);
        assert!(matches!(
            decode::<One>("nope"),
            Err(SaveError::Unreadable { .. })
        ));
        let swap = |from: &str, to: &str| good.replace(from, to);
        assert_eq!(
            decode::<One>(&swap("\"one\"", "\"two\"")).err(),
            Some(SaveError::NotOurs)
        );
        assert_eq!(
            decode::<One>(&swap("\"version\":2", "\"version\":3")).err(),
            Some(SaveError::TooNew {
                version: 3,
                current: 2
            })
        );
        assert_eq!(
            decode::<One>(&swap("\"version\":2", "\"version\":1")).err(),
            Some(SaveError::TooOld {
                version: 1,
                current: 2
            })
        );
        assert_eq!(
            decode::<One>(&swap("\"state\":7", "\"state\":8")).err(),
            Some(SaveError::Checksum)
        );
        // 每种拒绝在引擎自带的文字表里都有一句。
        for e in [
            SaveError::Unreadable { err: String::new() },
            SaveError::NotOurs,
            SaveError::TooNew {
                version: 0,
                current: 0,
            },
            SaveError::TooOld {
                version: 0,
                current: 0,
            },
            SaveError::Checksum,
            SaveError::BadShape { err: String::new() },
        ] {
            assert!(e.key().starts_with("err.save."));
        }
    }
}
