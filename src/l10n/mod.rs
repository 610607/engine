//! Player-facing text lives in catalogs under `locales/<lang>/`, never in rules, content data or
//! saves. Code asks for text by key: `t!("event.claimed", tile = label)`. See `docs/i18n.md`.
//!
//! Catalog files are flat JSON objects, key → string (or a list of strings for name pools).
//! `{name}` in a string is replaced by the argument of that name. Lookups fall back to the
//! default locale, then to the key itself, so a missing string shows up as its key.
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};
use std::fmt::{Display, Write};
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::OnceLock;

pub const DEFAULT: &str = "zh-CN";

/// Every bundled locale and its catalog files. Adding a language = adding a row here plus the
/// files; the `catalogs_match` test checks it has the same keys as the default. The default
/// comes first.
const BUNDLED: &[(&str, &[&str])] = &[(
    "zh-CN",
    &[
        include_str!("../../../locales/zh-CN/content.json"),
        include_str!("../../../locales/zh-CN/engine.json"),
        include_str!("../../../locales/zh-CN/events.json"),
        include_str!("../../../locales/zh-CN/battle.json"),
        include_str!("../../../locales/zh-CN/cli.json"),
    ],
)];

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

// ---------------------------------------------------------------- hidden names
//
// A game may keep some names back until the player has seen the thing work (the home opening
// keeps tag and reaction names back, #267). While a `hiding` guard is up, a mention of a hidden
// `kind`/`id` is said in plain words instead (`<kind>.<id>.plain`, else `<kind>.unseen.plain`),
// unmarked: no chip, no card. Which things are hidden is the caller's business; this layer only
// sees "kind:id" strings.

thread_local! {
    static HIDDEN: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The guard of [`hiding`]: puts the previous hidden list back.
pub struct Hiding(Option<Vec<String>>);

impl Drop for Hiding {
    fn drop(&mut self) {
        if let Some(old) = self.0.take() {
            HIDDEN.with(|h| *h.borrow_mut() = old);
        }
    }
}

/// Hide the names of `hidden` ("kind:id") until the guard drops. An empty list leaves things as
/// they are (no guard work).
pub fn hiding(hidden: Vec<String>) -> Hiding {
    if hidden.is_empty() && HIDDEN.with(|h| h.borrow().is_empty()) {
        return Hiding(None);
    }
    Hiding(Some(
        HIDDEN.with(|h| std::mem::replace(&mut *h.borrow_mut(), hidden)),
    ))
}

/// Whether `kind`/`id`'s name is being kept back.
pub fn is_hidden(kind: &str, id: &str) -> bool {
    HIDDEN.with(|h| {
        let h = h.borrow();
        !h.is_empty()
            && h.iter().any(|x| {
                x.len() == kind.len() + 1 + id.len()
                    && x.starts_with(kind)
                    && x[kind.len()..].starts_with(':')
                    && x.ends_with(id)
            })
    })
}

/// `s` with every bracketed name of a hidden thing (`[name]`, as content descriptions write tag
/// names) said in plain words instead. Only while a `hiding` guard is up.
pub fn unhide(s: String) -> String {
    HIDDEN.with(|h| {
        let h = h.borrow();
        if h.is_empty() || !s.contains('[') {
            return s;
        }
        let mut s = s;
        for k in h.iter() {
            let Some((kind, id)) = k.split_once(':') else {
                continue;
            };
            let Some(Entry::One(name)) = entry(&format!("{kind}.{id}.name")) else {
                continue;
            };
            let quoted = format!("[{name}]");
            if !s.contains(&quoted) {
                continue;
            }
            let plain = match entry(&format!("{kind}.{id}.plain"))
                .or_else(|| entry(&format!("{kind}.unseen.plain")))
            {
                Some(Entry::One(p)) => p.clone(),
                _ => continue,
            };
            s = s.replace(&quoted, &plain);
        }
        s
    })
}

/// The plain words for a hidden `kind`/`id`; `None` when its name is not hidden.
pub fn hidden_plain(kind: &str, id: &str) -> Option<String> {
    if !is_hidden(kind, id) {
        return None;
    }
    let own = format!("{kind}.{id}.plain");
    Some(if has(&own) {
        tr(&own)
    } else {
        tr(&format!("{kind}.unseen.plain"))
    })
}

// ---------------------------------------------------------------- mentions (docs/ref-contract.md)
//
// A sentence the engine renders may name things (a tag, a tile, an operative). Clients want to
// know which stretch of the text is which thing, without matching names back. While `with_refs`
// runs, `mark` wraps a name in three private-use characters that carry the thing's kind and id;
// they survive every later `t!`, `format!` and `join` unchanged, and the JSON boundary
// (`client::refs`) turns each marked string back into plain text plus a list of segments.
// Outside `with_refs` (the text client, logs, tools, saves) `mark` gives the bare name, so plain
// text is exactly what it always was. This layer knows no kinds: they are strings to it.

const MARK_OPEN: char = '\u{E000}';
const MARK_MID: char = '\u{E001}';
const MARK_CLOSE: char = '\u{E002}';

thread_local! {
    static REFS: Cell<bool> = const { Cell::new(false) };
}

/// Runs `f` with mentions marked (see above). Only the JSON boundary calls it; nothing built
/// inside may be kept past it.
pub fn with_refs<R>(f: impl FnOnce() -> R) -> R {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            REFS.with(|q| q.set(self.0));
        }
    }
    let _restore = Restore(REFS.with(|q| q.replace(true)));
    f()
}

