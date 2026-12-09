//! 行动队列：一轮里谁先动、动几次，只看速度和编号（docs/tags.md“行动队列”）。
//!
//! 每个参与者有一个速度（每轮攒多少行动值），每攒够 [`FULL`] 动一次，开局那一刻先动一次。
//! 第 `r` 轮从时刻 `r` 走到 `r + 1`（不含），谁的时刻先到谁先动；同一时刻的，速度快的先，
//! 再一样按编号小的先。所以一轮开头大家都动一次（慢的隔一轮），两倍速的在半轮时再动一次。
//!
//! 不存状态：第 n 次行动在时刻 `n × FULL ÷ 速度`，第几轮谁动几次、在什么时刻动，都能从轮数
//! 直接算出来，存档只要存轮数。速度是 0 的不动。

/// 攒满多少行动值动一次（“一轮一次”的速度）。
pub const FULL: u32 = 100;

/// 第 `round` 轮（从 0 数）里的行动顺序：`(编号, 速度)` 进，一次行动一项出，同一个编号可以出
/// 现几次。编号由游戏定，同一时刻同样快的按编号排。
pub fn order<W: Copy + Ord>(round: u32, who: impl IntoIterator<Item = (W, u32)>) -> Vec<W> {
    // （第几次, 速度, 编号）：第 n 次（从 0 数）在 n × FULL ÷ 速度 这个时刻，落在
    // [round, round + 1) 里的是这一轮的。
    let mut acts: Vec<(u64, u32, W)> = Vec::new();
    for (w, speed) in who {
        if speed == 0 {
            continue;
        }
        let first = (round as u64 * speed as u64).div_ceil(FULL as u64);
        let end = ((round as u64 + 1) * speed as u64).div_ceil(FULL as u64);
        for n in first..end {
            acts.push((n, speed, w));
        }
    }
    // 比时刻 n₁·FULL/s₁ 和 n₂·FULL/s₂：交叉相乘，不用除法。
    acts.sort_by(|a, b| {
        (a.0 * b.1 as u64)
            .cmp(&(b.0 * a.1 as u64))
            .then(b.1.cmp(&a.1))
            .then(a.2.cmp(&b.2))
    });
    acts.into_iter().map(|(_, _, w)| w).collect()
}

/// 速度 `speed` 的参与者动 `steps` 次大约要几轮（向上取整，不看从哪一轮起）。
pub fn rounds_for(steps: u32, speed: u32) -> u32 {
    if speed == 0 {
        return u32::MAX;
    }
    (steps as u64 * FULL as u64).div_ceil(speed as u64) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_speed_goes_by_id() {
        assert_eq!(order(0, [(2, FULL), (0, FULL), (1, FULL)]), vec![0, 1, 2]);
    }

    #[test]
    fn fast_goes_first_and_twice() {
        // 1 号两倍速：开头和 0 号同一时刻，快的先；半轮时再动一次。
        assert_eq!(order(5, [(0, FULL), (1, FULL * 2)]), vec![1, 0, 1]);
    }

    #[test]
    fn slow_goes_every_other_round() {
        let slow = [(7, FULL / 2)];
        let moved: Vec<usize> = (0..6).map(|r| order(r, slow).len()).collect();
        assert_eq!(moved, vec![1, 0, 1, 0, 1, 0]);
        // 慢的在同一时刻排在一般快的后面。
        assert_eq!(order(2, [(7, FULL / 2), (9, FULL)]), vec![9, 7]);
    }

    #[test]
    fn odd_speeds_interleave_by_time() {
        // 1.5 倍速：时刻 0、2/3、4/3、2……第 0 轮动两次；第 1 轮 0 号在 1 先动，1 号在 4/3。
        assert_eq!(order(0, [(0, FULL), (1, FULL * 3 / 2)]), vec![1, 0, 1]);
        assert_eq!(order(1, [(0, FULL), (1, FULL * 3 / 2)]), vec![0, 1]);
        assert!(order(3, [(0, 0)]).is_empty());
    }

    #[test]
    fn rounds_for_steps() {
        assert_eq!(rounds_for(3, FULL), 3);
        assert_eq!(rounds_for(3, FULL * 2), 2);
        assert_eq!(rounds_for(3, FULL / 2), 6);
    }
}
