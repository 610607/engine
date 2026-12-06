//! The discrete-event clock: the one loop that moves game time, online or offline.
//!
//! Offline and online play take the same path: the loop jumps from one event to the next, so
//! advancing a week at once and advancing it second by second give byte-identical states (the
//! mechanics layer's tests check it). The clock knows nothing about what happens at an instant;
//! the mechanics layer says when the next instant is and what happens then ([`Timeline`]).

/// Seconds per game hour: the hourly settlement is the one event every timeline has.
pub const HOUR: i64 = 3600;

/// What the clock needs from a game state.
pub trait Timeline {
    /// Facts fixed for one instant, computed once before it (e.g. which places sit on an edge).
    type Frame;
    fn now(&self) -> i64;
    fn set_now(&mut self, t: i64);
    /// False while nothing runs (between cycles): time still passes.
    fn running(&self) -> bool;
    /// Once per [`advance`], before the loop (e.g. whoever is idle sets off right away).
    fn begin(&mut self);
    fn frame(&self) -> Self::Frame;
    /// The next instant after `now()` when something happens.
    fn next_event(&self, f: &Self::Frame) -> i64;
    /// Whether anything happens exactly at `t`.
    fn due(&self, f: &Self::Frame, t: i64) -> bool;
    /// Everything that happens at instant `t`, in rule order.
    fn instant(&mut self, f: &Self::Frame, t: i64);
}

/// Advances `s` to `target`, firing every instant on the way.
pub fn advance<T: Timeline>(s: &mut T, target: i64) {
    advance_until(s, target, |_| false);
}

/// Like [`advance`], but `stop` is asked after every instant; when it says so the loop ends there
/// and the clock stays at that instant (for a look ahead that only needs to know whether something
/// happens at least so often). Whether it stopped early. Up to the stop, the same as [`advance`].
pub fn advance_until<T: Timeline>(
    s: &mut T,
    target: i64,
    mut stop: impl FnMut(&T) -> bool,
) -> bool {
    if !s.running() {
        let t = s.now().max(target);
        s.set_now(t);
        return false;
    }
    s.begin();
    while s.now() < target {
        let f = s.frame();
        let t = s.next_event(&f).min(target);
        assert!(
            t > s.now(),
            "timeline must schedule an instant after {}",
            s.now()
        );
        s.set_now(t);
        if t == target && !s.due(&f, t) {
            break;
        }
        s.instant(&f, t);
        if stop(s) {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default, Debug, PartialEq)]
    struct EverySecond {
        now: i64,
        fired: usize,
    }

    impl Timeline for EverySecond {
        type Frame = ();
        fn now(&self) -> i64 {
            self.now
        }
        fn set_now(&mut self, t: i64) {
            self.now = t;
        }
        fn running(&self) -> bool {
            true
        }
        fn begin(&mut self) {}
        fn frame(&self) {}
        fn next_event(&self, _: &()) -> i64 {
            self.now + 1
        }
        fn due(&self, _: &(), _: i64) -> bool {
            true
        }
        fn instant(&mut self, _: &(), _: i64) {
            self.fired += 1;
        }
    }

    #[test]
    fn long_advances_process_every_instant_and_can_stop_late() {
        let mut once = EverySecond::default();
        advance(&mut once, 100_003);
        assert_eq!(once.fired, 100_003);
        let mut split = EverySecond::default();
        assert!(advance_until(&mut split, 100_003, |s| s.fired == 100_002));
        assert_eq!(split.now, 100_002);
        advance(&mut split, 100_003);
        assert_eq!(once, split);
    }
}
