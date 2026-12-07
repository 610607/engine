//! 阵营（#378）：两个角色是敌是友，只看各自带的阵营和一张阵营关系表，不看它们是哪一种东西。
//! 不认识任何一个游戏：阵营是游戏给的任意可比较的值（这个游戏里是阵营类的标签）。
//!
//! 读法，按先后：
//! 1. 有一方没有阵营：敌对（没人管的野东西，见谁都是外人）；
//! 2. 关系表里写了这一对（不分先后）：照表；
//! 3. 同一个阵营：友好；
//! 4. 其余：敌对。

pub use crate::data::grammar::sides::{Relation, Stance};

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
}
