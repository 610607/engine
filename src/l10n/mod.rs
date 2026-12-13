//! Player-facing text lives in catalogs under `locales/<lang>/`, never in rules, content data or
//! saves. Code asks for text by key: `t!("event.claimed", tile = label)`.
//!
//! Catalog files are flat JSON objects, key → string (or a list of strings for name pools).
//! `{name}` in a string is replaced by the argument of that name. Lookups fall back to the
//! default locale, then to the key itself, so a missing string shows up as its key.
use serde::Deserialize;
use std::cell::Cell;
use std::collections::HashMap;
use std::fmt::{Display, Write};
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::OnceLock;

pub const DEFAULT: &str = "zh-CN";

// Every bundled locale and its catalog files, written by `build.rs`: the engine's own
// `locales/<lang>/core.json`, then the files the game lists in `bundle.json` under
// `ENGINE_LOCALES_DIR`. Adding a language = a row in that list plus the files; the
// `catalogs_match` test checks it has the same keys as the default. The default comes first.
include!(concat!(env!("OUT_DIR"), "/bundled.rs"));

#[derive(Deserialize, Clone, Debug)]
#[serde(untagged)]
pub enum Entry {
    One(String),
    Many(Vec<String>),
}

/// Lookups run inside forecasts, so keys use a cheap hash (FNV-1a) rather than SipHash; the keys
/// are our own, not player input.
#[derive(Default)]
pub struct KeyHasher(u64);

impl Hasher for KeyHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        let mut h = if self.0 == 0 {
            0xcbf2_9ce4_8422_2325
        } else {
            self.0
        };
        for b in bytes {
            h = (h ^ *b as u64).wrapping_mul(0x0100_0000_01b3);
        }
        self.0 = h;
    }
}

pub type Catalog = HashMap<String, Entry, BuildHasherDefault<KeyHasher>>;

/// One catalog per row of `BUNDLED`, in the same order.
fn catalogs() -> &'static [Catalog] {
    static C: OnceLock<Vec<Catalog>> = OnceLock::new();
    C.get_or_init(|| {
        BUNDLED
            .iter()
            .map(|(lang, files)| {
                let mut cat = Catalog::default();
                for f in *files {
                    let part: HashMap<String, Entry> =
                        serde_json::from_str(f).unwrap_or_else(|e| panic!("locales/{lang}: {e}"));
                    for (k, v) in part {
                        if cat.insert(k.clone(), v).is_some() {
                            panic!("locales/{lang}: key {k} defined twice");
                        }
                    }
                }
                cat
            })
            .collect()
    })
}

/// Index into `BUNDLED`.
static ACTIVE: AtomicUsize = AtomicUsize::new(0);

pub fn locales() -> Vec<&'static str> {
    BUNDLED.iter().map(|(l, _)| *l).collect()
}

pub fn locale() -> &'static str {
    BUNDLED[ACTIVE.load(Ordering::Relaxed)].0
}

/// Content names are filled in when content first loads, so pick the language before that.
pub fn set_locale(lang: &str) -> Result<(), String> {
    let Some(i) = BUNDLED.iter().position(|(l, _)| *l == lang) else {
        return Err(format!("unknown locale {lang}"));
    };
    if FROZEN.load(Ordering::Relaxed) && BUNDLED[i].0 != locale() {
        return Err("set the locale before the engine starts".into());
    }
    ACTIVE.store(i, Ordering::Relaxed);
    Ok(())
}

/// Set once content has loaded (the data layer calls it): content names are filled in from the
/// active language, so it cannot change afterwards.
static FROZEN: AtomicBool = AtomicBool::new(false);

pub fn freeze() {
    FROZEN.store(true, Ordering::Relaxed);
}

fn entry(key: &str) -> Option<&'static Entry> {
    let c = catalogs();
    c[ACTIVE.load(Ordering::Relaxed)]
        .get(key)
        .or_else(|| c[0].get(key))
}

pub fn has(key: &str) -> bool {
    entry(key).is_some()
}

thread_local! {
    static QUIET: Cell<bool> = const { Cell::new(false) };
}

/// Runs `f` with every lookup returning an empty string. Battles that keep no log run many
/// times inside each forecast and throw their text away; this skips building it. Nothing that
/// runs inside may keep text or decide anything by it.
pub fn quiet<R>(f: impl FnOnce() -> R) -> R {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            QUIET.with(|q| q.set(self.0));
        }
    }
    let _restore = Restore(QUIET.with(|q| q.replace(true)));
    f()
}