/// Whether mentions are being marked.
pub fn refs_on() -> bool {
    REFS.with(|q| q.get())
}

/// `name` as a mention of the thing `kind`/`id` (marked only inside `with_refs`).
pub fn mark(kind: &str, id: &str, name: &str) -> String {
    if is_quiet() {
        return name.to_string();
    }
    if let Some(p) = hidden_plain(kind, id) {
        return p;
    }
    if !refs_on() {
        return name.to_string();
    }
    let name = plain(name);
    format!("{MARK_OPEN}{kind}:{id}{MARK_MID}{name}{MARK_CLOSE}")
}

/// Whether `s` holds a marked mention.
pub fn has_marks(s: &str) -> bool {
    s.contains(MARK_OPEN)
}

/// `s` with the marks taken out: the text a reader sees.
pub fn plain(s: &str) -> String {
    if !has_marks(s) {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut skip = false;
    for c in s.chars() {
        match c {
            MARK_OPEN => skip = true,
            MARK_MID => skip = false,
            MARK_CLOSE => {}
            c if !skip => out.push(c),
            _ => {}
        }
    }
    out
}

/// One stretch of a marked string: plain text, or a mention of `kind`/`id`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    pub text: String,
    pub mention: Option<(String, String)>,
}

/// Brackets a mention may sit in; they go with the mention's piece (the client draws the
/// mention as a chip in their place).
const BRACKETS: [(char, char); 4] = [('〔', '〕'), ('「', '」'), ('[', ']'), ('【', '】')];

/// `s` cut into pieces. Joining the pieces' `text` gives `plain(s)` exactly; a mention written
/// inside a pair of brackets takes the brackets into its piece.
pub fn pieces(s: &str) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    let mut text = String::new();
    let mut rest = s;
    while let Some(open) = rest.find(MARK_OPEN) {
        text.push_str(&rest[..open]);
        let after = &rest[open + MARK_OPEN.len_utf8()..];
        let (Some(mid), Some(close)) = (after.find(MARK_MID), after.find(MARK_CLOSE)) else {
            break;
        };
        let head = &after[..mid];
        let name = &after[mid + MARK_MID.len_utf8()..close];
        rest = &after[close + MARK_CLOSE.len_utf8()..];
        let (kind, id) = head.split_once(':').unwrap_or((head, ""));
        let mut shown = name.to_string();
        // Brackets right around it go with it.
        if let Some(&(o, c)) = BRACKETS
            .iter()
            .find(|(o, c)| text.ends_with(*o) && rest.starts_with(*c))
        {
            text.pop();
            shown = format!("{o}{shown}{c}");
            rest = &rest[c.len_utf8()..];
        }
        if !text.is_empty() {
            out.push(Piece {
                text: std::mem::take(&mut text),
                mention: None,
            });
        }
        out.push(Piece {
            text: shown,
            mention: Some((kind.to_string(), id.to_string())),
        });
    }
    text.push_str(&plain(rest));
    if !text.is_empty() {
        out.push(Piece {
            text,
            mention: None,
        });
    }
    out
}

