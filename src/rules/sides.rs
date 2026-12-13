//! 阵营（#378）：两个角色是敌是友，只看各自带的阵营和一张阵营关系表，不看它们是哪一种东西。
//! 不认识任何一个游戏：阵营是游戏给的任意可比较的值（这个游戏里是阵营类的标签）。
//!
//! 读法，按先后：
//! 1. 有一方没有阵营：敌对（没人管的野东西，见谁都是外人）；
//! 2. 关系表里写了这一对（不分先后）：照表；
//! 3. 同一个阵营：友好；
//! 4. 其余：敌对。
//!
//! 参战条件（[`joins`]）：一个角色此刻该不该加入战斗，只看它的参战条件和它眼下的处境（[`Seen`]）。
//!
//! 相对对象（[`aim`]）：“自己、同伴、对方、对方最前、最后、某量最高、首领”，按说话的人从一群在场的里挑。

pub use crate::data::grammar::sides::{Aim, Join, Relation, Stance};

/// `a` 和 `b` 两方之间的态度（读法见模块说明）。
pub fn stance<F: PartialEq>(a: Option<&F>, b: Option<&F>, table: &[Relation<F>]) -> Stance {
    let (Some(a), Some(b)) = (a, b) else {
        return Stance::Hostile;
    };
    if let Some(r) = table
        .iter()
        .find(|r| (&r.a == a && &r.b == b) || (&r.a == b && &r.b == a))
    {
        return r.is;
    }
    if a == b {
        Stance::Friendly
    } else {
        Stance::Hostile
    }
}

/// 一个角色眼下的处境：参战条件只读这三样（由游戏层填）。
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    /// 自己的小队正在打。
    pub party_fights: bool,
    /// 自己挨了打。
    pub attacked: bool,
    /// 附近有对它敌对的。
    pub hostile_near: bool,
}

/// 按参战条件 `j`，处境是 `s` 的角色该不该加入战斗。挨了打总会还手，除了“不参战”。
pub fn joins(j: Join, s: &Seen) -> bool {
    match j {
        Join::Never => false,
        Join::Attacked => s.attacked,
        Join::InParty => s.party_fights || s.attacked,
        Join::HostileNear => s.hostile_near || s.attacked,
    }
}

/// 在场的一群（按站位的先后，最前的在前）和游戏对它们的看法，给 [`aim`] 读。
pub trait Crowd<T> {
    /// `me` 怎么看 `other`（一般是 [`stance`] 读两边的阵营）。
    fn stance(&self, me: T, other: T) -> Stance;
    /// [`Aim::Top`] 比的量。
    fn weight(&self, _: T) -> i64 {
        0
    }
    /// 是不是首领（[`Aim::Lord`]）。
    fn lord(&self, _: T) -> bool {
        false
    }
    /// 是不是该先打（[`Aim::Front`]，比如嘲讽着的、走在最前的）。
    fn front(&self, _: T) -> bool {
        false
    }
}

