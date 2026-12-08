//! 陈述（#462）：不认识任何一个游戏。
//!
//! 设计者 12-08：见闻是一句按语法拼起来的陈述，不限形式；先做主谓宾，给以后留空间。
//!
//! 一句陈述（[`Statement`]）是一个谓语（游戏登记的动词，[`Words::Verb`]，例：“带着”“偷了”
//! “说”）加上按**角色**填的成分（[`Words::Role`]，例：主语、宾语、地点、时候）。主谓宾只是两种
//! 角色；以后多一种角色（工具、原因……）只是游戏多登记一种，存法不变。成分是一个词（[`Term`]）：
//! 一个人或东西、一个标签、一个数、另一句陈述（“丙说〈乙偷了丁〉”），或者一个空位（模式用）。
//!
//! **语法**是游戏给的一张表（[`Grammar`]）：每个动词收哪些角色、每个角色填哪一类词、哪些必填。
//! [`Grammar::check`] 照它查一句陈述合不合语法。成分的先后不算意思（按角色排），所以写的时候
//! 不限顺序。
//!
//! - 写法（内容里）：`{"v": "has", "s": {"noun": ...}, "o": {"sign": "prince"}}`，键是角色名；
//!   空位 `{"var": 0}`，数 `{"n": 3}`，嵌一句 `{"says": {...}}`。
//! - 匹配（[`Statement::matches`]）：模式里的空位按编号绑定，同一个空位两处要绑到同一个词；模式
//!   没写的角色不管。
//! - 编号（[`Claims`]）：一张表里每句陈述一个编号（同一句同一个号），见闻存编号
//!   （`rules::lore::Said<u32>`），存档存表。
//!
//! “对还是不对”不在陈述里：认为它成立、不成立是见闻的事（`rules::lore::Said`）。

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt::Debug;

/// 一个游戏拼陈述用的词。
pub trait Words: Copy + Debug + PartialEq + Eq + Ord + 'static {
    /// 人或东西（通常是行号、实体号）。
    type Thing: Copy + Debug + Eq + Ord + Serialize + DeserializeOwned;
    /// 谓语（游戏登记的动词）。
    type Verb: Copy + Debug + Eq + Ord + Serialize + DeserializeOwned;
    /// 角色（主语、宾语……），写法里是键名，所以要能当 JSON 的键（通常是只有名字的枚举）。
    type Role: Copy + Debug + Eq + Ord + Serialize + DeserializeOwned;
    /// 标签。
    type Label: Copy + Debug + Eq + Ord + Serialize + DeserializeOwned;
}

/// 陈述里的一个词。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", bound = "")]
pub enum Term<W: Words> {
    Noun(W::Thing),
    Sign(W::Label),
    N(i32),
    /// 另一句陈述。
    Says(Box<Statement<W>>),
    /// 空位（模式里用）：同一个编号绑同一个词。
    Var(u8),
}

/// 一个角色填哪一类词。
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fill {
    Noun,
    Sign,
    N,
    Says,
    /// 哪类都行。
    Any,
}

impl<W: Words> Term<W> {
    /// 是不是这一类（空位哪类都算）。
    pub fn is(&self, f: Fill) -> bool {
        matches!(
            (f, self),
            (Fill::Any, _)
                | (_, Term::Var(_))
                | (Fill::Noun, Term::Noun(_))
                | (Fill::Sign, Term::Sign(_))
                | (Fill::N, Term::N(_))
                | (Fill::Says, Term::Says(_))
        )
    }

    /// 这个词（模式）对不对得上 `x`：空位没绑就绑上，绑过就要一样。
    pub fn matches(&self, x: &Term<W>, binds: &mut Binds<W>) -> bool {
        match self {
            Term::Var(i) => {
                let i = *i as usize;
                if binds.len() <= i {
                    binds.resize(i + 1, None);
                }
                match &binds[i] {
                    Some(b) => b == x,
                    None => {
                        binds[i] = Some(x.clone());
                        true
                    }
                }
            }
            Term::Says(p) => matches!(x, Term::Says(s) if p.matches(s, binds)),
            _ => self == x,
        }
    }