fn is_quiet() -> bool {
    QUIET.with(|q| q.get())
}

/// The string for `key`, or the key itself when no catalog has it.
pub fn tr(key: &str) -> String {
    if is_quiet() {
        return String::new();
    }
    match entry(key) {
        Some(Entry::One(s)) if s.contains('{') => fill(s, &[]),
        Some(Entry::One(s)) => s.clone(),
        Some(Entry::Many(v)) => v.join(", "),
        None => key.to_string(),
    }
}

/// How many items a list entry (name pool) has. Every locale must have the same count, so the
/// game picks the same names whatever language it shows (`catalogs_match`).
pub fn list_len(key: &str) -> usize {
    match entry(key) {
        Some(Entry::Many(v)) => v.len(),
        Some(Entry::One(_)) => 1,
        None => 0,
    }
}

/// A list entry (name pools).
pub fn list(key: &str) -> Vec<String> {
    match entry(key) {
        Some(Entry::Many(v)) => v.clone(),
        Some(Entry::One(s)) => vec![s.clone()],
        None => vec![],
    }
}

/// `tr` with `{name}` placeholders filled from `args`.
pub fn fmt(key: &str, args: &[(&str, &dyn Display)]) -> String {
    if is_quiet() {
        return String::new();
    }
    match entry(key) {
        Some(Entry::One(s)) => fill(s, args),
        Some(Entry::Many(v)) => fill(&v.join(", "), args),
        None => key.to_string(),
    }
}

/// Catalog names and short names can be used as parameters alongside ordinary identifiers.
fn catalog_param(name: &str) -> Option<String> {
    let (name, key) = name.split_once('|').unwrap_or((name, name));
    let (_, rest) = name.split_once('.')?;
    let (_, field) = rest.split_once('.')?;
    if !matches!(field, "name" | "short") {
        return None;
    }
    match entry(key)? {
        Entry::One(s) => Some(s.clone()),
        Entry::Many(_) => None,
    }
}

pub fn fill(template: &str, args: &[(&str, &dyn Display)]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let close = after.find('}');
        let name = close.map(|c| &after[..c]).unwrap_or("");
        let ident = !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '|'));
        match (close, ident) {
            (Some(c), true) => {
                match args.iter().find(|(n, _)| *n == name) {
                    Some((_, v)) => {
                        let _ = write!(out, "{v}");
                    }
                    None => match catalog_param(name) {
                        Some(s) => out.push_str(&s),
                        None => out.push_str(&rest[open..open + c + 2]),
                    },
                }
                rest = &after[c + 1..];
            }
            _ => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// `t!("key")` or `t!("key", name = value, ...)`; values only need `Display`.
#[macro_export]
macro_rules! t {
    ($key:expr) => {
        $crate::l10n::tr($key)
    };
    ($key:expr, $($name:ident = $val:expr),+ $(,)?) => {
        $crate::l10n::fmt($key, &[$((stringify!($name), &($val) as &dyn ::std::fmt::Display)),+])
    };
}

/// Every key of a bundled locale, for tests and tools.
pub fn keys(lang: &str) -> Vec<String> {
    let mut k: Vec<String> = BUNDLED
        .iter()
        .position(|(l, _)| *l == lang)
        .map(|i| catalogs()[i].keys().cloned().collect())
        .unwrap_or_default();
    k.sort();
    k
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_placeholders() {
        assert_eq!(
            fill("{a} to {b}, {c}", &[("a", &1), ("b", &"2")]),
            "1 to 2, {c}"
        );
        assert_eq!(fill("no placeholders", &[]), "no placeholders");
        assert_eq!(
            fill(r#"{"squad":{sq},"m":[1]}"#, &[("sq", &4)]),
            r#"{"squad":4,"m":[1]}"#
        );
    }

    #[test]
    fn missing_key_shows_itself() {
        assert_eq!(tr("no.such.key"), "no.such.key");
    }

    #[test]
    fn catalogs_match() {
        let base = keys(DEFAULT);
        assert!(!base.is_empty());
        let len = |i: usize, k: &str| match catalogs()[i].get(k) {
            Some(Entry::Many(v)) => Some(v.len()),
            _ => None,
        };
        for (i, l) in locales().into_iter().enumerate() {
            assert_eq!(
                keys(l),
                base,
                "locale {l} has different keys from {DEFAULT}"
            );
            for k in &base {
                assert_eq!(
                    len(i, k),
                    len(0, k),
                    "locale {l}: list {k} has a different length"
                );
            }
        }
    }
}