/// `me` 说 `a` 时指的是哪些，从 `crowd`（按先后）里挑，结果也按先后。`me` 不一定在 `crowd` 里。
pub fn aim<T: Copy + PartialEq, C: Crowd<T>>(a: Aim, me: T, crowd: &[T], c: &C) -> Vec<T> {
    let is =
        |t: &T, s: Stance| *t == me && s == Stance::Friendly || *t != me && c.stance(me, *t) == s;
    let foes = || crowd.iter().copied().filter(|t| is(t, Stance::Hostile));
    let first = |p: &dyn Fn(T) -> bool| foes().find(|&t| p(t)).or_else(|| foes().next());
    let one = match a {
        Aim::Me => return vec![me],
        Aim::Ally => {
            return crowd
                .iter()
                .copied()
                .filter(|t| is(t, Stance::Friendly))
                .collect()
        }
        Aim::Foe => return foes().collect(),
        Aim::Front => first(&|t| c.front(t)),
        Aim::Lord => first(&|t| c.lord(t)),
        Aim::Last => foes().last(),
        Aim::Top => foes().fold(None, |best: Option<T>, t| match best {
            Some(b) if c.weight(b) >= c.weight(t) => Some(b),
            _ => Some(t),
        }),
    };
    one.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rel(a: &'static str, b: &'static str, is: Stance) -> Relation<&'static str> {
        Relation { a, b, is }
    }

    #[test]
    fn the_four_readings_in_order() {
        let table = [
            rel("town", "traders", Stance::Neutral),
            rel("cult", "cult", Stance::Hostile),
        ];
        let s = |a: Option<&'static str>, b: Option<&'static str>| {
            stance(a.as_ref(), b.as_ref(), &table)
        };
        assert_eq!(s(None, Some("town")), Stance::Hostile);
        assert_eq!(s(Some("town"), None), Stance::Hostile);
        assert_eq!(s(Some("traders"), Some("town")), Stance::Neutral);
        assert_eq!(s(Some("town"), Some("traders")), Stance::Neutral);
        // The table wins over "same side": a faction may be at war with itself.
        assert_eq!(s(Some("cult"), Some("cult")), Stance::Hostile);
        assert_eq!(s(Some("town"), Some("town")), Stance::Friendly);
        assert_eq!(s(Some("town"), Some("beasts")), Stance::Hostile);
    }

    #[test]
    fn joining_reads_only_the_condition_and_the_situation() {
        let all = [
            Join::HostileNear,
            Join::InParty,
            Join::Attacked,
            Join::Never,
        ];
        let calm = Seen::default();
        assert!(all.iter().all(|j| !joins(*j, &calm)));
        let hit = Seen {
            attacked: true,
            ..calm
        };
        assert_eq!(all.map(|j| joins(j, &hit)), [true, true, true, false]);
        let near = Seen {
            hostile_near: true,
            ..calm
        };
        assert_eq!(all.map(|j| joins(j, &near)), [true, false, false, false]);
        let party = Seen {
            party_fights: true,
            ..calm
        };
        assert_eq!(all.map(|j| joins(j, &party)), [false, true, false, false]);
    }

    struct Two;
    /// 偶数一边、奇数一边；0 是中立的；权重是数本身，3 和 5 是首领，7 该先打。
    impl Crowd<u32> for Two {
        fn stance(&self, me: u32, o: u32) -> Stance {
            if o == 0 || me == 0 {
                Stance::Neutral
            } else if me % 2 == o % 2 {
                Stance::Friendly
            } else {
                Stance::Hostile
            }
        }
        fn weight(&self, t: u32) -> i64 {
            (t % 4) as i64
        }
        fn lord(&self, t: u32) -> bool {
            t == 3 || t == 5
        }
        fn front(&self, t: u32) -> bool {
            t == 7
        }
    }

    #[test]
    fn aim_picks_by_side_and_order() {
        let crowd = [2, 1, 0, 5, 4, 7, 3];
        let a = |w| aim(w, 2, &crowd, &Two);
        assert_eq!(a(Aim::Me), [2]);
        assert_eq!(a(Aim::Ally), [2, 4]);
        assert_eq!(a(Aim::Foe), [1, 5, 7, 3]);
        assert_eq!(a(Aim::Front), [7]);
        assert_eq!(a(Aim::Last), [3]);
        assert_eq!(a(Aim::Top), [7]); // 7 % 4 = 3 和 3 一样高，取靠前的
        assert_eq!(a(Aim::Lord), [5]);
        // 对方没有首领、没有该先打的：取排第一的；对方没人：挑不到
        assert_eq!(aim(Aim::Lord, 1, &[1, 2, 4], &Two), [2]);
        assert_eq!(aim(Aim::Front, 1, &[1, 2, 4], &Two), [2]);
        assert_eq!(aim(Aim::Top, 1, &[1, 3], &Two), Vec::<u32>::new());
    }
}
