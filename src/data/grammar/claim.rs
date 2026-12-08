//! 陈述（#462）：不认识任何一个游戏。
//!
//! 设计者 12-08：见闻是一句按语法拼起来的陈述，不限形式；先做主谓宾，给以后留空间。
//!
//! 一句陈述（[`Statement`]）是一个谓语（游戏登记的动词，[`Words::Verb`]，例：“带着”“偷了”
//! “说”）加上按**角色**填的成分（[`Words::Role`]，例：主语、宾语、地点、时候）。主谓宾只是两种
//! 角色；以后多一种角色（工具、原因……）只是游戏多登记一种，存法不变。成分是一个词（[`Term`]）：
//! 一个人或东西、一个标签、一个数、另一句陈述（“丙说〈乙偷了丁〉”：里面那句先进表编号，外面
//! 只存编号），或者一个空位（模式用）。
//!
//! **语法**是游戏给的一张表（[`Grammar`]）：每个动词收哪些角色、每个角色填哪一类词（标签还可以
//! 限定是哪一族的）、哪些必填、哪些是**排斥位**。[`Grammar::check`] 照它查一句陈述合不合语法，
//! 错处是结构（[`Bad`]）。成分的先后不算意思（按角色排），所以写的时候不限顺序。
//!
//! **排斥位**（设计者 12-08）：同一处只能有一个值，新说法顶掉旧说法（“乙是王子”和“乙是乞丐”
//! 说的是同一件事：乙的身份）。“同一件事”由语法算（[`Grammar::about`]：把排斥位换成它的族，
//! 没有族的去掉），见闻按它改认知（`rules::lore::Lore::revise`）。
//!
//! - 写法（内容里）：`{"v": "has", "s": {"noun": ...}, "o": {"sign": "prince"}}`，键是角色名；
//!   空位 `{"var": 0}`，数 `{"n": 3}`，嵌一句 `{"says": 编号}`。
//! - 匹配（[`Statement::matches`]）：模式里的空位按编号绑定，同一个空位两处要绑到同一个词；模式
//!   没写的角色不管。嵌着的句子按编号比（要匹配里面那句，先在表里找到它）。
//! - 编号（[`Claims`]）：一张表里每句陈述一个编号（同一句同一个号），见闻存编号
//!   （`rules::lore::Said<u32>`），存档存表。
//! - 不做推理：表里只有说过的话，不从几句推出新的一句（设计者 12-08）。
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

    /// 标签 `l` 在不在 `family` 这一族里（族本身也是标签；自己算在自己里）。
    fn within(l: Self::Label, family: Self::Label) -> bool {
        l == family
    }

    /// 标签 `l` 最近的族（没有族的是 `None`）。
    fn family(_l: Self::Label) -> Option<Self::Label> {
        None
    }
}