    /// 有没有空位。
    pub fn is_open(&self) -> bool {
        match self {
            Term::Var(_) => true,
            Term::Says(s) => s.is_open(),
            _ => false,
        }
    }

    /// 把空位换成绑到的词（没绑的留着）。
    pub fn fill(&self, binds: &Binds<W>) -> Term<W> {
        match self {
            Term::Var(i) => binds
                .get(*i as usize)
                .and_then(|b| b.clone())
                .unwrap_or(Term::Var(*i)),
            Term::Says(s) => Term::Says(Box::new(s.fill(binds))),
            x => x.clone(),
        }
    }
}

/// 谓语 + 按角色填的成分。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(bound = "")]
pub struct Statement<W: Words> {
    #[serde(rename = "v")]
    pub verb: W::Verb,
    #[serde(flatten)]
    pub roles: BTreeMap<W::Role, Term<W>>,
}

/// 空位绑到的词，按空位编号。
pub type Binds<W> = Vec<Option<Term<W>>>;

impl<W: Words> Statement<W> {
    pub fn new(verb: W::Verb) -> Self {
        Statement {
            verb,
            roles: BTreeMap::new(),
        }
    }

    /// 填一个角色。
    pub fn with(mut self, role: W::Role, t: Term<W>) -> Self {
        self.roles.insert(role, t);
        self
    }

    pub fn part(&self, role: W::Role) -> Option<&Term<W>> {
        self.roles.get(&role)
    }

    /// 这句（模式）对不对得上 `x`，空位绑进 `binds`：谓语一样，模式写了的每个角色 `x` 都有
    /// 而且对得上（模式没写的角色不管）。对不上时 `binds` 可能绑了一半，要重来先拷一份。
    pub fn matches(&self, x: &Statement<W>, binds: &mut Binds<W>) -> bool {
        self.verb == x.verb
            && self
                .roles
                .iter()
                .all(|(r, p)| x.roles.get(r).is_some_and(|t| p.matches(t, binds)))
    }

    /// 有没有空位。
    pub fn is_open(&self) -> bool {
        self.roles.values().any(Term::is_open)
    }

    /// 把空位换成绑到的词。
    pub fn fill(&self, binds: &Binds<W>) -> Statement<W> {
        Statement {
            verb: self.verb,
            roles: self
                .roles
                .iter()
                .map(|(r, t)| (*r, t.fill(binds)))
                .collect(),
        }
    }
}

/// 一个动词收的一个角色。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound = "")]
pub struct Slot<W: Words> {
    pub role: W::Role,
    pub fill: Fill,
    /// 必填。
    #[serde(default)]
    pub needed: bool,
}

/// 语法：每个动词收哪些角色。游戏登记（通常写在内容里）。写法就是“动词 → 角色表”。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound = "", transparent)]
pub struct Grammar<W: Words> {
    pub verbs: BTreeMap<W::Verb, Vec<Slot<W>>>,
}

impl<W: Words> Default for Grammar<W> {
    fn default() -> Self {
        Grammar {
            verbs: BTreeMap::new(),
        }
    }
}

impl<W: Words> Grammar<W> {
    /// 一句陈述哪里不合语法（嵌着的句子也查）；空的就是合。
    pub fn check(&self, s: &Statement<W>) -> Vec<String> {
        let mut errs = Vec::new();
        self.check_into(s, &mut errs);
        errs
    }

    fn check_into(&self, s: &Statement<W>, errs: &mut Vec<String>) {
        let Some(slots) = self.verbs.get(&s.verb) else {
            errs.push(format!("{:?}: not a verb of this grammar", s.verb));
            return;
        };
        for sl in slots {
            match s.roles.get(&sl.role) {
                None if sl.needed => errs.push(format!("{:?}: needs {:?}", s.verb, sl.role)),
                Some(t) if !t.is(sl.fill) => errs.push(format!(
                    "{:?}: {:?} takes {:?}, got {t:?}",
                    s.verb, sl.role, sl.fill
                )),
                _ => {}
            }
        }
        for (r, t) in &s.roles {
            if !slots.iter().any(|sl| sl.role == *r) {
                errs.push(format!("{:?}: takes no {r:?}", s.verb));
            }
            if let Term::Says(inner) = t {
                self.check_into(inner, errs);
            }
        }
    }
}

