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

pub use crate::data::grammar::sides::{Join, Relation, Stance};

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
}