/// The string for `key`, or the key itself when no catalog has it.
pub fn tr(key: &str) -> String {
    if is_quiet() {
        return String::new();
    }
    unhide(match entry(key) {
        Some(Entry::One(s)) if s.contains('{') => fill(s, &[]),
        Some(Entry::One(s)) => s.clone(),
        Some(Entry::Many(v)) => v.join(", "),
        None => key.to_string(),
    })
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
    unhide(match entry(key) {
        Some(Entry::One(s)) => fill(s, args),
        Some(Entry::Many(v)) => fill(&v.join(", "), args),
        None => key.to_string(),
    })
}

/// Item `i` of a list entry (wrapping round), or the key itself when no catalog has it.
fn item(key: &str, i: u16, args: &[(&str, &dyn Display)]) -> String {
    if is_quiet() {
        return String::new();
    }
    match entry(key) {
        Some(Entry::Many(v)) if !v.is_empty() => fill(&v[i as usize % v.len()], args),
        Some(Entry::One(s)) => fill(s, args),
        _ => format!("{key}#{i}"),
    }
}

/// Catalog names and short names can be used as parameters alongside ordinary identifiers.
fn catalog_param(name: &str) -> Option<String> {
    let (name, key) = name.split_once('|').unwrap_or((name, name));
    let (kind, rest) = name.split_once('.')?;
    let (id, field) = rest.split_once('.')?;
    if !matches!(field, "name" | "short") {
        return None;
    }
    match entry(key)? {
        Entry::One(s) => Some(mark(kind, id, s)),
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

/// Text that is kept rather than shown at once (events, generated names): a key and its
/// arguments, rendered in whatever language reads it. Content names are kept as their own keys
/// (`name("doctrine", id)`) and generated names as items of a name pool
/// (`Text::item("names.unit_index", 3)`), so they follow the language too. Keys kept this way live
/// in `locales/<lang>/events.json` (pools in `content.json`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Text {
    pub key: String,
    /// Set when `key` is a list (name pool): which item.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<u16>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub args: BTreeMap<String, Arg>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Arg {
    /// Shown as written: numbers, tile labels, generated names.
    Plain(String),
    /// Another catalog entry or phrase, rendered in the reader's language.
    Text(Text),
    /// A mention of one thing (a tile, a squad, an operative): how it reads, and which thing it
    /// is (docs/ref-contract.md).
    Ref(Mention),
}

/// A kept mention: the thing's kind and id (strings to this layer) and how it reads.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mention {
    pub kind: String,
    pub id: String,
    pub shown: Box<Arg>,
}

/// `shown` as a mention of `kind`/`id`, to keep in a [`Text`].
pub fn mention(kind: &str, id: impl ToString, shown: impl Into<Arg>) -> Arg {
    Arg::Ref(Mention {
        kind: kind.to_string(),
        id: id.to_string(),
        shown: Box::new(shown.into()),
    })
}

impl Text {
    pub fn new(key: &str) -> Text {
        Text {
            key: key.to_string(),
            item: None,
            args: BTreeMap::new(),
        }
    }

    /// Item `i` of the list entry `key` (a name pool).
    pub fn item(key: &str, i: u16) -> Text {
        Text {
            item: Some(i),
            ..Text::new(key)
        }
    }