/// 一张陈述表：每句一个编号，同一句同一个号（只增不删，编号就是先后）。读档后索引是空的，
/// 用到时重建；比较两张表只比句子。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(bound = "")]
pub struct Claims<W: Words> {
    said: Vec<Statement<W>>,
    #[serde(skip)]
    ids: BTreeMap<Statement<W>, u32>,
}

impl<W: Words> PartialEq for Claims<W> {
    fn eq(&self, other: &Self) -> bool {
        self.said == other.said
    }
}

impl<W: Words> Eq for Claims<W> {}

impl<W: Words> Default for Claims<W> {
    fn default() -> Self {
        Claims {
            said: Vec::new(),
            ids: BTreeMap::new(),
        }
    }
}

impl<W: Words> Claims<W> {
    /// 这句的编号（第一次见到时编新号）。有空位的陈述是模式，不进表。
    pub fn id(&mut self, s: Statement<W>) -> u32 {
        assert!(!s.is_open(), "a pattern is not a claim: {s:?}");
        if self.ids.len() != self.said.len() {
            self.reindex();
        }
        if let Some(&i) = self.ids.get(&s) {
            return i;
        }
        let i = self.said.len() as u32;
        self.ids.insert(s.clone(), i);
        self.said.push(s);
        i
    }

    /// 已经编过号的话是几号。
    pub fn find(&self, s: &Statement<W>) -> Option<u32> {
        match self.ids.get(s) {
            Some(&i) => Some(i),
            // 读档后还没重建索引：逐句找。
            None if self.ids.len() != self.said.len() => {
                self.said.iter().position(|x| x == s).map(|i| i as u32)
            }
            None => None,
        }
    }

    /// 第 `i` 句。
    pub fn get(&self, i: u32) -> Option<&Statement<W>> {
        self.said.get(i as usize)
    }

    pub fn len(&self) -> usize {
        self.said.len()
    }

    pub fn is_empty(&self) -> bool {
        self.said.is_empty()
    }

