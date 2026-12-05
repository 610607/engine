//! 移动（#204）：一个东西沿一条路走，两种推进，不认识任何一张地图。
//!
//! - 逐步（[`step`]）：一次走进一个点。游戏在每一步里决定发生什么（打一仗、被定身、看到别人
//!   进格就开火），可以叫停（[`Flow::Halt`]）。逐步永远是对的，是参照答案。
//! - 跳跃（[`Leap::leap`]）：一口气算完整条路（挂机游戏出发时就把一趟算好）。只有游戏声明“这
//!   一路没人插手”（[`Leap::quiet`]）时才能用：路上没有别的规则会在它走的时候改变它读的东西。
//!
//! [`advance`] 按声明挑一种；[`leap_agrees`] 是性质测试的核对：没人插手时，跳跃和连续逐步的结果
//! 必须一样（游戏给“结果”怎么比）。

/// 走进一个点之后：接着走，还是停在这里（停下的那一点算没走进去还是走进去了，由游戏在
/// [`Walker::enter`] 里自己记）。
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Flow {
    Go,
    Halt,
}

/// 逐步走：游戏实现走进一个点时发生什么。`W` 是局面（走的时候可能改它）。
pub trait Walker<W> {
    /// 走进 `to`。
    fn enter(&mut self, world: &mut W, to: usize) -> Flow;
}

/// 在逐步之外还有一口气算完的走法。
pub trait Leap<W>: Walker<W> {
    /// 这一路没人插手：从现在走完 `path`，没有别的规则会在中途改变这一趟读的东西，也没有谁会
    /// 叫停它（叫停只来自这一趟自己的 [`Walker::enter`]）。
    fn quiet(&self, world: &W, path: &[usize]) -> bool;

    /// 一口气走完 `path`，返回走进了几个点（叫停的那一点算在内）。只在 [`quiet`](Leap::quiet)
    /// 时调用；结果必须和 [`walk`] 一样。
    fn leap(&mut self, world: &mut W, path: &[usize]) -> usize;
}

/// 逐步走一个点。
pub fn step<W, M: Walker<W>>(mover: &mut M, world: &mut W, to: usize) -> Flow {
    mover.enter(world, to)
}

/// 逐步走完 `path`（参照答案）：返回走进了几个点（叫停的那一点算在内）。
pub fn walk<W, M: Walker<W>>(mover: &mut M, world: &mut W, path: &[usize]) -> usize {
    for (k, &v) in path.iter().enumerate() {
        if step(mover, world, v) == Flow::Halt {
            return k + 1;
        }
    }
    path.len()
}

/// 走完 `path`：没人插手就跳跃，否则逐步。
pub fn advance<W, M: Leap<W>>(mover: &mut M, world: &mut W, path: &[usize]) -> usize {
    if mover.quiet(world, path) {
        mover.leap(world, path)
    } else {
        walk(mover, world, path)
    }
}

/// 性质测试用：没人插手时，跳跃和逐步从同一个起点出发，结果一样（`same` 比较两边走完的
/// 局面和走的东西）。有人插手时不比，返回 true。
pub fn leap_agrees<W: Clone, M: Leap<W> + Clone>(
    mover: &M,
    world: &W,
    path: &[usize],
    same: impl Fn((&W, &M), (&W, &M)) -> bool,
) -> bool {
    if !mover.quiet(world, path) {
        return true;
    }
    let (mut wa, mut ma) = (world.clone(), mover.clone());
    let na = walk(&mut ma, &mut wa, path);
    let (mut wb, mut mb) = (world.clone(), mover.clone());
    let nb = mb.leap(&mut wb, path);
    na == nb && same((&wa, &ma), (&wb, &mb))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 一条直路上的一个行人：每走一格花一点力气，力气用完就停；`trap` 那一格会把人定住。
    #[derive(Clone, Debug, PartialEq)]
    struct Hiker {
        at: usize,
        stamina: u32,
    }

    #[derive(Clone, Debug, PartialEq)]
    struct Road {
        trap: Option<usize>,
        steps: u32,
    }

    impl Walker<Road> for Hiker {
        fn enter(&mut self, road: &mut Road, to: usize) -> Flow {
            self.at = to;
            road.steps += 1;
            self.stamina = self.stamina.saturating_sub(1);
            if self.stamina == 0 || road.trap == Some(to) {
                Flow::Halt
            } else {
                Flow::Go
            }
        }
    }

    impl Leap<Road> for Hiker {
        fn quiet(&self, road: &Road, path: &[usize]) -> bool {
            road.trap.is_none_or(|t| !path.contains(&t))
        }
        fn leap(&mut self, road: &mut Road, path: &[usize]) -> usize {
            // 没力气了也要先走进第一格才停下（和逐步一样）。
            let n = path.len().min(self.stamina.max(1) as usize);
            if n > 0 {
                self.at = path[n - 1];
            }
            self.stamina = self.stamina.saturating_sub(n as u32);
            road.steps += n as u32;
            n
        }
    }

    #[test]
    fn leap_matches_walking_when_quiet() {
        let path: Vec<usize> = (1..8).collect();
        for stamina in 0..10 {
            let hiker = Hiker { at: 0, stamina };
            let road = Road {
                trap: None,
                steps: 0,
            };
            assert!(leap_agrees(&hiker, &road, &path, |a, b| a == b));
        }
    }

    #[test]
    fn a_trap_on_the_way_walks_step_by_step() {
        let mut hiker = Hiker { at: 0, stamina: 9 };
        let mut road = Road {
            trap: Some(3),
            steps: 0,
        };
        let path: Vec<usize> = (1..8).collect();
        assert!(!hiker.quiet(&road, &path));
        assert_eq!(advance(&mut hiker, &mut road, &path), 3);
        assert_eq!(hiker.at, 3);
    }
}
