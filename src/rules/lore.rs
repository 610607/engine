//! 见闻（#210）：谁知道了什么、从谁那里、几点、怎么知道的。不认识任何一个游戏：事实是游戏的
//! 类型（通常是一个枚举或编号），这里只管记、查、交换和上限。
//!
//! - 一个人知道一件事只记一条：最早知道的那一次（从谁、几点、怎么知道）。后来再听说不改它，
//!   这样“他是从谁那里知道的”只有一个答案，因果链能接上。
//! - 碰面交换（[`Lore::share`]）：两边取并集，新知道的那一条记“从对方那里、听说”。返回谁新
//!   知道了什么，游戏据此叫醒这个人。
//! - 上限（#246）：每人最多记 `cap` 条，满了丢最早的一条，丢了几条另记一个数。
//!
//! 谁看得见、谁挨着谁：用空间的站位扩展件（`rules::space::zones`）问，感知半径是游戏给的。
//!
//! 存放按列（#213，[`crate::kernel::cols`]）：见闻是变长的，放旁表；丢了几条是一列。
//!
//! 说得对错的见闻（[`Claim`]、[`Said`]，#456）：见闻是游戏按自己句式拼的任意一句陈述，可以和
//! 真的不一样；同一件事听到矛盾的说法，改不改由游戏说（[`Lore::revise`]、[`Lore::tell_claims`]）。

use crate::kernel::cols::{Col, Row, Side};
use serde::{Deserialize, Serialize};

/// 怎么知道的。
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum How {
    /// 自己看见的。
    Saw,
    /// 听别人说的。
    Told,
}

/// 一条见闻。
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Heard<F> {
    pub fact: F,
    /// 从谁那里（自己看见的是 `None`）。
    pub from: Option<Row>,
    pub at: i64,
    pub how: How,
}

/// 所有人的见闻。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lore<F> {
    known: Side<Heard<F>>,
    dropped: Col<u32>,
    cap: usize,
}

impl<F: Copy + Eq> Lore<F> {
    /// 每人最多记 `cap` 条。
    pub fn new(cap: usize) -> Lore<F> {
        assert!(cap > 0, "a lore that keeps nothing");
        Lore {
            known: Side::default(),
            dropped: Col::default(),
            cap,
        }
    }

    /// 加一个人，返回他的行号（和游戏其余各列的行号对齐）。
    pub fn push(&mut self) -> Row {
        self.dropped.push(0);
        self.known.push()
    }

    /// 有几个人。
    pub fn len(&self) -> usize {
        self.known.len()
    }

    pub fn is_empty(&self) -> bool {
        self.known.is_empty()
    }

    /// `who` 知道的，按知道的先后。
    pub fn of(&self, who: Row) -> &[Heard<F>] {
        self.known.get(who)
    }

    /// `who` 知不知道 `fact`，知道的话是怎么知道的。
    pub fn knows(&self, who: Row, fact: F) -> Option<&Heard<F>> {
        self.known.get(who).iter().find(|h| h.fact == fact)
    }

    /// 因为上限丢了几条。
    pub fn dropped(&self, who: Row) -> u32 {
        self.dropped.get(who)
    }

    /// 记下一条；已经知道的不改，返回 `false`。
    pub fn learn(&mut self, who: Row, h: Heard<F>) -> bool {
        if self.knows(who, h.fact).is_some() {
            return false;
        }
        let list = self.known.get_mut(who);
        if list.len() == self.cap {
            list.remove(0);
            *self.dropped.get_mut(who) += 1;
        }
        list.push(h);
        true
    }

    /// 自己看见。
    pub fn see(&mut self, who: Row, fact: F, at: i64) -> bool {
        self.learn(
            who,
            Heard {
                fact,
                from: None,
                at,
                how: How::Saw,
            },
        )
    }

    /// `a` 和 `b` 碰面，互相说自己知道的（按各自知道的先后，先 `a` 说给 `b`、再 `b` 说给 `a`；
    /// `b` 刚从 `a` 那里听来的不会再说回去）。返回新知道的：（谁、什么），按发生的先后。
    pub fn share(&mut self, a: Row, b: Row, at: i64) -> Vec<(Row, F)> {
        self.share_if(a, b, at, |_, _, _| true)
    }

