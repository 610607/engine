//! 存续：一件东西还留不留（衍生物、召唤物、地上的标记、临时的光）。
//!
//! 不另做一种“衍生物”：衍生物就是普通的实体，多带一个可选的存续条件。条件只看三样，都由游戏
//! 回答：现在是第几刻、宿主还在不在、它还在不在那个容器里。卡牌里“离场就消失的衍生物”、
//! RPG 里“施法者倒下就散的召唤物”“几回合后熄的火把”都是同一种写法。

use serde::{Deserialize, Serialize};

/// 一件东西能留多久。数字由游戏定义：时刻用游戏自己的刻度，宿主、容器是游戏的行号或编号。
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lasts {
    /// 一直在（普通的东西）。
    #[default]
    Always,
    /// 到这一刻为止（这一刻还在，过了就没）。
    Until(u32),
    /// 宿主在它就在。
    WithHost(u32),
    /// 只在这个容器里时在，离开了就没。
    WhileIn(u32),
}

impl Lasts {
    pub fn is_always(&self) -> bool {
        *self == Lasts::Always
    }

    /// 现在还留不留。`host` 答宿主在不在，`inside` 答它在不在那个容器里。
    pub fn holds(
        self,
        now: u32,
        host: impl FnOnce(u32) -> bool,
        inside: impl FnOnce(u32) -> bool,
    ) -> bool {
        match self {
            Lasts::Always => true,
            Lasts::Until(t) => now <= t,
            Lasts::WithHost(h) => host(h),
            Lasts::WhileIn(c) => inside(c),
        }
    }
}

/// 一张表里这一刻该去掉的行（升序）。`WithHost` 的宿主是同一张表的行号，宿主这一刻被去掉的，
/// 跟着它的也去掉（反复扫到没有新的为止）。`gone(i)` 答第 `i` 行是不是本来就不在了，
/// `inside(i, c)` 答第 `i` 行在不在容器 `c` 里。
pub fn expired(
    lasts: &[Lasts],
    now: u32,
    gone: impl Fn(usize) -> bool,
    inside: impl Fn(usize, u32) -> bool,
) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    loop {
        let mut fresh = false;
        for (i, &l) in lasts.iter().enumerate() {
            if gone(i) || out.contains(&i) {
                continue;
            }
            let here = |h: u32| {
                let h = h as usize;
                h < lasts.len() && !gone(h) && !out.contains(&h)
            };
            if !l.holds(now, here, |c| inside(i, c)) {
                out.push(i);
                fresh = true;
            }
        }
        if !fresh {
            out.sort_unstable();
            return out;
        }
    }
}