    pub fn arg(mut self, name: &str, value: impl Into<Arg>) -> Text {
        self.args.insert(name.to_string(), value.into());
        self
    }

    pub fn render(&self) -> String {
        let rendered: Vec<String> = self.args.values().map(Arg::render).collect();
        let args: Vec<(&str, &dyn Display)> = self
            .args
            .keys()
            .zip(&rendered)
            .map(|(k, v)| (k.as_str(), v as &dyn Display))
            .collect();
        let out = match self.item {
            Some(i) => item(&self.key, i, &args),
            None => fmt(&self.key, &args),
        };
        // A content name kept as its key (`name("doctrine", id)`) is a mention of that entry.
        if let (None, Some((kind, id))) = (
            self.item,
            self.key
                .strip_suffix(".name")
                .and_then(|h| h.split_once('.')),
        ) {
            if self.args.is_empty() {
                if let Some(p) = hidden_plain(kind, id) {
                    return p;
                }
            }
        }
        match (refs_on(), self.item, self.key.strip_suffix(".name")) {
            (true, None, Some(head)) if self.args.is_empty() => match head.split_once('.') {
                Some((kind, id)) => mark(kind, id, &out),
                None => out,
            },
            _ => out,
        }
    }
}

impl std::fmt::Display for Text {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.render())
    }
}

impl Arg {
    pub fn render(&self) -> String {
        match self {
            Arg::Plain(s) => s.clone(),
            Arg::Text(t) => t.render(),
            Arg::Ref(m) => mark(&m.kind, &m.id, &m.shown.render()),
        }
    }
}

impl std::fmt::Display for Arg {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.render())
    }
}

impl From<Text> for Arg {
    fn from(t: Text) -> Arg {
        Arg::Text(t)
    }
}

macro_rules! plain_arg {
    ($($t:ty),*) => {$(
        impl From<$t> for Arg {
            fn from(v: $t) -> Arg {
                Arg::Plain(v.to_string())
            }
        }
    )*};
}
plain_arg!(String, &str, &String, i32, i64, u8, u16, u32, usize);

/// A content entry's name as a reference: `name("doctrine", "react")` → `doctrine.react.name`.
pub fn name(kind: &str, id: &str) -> Text {
    Text::new(&format!("{kind}.{id}.name"))
}

/// `txt!("key", name = value, ...)` builds a [`Text`] to keep; values are [`Arg`]s (strings,
/// numbers or other `Text`).
#[macro_export]
macro_rules! txt {
    ($key:expr) => {
        $crate::l10n::Text::new($key)
    };
    ($key:expr, $($name:ident = $val:expr),+ $(,)?) => {
        $crate::l10n::Text::new($key)$(.arg(stringify!($name), $val))+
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

    /// Kept text renders nested keys and survives a JSON round trip.
    #[test]
    fn text_renders_and_round_trips() {
        let x = crate::txt!("event.research.done", name = name("doctrine", "react"));
        let back: Text = serde_json::from_str(&serde_json::to_string(&x).unwrap()).unwrap();
        assert_eq!(back, x);
        assert_eq!(
            x.render(),
            fmt(
                "event.research.done",
                &[("name", &tr("doctrine.react.name"))]
            )
        );
        assert!(!x.render().contains('{'));
    }

    #[test]
    fn quiet_skips_text() {
        let key = "event.research.done";
        assert_eq!(
            quiet(|| (tr(key), crate::t!(key, name = 1))),
            (String::new(), String::new())
        );
        assert!(!tr(key).is_empty(), "quiet ends with its closure");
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

    #[test]
    fn pool_items_render() {
        let n = list("names.squad");
        assert_eq!(Text::item("names.squad", 1).render(), n[1]);
        assert_eq!(Text::item("names.squad", n.len() as u16 + 1).render(), n[1]);
        let x = Text::item("names.squad", 0);
        let back: Text = serde_json::from_str(&serde_json::to_string(&x).unwrap()).unwrap();
        assert_eq!(back, x);
    }
}
