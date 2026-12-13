//! 连锁：一件事引出的事怎么排队、办到几层、什么时候查档（时序见 docs/timing.md）。
//!
//! - [`Cascade`]：队列。引出的事先进先出，一层层往下，超过上限截断并记数。
//! - [`Chained`]：带着一个连锁的局面要做的三件事：交出队列、办一件事、查档。
//! - [`emit`]：发一件事。没在办就连着把整串办完：先查一次档（顶层那一段写过的量，查出的跨档排在
//!   刚发的事后面，第 1 层），之后每办完一件查一次（查出的比它深一层，`rules::band`）。已经在办
//!   （办事的时候又发）时只排队。
//!
//! 队列在局面里面，办事的函数拿到的是整个局面，所以办的时候可以直接再 [`emit`]。

use std::collections::VecDeque;

/// 连锁：一件事引出的事排在后面先进先出地办，引出的比引它的深一层；超过上限的不再引出，记一笔截断。
///
/// 队列放在局面里（[`Chained::cascade`]），事情发生的地方叫 [`emit`]，办的顺序和查档点由这里管。
/// 顶层发的事是第 1 层；办第 `d` 层时发的事是第 `d + 1` 层；层数超过 `cap` 的丢掉。
/// 不存在局面里：办完一串就空了，截断数由游戏自己记。
#[derive(Clone, Debug, Default)]
pub struct Cascade<E> {
    queue: VecDeque<(E, u32)>,
    /// 正在办的那件的层数（0：没在办）。
    depth: u32,
    cap: u32,
    cut: u32,
}

impl<E> Cascade<E> {
    /// 层数上限 `cap`（1：只办顶层发的事，不引出任何事）。
    pub fn new(cap: u32) -> Cascade<E> {
        Cascade {
            queue: VecDeque::new(),
            depth: 0,
            cap,
            cut: 0,
        }
    }

    /// 改上限（比如天赋加了连锁层数），下一件 emit 起生效。
    pub fn set_cap(&mut self, cap: u32) {
        self.cap = cap;
    }

    pub fn cap(&self) -> u32 {
        self.cap
    }

    /// 发一件事。排上了返回它的层数；超过上限返回 None，截断数加一。
    pub fn emit(&mut self, e: E) -> Option<u32> {
        let d = self.depth + 1;
        if d > self.cap {
            self.cut += 1;
            return None;
        }
        self.queue.push_back((e, d));
        Some(d)
    }

    /// 取下一件来办，从这时起“正在办”的层数是它的。
    pub fn next(&mut self) -> Option<E> {
        let (e, d) = self.queue.pop_front()?;
        self.depth = d;
        Some(e)
    }

    /// 正在办一串（取出过一件，还没 [`done`](Cascade::done)）。
    pub fn busy(&self) -> bool {
        self.depth > 0
    }

    /// 正在办的那件的层数，0 是没在办。
    pub fn depth(&self) -> u32 {
        self.depth
    }

    /// 一串办完：层数归零，没办的扔掉。
    pub fn done(&mut self) {
        self.depth = 0;
        self.queue.clear();
    }

    /// 到现在一共截断了几件。
    pub fn cut(&self) -> u32 {
        self.cut
    }
}

/// 带着一个连锁的局面。
pub trait Chained<E> {
    /// 局面里的那个连锁。
    fn cascade(&mut self) -> &mut Cascade<E>;
    /// 办一件事（办的时候可以再 [`emit`]）。
    fn handle(&mut self, e: E);
    /// 查档点：刚办完一件事（或顶层那一段），把这期间写过的量里跨了档的发进连锁
    /// （`rules::band::Bands::settle`）。没有带档位的量就不用写。
    fn settle(&mut self) {}
}

/// 发一件事，没在办就连着办完（见模块说明）。返回这件排上没有。
pub fn emit<E>(g: &mut impl Chained<E>, e: E) -> bool {
    let ok = g.cascade().emit(e).is_some();
    drain(g);
    ok
}

/// 把已经排着的事办完：顶层那一段写完、发完事以后叫它。已经在办时什么也不做。
pub fn drain<E>(g: &mut impl Chained<E>) {
    if g.cascade().busy() {
        return;
    }
    g.settle();
    while let Some(x) = g.cascade().next() {
        g.handle(x);
        g.settle();
    }
    g.cascade().done();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 事件 n 引出 2n 和 2n+1（n < 8 时）。
    struct Tree {
        c: Cascade<u32>,
        seen: Vec<(u32, u32)>,
    }

    impl Chained<u32> for Tree {
        fn cascade(&mut self) -> &mut Cascade<u32> {
            &mut self.c
        }
        fn handle(&mut self, n: u32) {
            self.seen.push((n, self.c.depth()));
            if n == 0 {
                // 办事时又从顶层入口发：只排队，不重入。
                assert!(emit(self, 1));
            } else if n < 8 {
                self.c.emit(2 * n);
                self.c.emit(2 * n + 1);
            }
        }
    }

    fn tree(cap: u32) -> Tree {
        Tree {
            c: Cascade::new(cap),
            seen: Vec::new(),
        }
    }

    /// 办的顺序一层层，第 3 层以下截断。
    #[test]
    fn cascade_goes_level_by_level_and_cuts_past_the_cap() {
        let mut t = tree(3);
        assert!(emit(&mut t, 1));
        assert_eq!(
            t.seen,
            [(1, 1), (2, 2), (3, 2), (4, 3), (5, 3), (6, 3), (7, 3)]
        );
        assert_eq!(t.c.cut(), 8);
        assert!(!t.c.busy());
        assert_eq!(t.c.depth(), 0);
    }

    #[test]
    fn emitting_while_busy_only_queues() {
        let mut t = tree(2);
        emit(&mut t, 0);
        assert_eq!(t.seen, [(0, 1), (1, 2)]);
    }

    #[test]
    fn cap_one_never_chains() {
        let mut t = tree(1);
        emit(&mut t, 1);
        assert_eq!((t.seen.len(), t.c.cut()), (1, 2));
    }
}