    /// 对得上模式 `p` 的句子（编号、绑定），按编号先后。
    pub fn matching<'a>(
        &'a self,
        p: &'a Statement<W>,
    ) -> impl Iterator<Item = (u32, Binds<W>)> + 'a {
        self.said.iter().enumerate().filter_map(move |(i, s)| {
            let mut b = Vec::new();
            p.matches(s, &mut b).then_some((i as u32, b))
        })
    }

    fn reindex(&mut self) {
        self.ids = self
            .said
            .iter()
            .enumerate()
            .map(|(i, s)| (s.clone(), i as u32))
            .collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
    struct W;
    #[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    enum R {
        S,
        O,
        At,
    }
    impl Words for W {
        type Thing = u8;
        type Verb = char;
        type Role = R;
        type Label = char;
    }

    fn has(who: Term<W>, tag: char) -> Statement<W> {
        Statement::new('h')
            .with(R::S, who)
            .with(R::O, Term::Sign(tag))
    }

    fn says(who: u8, s: Statement<W>) -> Statement<W> {
        Statement::new('s')
            .with(R::S, Term::Noun(who))
            .with(R::O, Term::Says(Box::new(s)))
    }

    fn grammar() -> Grammar<W> {
        let slot = |role, fill, needed| Slot { role, fill, needed };
        Grammar {
            verbs: [
                (
                    'h',
                    vec![slot(R::S, Fill::Noun, true), slot(R::O, Fill::Sign, true)],
                ),
                (
                    's',
                    vec![
                        slot(R::S, Fill::Noun, true),
                        slot(R::O, Fill::Says, true),
                        slot(R::At, Fill::N, false),
                    ],
                ),
            ]
            .into_iter()
            .collect(),
        }
    }

    /// 设计者的例子写成陈述：“乙 带着 王子”“丙 说〈乙 带着 乞丐〉”；模式“?0 带着 王子”。
    #[test]
    fn statements_nest_and_patterns_bind() {
        let yi_prince = has(Term::Noun(1), 'p');
        let bing_says = says(2, has(Term::Noun(1), 'b'));
        let mut b = Vec::new();
        assert!(has(Term::Var(0), 'p').matches(&yi_prince, &mut b));
        assert_eq!(b, vec![Some(Term::Noun(1))]);
        // 同一个空位两处要一样：“?0 说〈?0 带着 ?1〉”对不上“丙说〈乙…〉”。
        let selfish = Statement::new('s')
            .with(R::S, Term::Var(0))
            .with(R::O, Term::Says(Box::new(has(Term::Var(0), 'b'))));
        assert!(!selfish.matches(&bing_says, &mut Vec::new()));
        let open = Statement::new('s')
            .with(R::S, Term::Var(0))
            .with(R::O, Term::Says(Box::new(has(Term::Var(1), 'b'))));
        let mut b = Vec::new();
        assert!(open.matches(&bing_says, &mut b));
        assert_eq!(open.fill(&b), bing_says);
        // 模式没写的角色不管：“丙 在 3 点 说〈…〉”也对得上。
        let later = bing_says.clone().with(R::At, Term::N(3));
        assert!(open.matches(&later, &mut Vec::new()));
        assert!(open.is_open() && !bing_says.is_open());
    }

    /// 语法：动词收哪些角色、填什么、哪些必填；嵌着的句子也查。
    #[test]
    fn the_grammar_says_what_a_verb_takes() {
        let g = grammar();
        assert!(g.check(&says(2, has(Term::Noun(1), 'b'))).is_empty());
        assert_eq!(
            g.check(&Statement::new('h').with(R::S, Term::Noun(1)))
                .len(),
            1
        );
        assert_eq!(
            g.check(&has(Term::Noun(1), 'b').with(R::At, Term::N(1)))
                .len(),
            1
        );
        assert_eq!(g.check(&says(2, Statement::new('x'))).len(), 1);
        assert_eq!(g.check(&has(Term::N(1), 'b')).len(), 1);
    }

    /// 同一句同一个号；读档后（索引没存）照样认得。
    #[test]
    fn a_table_numbers_each_statement_once() {
        let mut t: Claims<W> = Claims::default();
        let a = t.id(has(Term::Noun(1), 'p'));
        let b = t.id(has(Term::Noun(2), 'p'));
        assert_eq!((a, b), (0, 1));
        assert_eq!(t.id(has(Term::Noun(1), 'p')), 0);
        let json = serde_json::to_string(&t).unwrap();
        let mut back: Claims<W> = serde_json::from_str(&json).unwrap();
        assert_eq!(back.find(&has(Term::Noun(2), 'p')), Some(1));
        assert_eq!(back.id(has(Term::Noun(2), 'p')), 1);
        assert_eq!(back.id(has(Term::Noun(3), 'p')), 2);
        let found: Vec<u32> = back
            .matching(&has(Term::Var(0), 'p'))
            .map(|(i, _)| i)
            .collect();
        assert_eq!(found, vec![0, 1, 2]);
    }

    /// 写法：键是角色名，先后随便。
    #[test]
    fn the_written_form_reads_back_in_any_order() {
        let a: Statement<W> =
            serde_json::from_str(r#"{"v": "h", "s": {"var": 0}, "o": {"sign": "p"}}"#).unwrap();
        let b: Statement<W> =
            serde_json::from_str(r#"{"o": {"sign": "p"}, "s": {"var": 0}, "v": "h"}"#).unwrap();
        assert_eq!(a, has(Term::Var(0), 'p'));
        assert_eq!(a, b);
        let n: Statement<W> = serde_json::from_str(
            r#"{"v": "s", "s": {"noun": 2}, "o": {"says": {"v": "h", "s": {"noun": 1}, "o": {"sign": "b"}}}, "at": {"n": 3}}"#,
        )
        .unwrap();
        assert_eq!(n.part(R::At), Some(&Term::N(3)));
        assert!(grammar().check(&n).is_empty());
    }
}