    /// 像 [`Lore::share`]，但只说 `tell(说的人, 听的人, 事)` 放行的（有的事不往外说、有人听不见）。
    pub fn share_if(
        &mut self,
        a: Row,
        b: Row,
        at: i64,
        mut tell: impl FnMut(Row, Row, F) -> bool,
    ) -> Vec<(Row, F)> {
        let mut out = Vec::new();
        let from_a: Vec<F> = self.of(a).iter().map(|h| h.fact).collect();
        let from_b: Vec<F> = self.of(b).iter().map(|h| h.fact).collect();
        for (to, from, facts) in [(b, a, from_a), (a, b, from_b)] {
            for fact in facts {
                if !tell(from, to, fact) {
                    continue;
                }
                let told = Heard {
                    fact,
                    from: Some(from),
                    at,
                    how: How::Told,
                };
                if self.learn(to, told) {
                    out.push((to, fact));
                }
            }
        }
        out
    }
}

/// 一条可以说对说错的见闻（#456 第 3 步）。见闻说的是什么由游戏定：通常是按游戏的句式拼起来的
/// 一句陈述（谁带着什么标签、谁对谁做了什么、什么条件成立……），不限一种形式。说的是同一件事
/// （[`Claim::about`] 相同）、但说法不同的两条互相矛盾，同一个人只留一条（[`Lore::revise`]）。
pub trait Claim: Copy + Eq {
    /// 这条说的是哪件事（去掉“对还是不对”以后剩下的部分）。
    type About: Copy + Eq;
    fn about(&self) -> Self::About;
}

/// 认为一句陈述 `what` 成立（`holds`）或不成立。`what` 是游戏的陈述（或它的编号）；认知和
/// 真实情况分开记，可以不一样（认为乞丐是王子）。`about` 是它说的那件事（游戏算的）：说同一件事的两条互相顶替（“乙是王子”和“乙是
/// 乞丐”）。
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Said<S> {
    pub what: S,
    pub about: S,
    pub holds: bool,
}

impl<S: Copy + Eq> Said<S> {
    /// 一句话自己就是一件事（没有排斥位）。
    pub fn plain(what: S, holds: bool) -> Self {
        Said {
            what,
            about: what,
            holds,
        }
    }
}

impl<S: Copy + Eq> Claim for Said<S> {
    type About = S;
    fn about(&self) -> S {
        self.about
    }
}

/// 只是一个编号、没有对错的见闻：说的就是它自己，不会矛盾。
macro_rules! plain_claim {
    ($($t:ty),*) => {$(
        impl Claim for $t {
            type About = $t;
            fn about(&self) -> $t {
                *self
            }
        }
    )*};
}
plain_claim!(u8, u16, u32, u64, usize);

/// [`Lore::revise`] 之后怎样了。
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Revised<F> {
    /// 以前不知道这件事，记下了。
    Learned,
    /// 早就这么认为，没变。
    Same,
    /// 本来的说法（`was`）和新的矛盾，改了。
    Changed { was: Heard<F> },
    /// 本来的说法和新的矛盾，没改（游戏说不改）。
    Kept,
}

impl<F: Claim> Lore<F> {
    /// `who` 对 `about` 这件事的说法。
    pub fn on(&self, who: Row, about: F::About) -> Option<&Heard<F>> {
        self.known.get(who).iter().find(|h| h.fact.about() == about)
    }

    /// `who` 得到一条见闻 `h`。没听过这件事就记下（满了丢最早的）；一样的不动；矛盾的问
    /// `change(旧的, 新的)`：`true` 就在原处换成新的（来源、时刻、怎么知道都换），`false`
    /// 就不改，只把旧的挪到最后（刚坚持过，上限丢最早的时候轮不到它）。
    pub fn revise(
        &mut self,
        who: Row,
        h: Heard<F>,
        change: impl FnOnce(&Heard<F>, &Heard<F>) -> bool,
    ) -> Revised<F> {
        let about = h.fact.about();
        let at = self
            .known
            .get(who)
            .iter()
            .position(|x| x.fact.about() == about);
        match at {
            None => {
                self.learn(who, h);
                Revised::Learned
            }
            Some(i) => {
                let old = self.known.get(who)[i];
                if old.fact == h.fact {
                    Revised::Same
                } else if change(&old, &h) {
                    self.known.get_mut(who)[i] = h;
                    Revised::Changed { was: old }
                } else {
                    // 坚持了一回，这条算刚想过的：挪到最后，上限丢最早的时候轮不到它。
                    let list = self.known.get_mut(who);
                    let kept = list.remove(i);
                    list.push(kept);
                    Revised::Kept
                }
            }
        }
    }