/// 陈述里的一个词。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", bound = "")]
pub enum Term<W: Words> {
    Noun(W::Thing),
    Sign(W::Label),
    N(i32),
    /// 另一句陈述（同一张 [`Claims`] 里的编号）。
    Says(u32),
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
            _ => self == x,
        }
    }

    /// 有没有空位。
    pub fn is_open(&self) -> bool {
        matches!(self, Term::Var(_))
    }

    /// 把空位换成绑到的词（没绑的留着）。
    pub fn fill(&self, binds: &Binds<W>) -> Term<W> {
        match self {
            Term::Var(i) => binds
                .get(*i as usize)
                .and_then(|b| b.clone())
                .unwrap_or(Term::Var(*i)),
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
    /// 填标签时只收这一族的（[`Words::within`]）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<W::Label>,
    /// 排斥位：其余角色一样的两句，这里只能有一个值（新的顶掉旧的）。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub only: bool,
}

/// 一句陈述不合语法的地方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Bad<W: Words> {
    /// 语法里没有这个动词。
    Verb(W::Verb),
    /// 缺了必填的角色。
    Missing(W::Verb, W::Role),
    /// 这个角色填错了类（或者标签不在要的族里）。
    Fill(W::Verb, W::Role),
    /// 这个动词不收这个角色。
    Extra(W::Verb, W::Role),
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
    /// 一句陈述哪里不合语法；空的就是合。嵌着的句子是编号，进表时已经查过。
    pub fn check(&self, s: &Statement<W>) -> Vec<Bad<W>> {
        let Some(slots) = self.verbs.get(&s.verb) else {
            return vec![Bad::Verb(s.verb)];
        };
        let mut errs = Vec::new();
        for sl in slots {
            match s.roles.get(&sl.role) {
                None if sl.needed => errs.push(Bad::Missing(s.verb, sl.role)),
                Some(t) if !t.is(sl.fill) || !Self::in_family(t, sl.of) => {
                    errs.push(Bad::Fill(s.verb, sl.role))
                }
                _ => {}
            }
        }
        for r in s.roles.keys() {
            if !slots.iter().any(|sl| sl.role == *r) {
                errs.push(Bad::Extra(s.verb, *r));
            }
        }
        errs
    }

    fn in_family(t: &Term<W>, of: Option<W::Label>) -> bool {
        match (t, of) {
            (Term::Sign(l), Some(f)) => W::within(*l, f),
            _ => true,
        }
    }

    /// 这句说的是哪件事：排斥位换成它的族（角色限定的族，没有就是标签自己的族），找不到族的
    /// 去掉。两句的“事”一样、说法不同，就是互相顶替的两种说法。没有排斥位的句子，事就是它自己。
    pub fn about(&self, s: &Statement<W>) -> Statement<W> {
        let Some(slots) = self.verbs.get(&s.verb) else {
            return s.clone();
        };
        let mut out = s.clone();
        for sl in slots.iter().filter(|sl| sl.only) {
            let Some(t) = out.roles.remove(&sl.role) else {
                continue;
            };
            let fam = match t {
                Term::Sign(l) => sl.of.or_else(|| W::family(l)),
                _ => None,
            };
            if let Some(f) = fam {
                out.roles.insert(sl.role, Term::Sign(f));
            }
        }
        out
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

    /// 一句话进表，连同它说的是哪件事（[`Grammar::about`]，也进表）：（这句，这件事）的编号。
    pub fn said(&mut self, g: &Grammar<W>, s: Statement<W>) -> (u32, u32) {
        let about = g.about(&s);
        let what = self.id(s);
        (what, self.id(about))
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
    /// 标签是字母；大写字母是族：`I` 身份（王子 `p`、乞丐 `b`），`M` 心情（`a` 生气）。
    impl Words for W {
        type Thing = u8;
        type Verb = char;
        type Role = R;
        type Label = char;
        fn within(l: char, family: char) -> bool {
            l == family || W::family(l) == Some(family)
        }
        fn family(l: char) -> Option<char> {
            match l {
                'p' | 'b' => Some('I'),
                'a' => Some('M'),
                _ => None,
            }
        }
    }

    fn slot(role: R, fill: Fill, needed: bool) -> Slot<W> {
        Slot {
            role,
            fill,
            needed,
            of: None,
            only: false,
        }
    }

    /// “谁 带着 什么”（`h`）、“谁 是 什么身份”（`i`，宾语是排斥位、只收身份族）、“谁 说 某句”
    /// （`s`，可带时刻）。
    fn grammar() -> Grammar<W> {
        Grammar {
            verbs: [
                (
                    'h',
                    vec![slot(R::S, Fill::Noun, true), slot(R::O, Fill::Sign, true)],
                ),
                (
                    'i',
                    vec![
                        slot(R::S, Fill::Noun, true),
                        Slot {
                            of: Some('I'),
                            only: true,
                            ..slot(R::O, Fill::Sign, true)
                        },
                    ],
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

    fn has(who: Term<W>, tag: char) -> Statement<W> {
        Statement::new('h')
            .with(R::S, who)
            .with(R::O, Term::Sign(tag))
    }

    fn is(who: u8, tag: char) -> Statement<W> {
        Statement::new('i')
            .with(R::S, Term::Noun(who))
            .with(R::O, Term::Sign(tag))
    }

    fn says(who: u8, inner: u32) -> Statement<W> {
        Statement::new('s')
            .with(R::S, Term::Noun(who))
            .with(R::O, Term::Says(inner))
    }

    /// 设计者的例子写成陈述：“乙 是 王子”，“丙 说〈乙 是 乞丐〉”（里面那句先编号）；模式
    /// “?0 带着 王子”。
    #[test]
    fn statements_nest_by_number_and_patterns_bind() {
        let mut t: Claims<W> = Claims::default();
        let yi_beggar = t.id(is(1, 'b'));
        let bing_says = says(2, yi_beggar);
        let mut b = Vec::new();
        assert!(has(Term::Var(0), 'p').matches(&has(Term::Noun(1), 'p'), &mut b));
        assert_eq!(b, vec![Some(Term::Noun(1))]);
        // 同一个空位两处要一样。
        let both = Statement::new('s')
            .with(R::S, Term::Var(0))
            .with(R::O, Term::Var(0));
        assert!(!both.matches(&bing_says, &mut Vec::new()));
        // 嵌着的句子按编号比：先找到“乙是乞丐”是几号，再找谁说了它。
        let who_says = Statement::new('s')
            .with(R::S, Term::Var(0))
            .with(R::O, Term::Says(yi_beggar));
        let mut b = Vec::new();
        assert!(who_says.matches(&bing_says, &mut b));
        assert_eq!(who_says.fill(&b), bing_says);
        // 模式没写的角色不管：“丙 在 3 点 说〈…〉”也对得上。
        let later = bing_says.clone().with(R::At, Term::N(3));
        assert!(who_says.matches(&later, &mut Vec::new()));
        assert!(who_says.is_open() && !bing_says.is_open());
    }

    /// 语法：动词收哪些角色、填什么、哪一族、哪些必填；错处是结构。
    #[test]
    fn the_grammar_says_what_a_verb_takes() {
        let g = grammar();
        assert!(g.check(&says(2, 0)).is_empty());
        assert!(g.check(&is(1, 'p')).is_empty());
        assert_eq!(
            g.check(&Statement::new('h').with(R::S, Term::Noun(1))),
            vec![Bad::Missing('h', R::O)]
        );
        assert_eq!(
            g.check(&has(Term::Noun(1), 'b').with(R::At, Term::N(1))),
            vec![Bad::Extra('h', R::At)]
        );
        assert_eq!(g.check(&Statement::new('x')), vec![Bad::Verb('x')]);
        assert_eq!(g.check(&has(Term::N(1), 'b')), vec![Bad::Fill('h', R::S)]);
        // “是”只收身份族：“乙 是 生气”不合语法。
        assert_eq!(g.check(&is(1, 'a')), vec![Bad::Fill('i', R::O)]);
    }

    /// 排斥位：“乙是王子”“乙是乞丐”说的是同一件事（乙的身份）；“乙带着王子”“乙带着乞丐”
    /// 没有排斥位，是两件事。
    #[test]
    fn the_grammar_tells_which_sayings_are_about_one_matter() {
        let g = grammar();
        let mut t: Claims<W> = Claims::default();
        let (p, about_p) = t.said(&g, is(1, 'p'));
        let (b, about_b) = t.said(&g, is(1, 'b'));
        assert_ne!(p, b);
        assert_eq!(about_p, about_b);
        assert_eq!(t.get(about_p), Some(&is(1, 'I')));
        let (_, about_c) = t.said(&g, is(2, 'b'));
        assert_ne!(
            about_c, about_b,
            "another person's identity is another matter"
        );
        let (x, about_x) = t.said(&g, has(Term::Noun(1), 'p'));
        let (y, about_y) = t.said(&g, has(Term::Noun(1), 'b'));
        assert_eq!((x, y), (about_x, about_y));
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
        assert_eq!(back, t);
        assert_eq!(back.find(&has(Term::Noun(2), 'p')), Some(1));
        assert_eq!(back.id(has(Term::Noun(2), 'p')), 1);
        assert_eq!(back.id(has(Term::Noun(3), 'p')), 2);
        let found: Vec<u32> = back
            .matching(&has(Term::Var(0), 'p'))
            .map(|(i, _)| i)
            .collect();
        assert_eq!(found, vec![0, 1, 2]);
    }

    /// 写法：键是角色名，先后随便；语法表的写法是“动词 → 角色表”。
    #[test]
    fn the_written_form_reads_back_in_any_order() {
        let a: Statement<W> =
            serde_json::from_str(r#"{"v": "h", "s": {"var": 0}, "o": {"sign": "p"}}"#).unwrap();
        let b: Statement<W> =
            serde_json::from_str(r#"{"o": {"sign": "p"}, "s": {"var": 0}, "v": "h"}"#).unwrap();
        assert_eq!(a, has(Term::Var(0), 'p'));
        assert_eq!(a, b);
        let n: Statement<W> = serde_json::from_str(
            r#"{"v": "s", "s": {"noun": 2}, "o": {"says": 0}, "at": {"n": 3}}"#,
        )
        .unwrap();
        assert_eq!(n.part(R::At), Some(&Term::N(3)));
        assert!(grammar().check(&n).is_empty());
        let g: Grammar<W> = serde_json::from_str(
            r#"{"i": [{"role": "s", "fill": "noun", "needed": true},
                      {"role": "o", "fill": "sign", "needed": true, "of": "I", "only": true}]}"#,
        )
        .unwrap();
        assert_eq!(g.verbs[&'i'], grammar().verbs[&'i']);
    }
}