    /// `a` 和 `b` 碰面，互相说自己知道的（先 `a` 说给 `b`、再 `b` 说给 `a`，按各自知道的先后，
    /// 说的都是碰面前的，`b` 刚被 `a` 说动而不再认为的不说；`tell(说的人, 听的人, 见闻)` 不放行的不说）。听的人按 [`Lore::revise`]
    /// 收，矛盾的问 `change(听的人, 旧的, 新的)`。返回有变化的（谁、见闻、怎样了），按发生的先后。
    pub fn tell_claims(
        &mut self,
        a: Row,
        b: Row,
        at: i64,
        mut tell: impl FnMut(Row, Row, F) -> bool,
        mut change: impl FnMut(Row, &Heard<F>, &Heard<F>) -> bool,
    ) -> Vec<(Row, F, Revised<F>)> {
        self.tell_each(
            a,
            b,
            at,
            |_, from, to, f| tell(from, to, f),
            |_, to, o, n| change(to, o, n),
        )
    }

    /// [`Lore::tell_claims`]，两个问法多给一个位置：（第几个人说的：0 是 `a`、1 是 `b`，他碰面前
    /// 知道的第几条）。先按碰面前的见闻把答案算好排成表的游戏（[`crate::rules::actor::meet`]）
    /// 按位置取，不用再找。
    pub fn tell_each(
        &mut self,
        a: Row,
        b: Row,
        at: i64,
        mut tell: impl FnMut((usize, usize), Row, Row, F) -> bool,
        mut change: impl FnMut((usize, usize), Row, &Heard<F>, &Heard<F>) -> bool,
    ) -> Vec<(Row, F, Revised<F>)> {
        let mut out = Vec::new();
        let from_a: Vec<F> = self.of(a).iter().map(|h| h.fact).collect();
        let from_b: Vec<F> = self.of(b).iter().map(|h| h.fact).collect();
        for (side, to, from, facts) in [(0, b, a, from_a), (1, a, b, from_b)] {
            for (i, fact) in facts.into_iter().enumerate() {
                // 这次碰面刚被说动、不再这么认为的，不说了（不然两人会互换说法）。
                if self.knows(from, fact).is_none() || !tell((side, i), from, to, fact) {
                    continue;
                }
                let told = Heard {
                    fact,
                    from: Some(from),
                    at,
                    how: How::Told,
                };
                let r = self.revise(to, told, |o, n| change((side, i), to, o, n));
                if r != Revised::Same {
                    out.push((to, fact, r));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 测试里的陈述：（关于谁，说的是什么标签）。游戏里是按句式拼起来的任意一句。
    type B = Said<(u8, char)>;
    fn b(about: u8, tag: char, holds: bool) -> B {
        Said::plain((about, tag), holds)
    }
    fn saw<F>(fact: F, at: i64) -> Heard<F> {
        Heard {
            fact,
            from: None,
            at,
            how: How::Saw,
        }
    }

    /// 设计者的例子：甲认为乙是王子，乙其实是乞丐。甲听丙说乙不是王子就改；固执的丁不改。
    #[test]
    fn a_claim_changes_unless_the_game_says_keep() {
        let mut l: Lore<B> = Lore::new(8);
        let (jia, yi, bing, ding) = (l.push(), l.push(), l.push(), l.push());
        let prince = 'p';
        let yi_id = yi.0 as u8;
        assert_eq!(
            l.revise(jia, saw(b(yi_id, prince, true), 1), |_, _| true),
            Revised::Learned
        );
        assert_eq!(
            l.revise(ding, saw(b(yi_id, prince, true), 1), |_, _| true),
            Revised::Learned
        );
        assert_eq!(
            l.revise(bing, saw(b(yi_id, prince, false), 2), |_, _| true),
            Revised::Learned
        );
        // 一样的不动。
        assert_eq!(
            l.revise(jia, saw(b(yi_id, prince, true), 3), |_, _| true),
            Revised::Same
        );
        assert_eq!(l.on(jia, (yi_id, prince)).unwrap().at, 1);
        // 丙说给甲：甲改了，来源是丙。甲已经不这么认为，就不再把旧说法说回给丙。
        let out = l.tell_claims(bing, jia, 5, |_, _, _| true, |_, _, _| true);
        assert_eq!(out.len(), 1, "{out:?}");
        assert!(matches!(out[0], (r, f, Revised::Changed { .. }) if r == jia && !f.holds));
        assert_eq!(
            l.on(jia, (yi_id, prince)).map(|h| h.fact.holds),
            Some(false)
        );
        assert_eq!(l.on(jia, (yi_id, prince)).unwrap().from, Some(bing));
        assert_eq!(
            l.on(bing, (yi_id, prince)).map(|h| h.fact.holds),
            Some(false)
        );
        // 丁固执：不改。
        let stubborn = |who: Row| who == ding;
        let out = l.tell_claims(bing, ding, 6, |_, _, _| true, |who, _, _| !stubborn(who));
        assert_eq!(out.len(), 2, "{out:?}");
        assert_eq!(out[0].2, Revised::Kept);
        assert_eq!(
            l.on(ding, (yi_id, prince)).map(|h| h.fact.holds),
            Some(true)
        );
        // 丁也把自己的说给丙，丙这次被说动了。
        assert!(matches!(out[1].2, Revised::Changed { .. }));
        assert_eq!(
            l.on(bing, (yi_id, prince)).map(|h| h.fact.holds),
            Some(true)
        );
    }

    /// 排斥位：“乙是王子”“乙是乞丐”是两句话，说的是同一件事（乙的身份），新的顶掉旧的。
    #[test]
    fn two_sayings_of_one_matter_replace_each_other() {
        // 句子编号：0 = 乙是王子，1 = 乙是乞丐，9 = 乙的身份（这件事）。
        let prince = Said {
            what: 0u32,
            about: 9,
            holds: true,
        };
        let beggar = Said { what: 1, ..prince };
        let mut l: Lore<Said<u32>> = Lore::new(4);
        let jia = l.push();
        l.revise(jia, saw(prince, 1), |_, _| true);
        assert!(matches!(
            l.revise(jia, saw(beggar, 2), |_, _| true),
            Revised::Changed { was } if was.fact == prince
        ));
        assert_eq!(l.of(jia).len(), 1);
        assert_eq!(l.on(jia, 9).map(|h| h.fact.what), Some(1));
    }

    /// 改认知只在原处换，不占新的一条，上限照旧。
    #[test]
    fn changing_a_claim_keeps_its_place() {
        let mut l: Lore<B> = Lore::new(2);
        let a = l.push();
        l.revise(a, saw(b(1, 'x', true), 1), |_, _| true);
        l.revise(a, saw(b(2, 'x', true), 2), |_, _| true);
        l.revise(a, saw(b(1, 'x', false), 3), |_, _| true);
        let facts: Vec<B> = l.of(a).iter().map(|h| h.fact).collect();
        assert_eq!(facts, vec![b(1, 'x', false), b(2, 'x', true)]);
        assert_eq!(l.dropped(a), 0);
    }

    #[test]
    fn the_first_telling_is_kept_and_the_cap_drops_the_oldest() {
        let mut l: Lore<u8> = Lore::new(2);
        let (a, b, c) = (l.push(), l.push(), l.push());
        assert!(l.see(a, 1, 10));
        assert!(!l.see(a, 1, 20));
        assert_eq!(l.knows(a, 1).unwrap().at, 10);
        assert_eq!(l.share(a, b, 30), vec![(b, 1)]);
        assert_eq!(l.knows(b, 1).unwrap().from, Some(a));
        // c 从 b 那里听说，来源是 b（不是最早看见的 a）。
        assert!(l.see(c, 2, 31));
        assert_eq!(l.share(b, c, 40), vec![(c, 1), (b, 2)]);
        assert_eq!(l.knows(c, 1).unwrap().from, Some(b));
        // 上限 2：c 已经知道 2 和 1，再看见 3 就丢掉最早的 2。
        assert!(l.see(c, 3, 50));
        assert_eq!(
            l.of(c).iter().map(|h| h.fact).collect::<Vec<_>>(),
            vec![1, 3]
        );
        assert_eq!(l.dropped(c), 1);
    }
}
