//! 回合制（docs/architecture.md“回合制”）：不认识任何一个游戏、也不只管打仗的回合骨架。
//!
//! 一局分几段（打仗里叫波，集市里是一批货），每段最多几轮；每轮开头由游戏补点数、结算持续
//! 效果，然后按游戏给的先后（[`Turns::order`]）一个个轮到；挂在别人身上的参与者
//! （[`Turns::attached`]）紧跟着它的宿主行动，一层层往下。每做完一件事都问一次“这一段了结
//! 没有”（[`Turns::settled`]），了结了就不再轮下去；轮数用完也算这一段结束（没了结）。一段
//! 结束后游戏决定接着下一段还是整局停下（[`Flow::Halt`]）。
//!
//! 推进是一步一步的（[`Session::next`]），所以几局回合制可以挂在同一条时间线上交替推进：游戏
//! 按自己的节奏轮流推它们，它们读写同一份局面（`tests/market.rs`：集市的出价轮和打架的回合）。
//! 一口气打完就是一直推到 [`Beat::Done`]（[`run`]）。
//!
//! 轮到谁时做什么由选择者定（[`Decide`]）：优先表（[`Preset`]）就是自动，一串存好的选择
//! （[`Replay`]）就是逐步推进的重放；选择者停下时整局停在这一问上。

/// 一件事之后接着推进，还是整局停下（暂停在一问上、撤出、或者游戏说这一局到此为止）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    Go,
    Halt,
}

/// 游戏实现它，回合骨架按它推进。`Who` 是参与者的句柄，`End` 是一段怎么了结的（游戏自己的
/// 词：哪边赢了、成交了……）。
pub trait Turns {
    type Who: Copy;
    type End;
    /// 一共几段。
    fn segments(&self) -> usize;
    /// 一段最多几轮。
    fn rounds(&self) -> u32;
    /// 第 `seg` 段开始（从 0 数）：换上这一段的参与者、记一笔。
    fn open_segment(&mut self, seg: usize);
    /// 第 `round` 轮开始（每段从 1 数）：补点数、结算持续效果。
    fn open_round(&mut self, seg: usize, round: u32);
    /// 这一段了结了没有；了结了就不再轮下去。
    fn settled(&self) -> Option<Self::End>;
    /// 这一轮谁先谁后（不含挂在别人身上的）。
    fn order(&mut self) -> Vec<Self::Who>;
    /// 挂在 `host` 身上的参与者，按先后；它们紧跟着 `host` 行动。
    fn attached(&self, host: Self::Who) -> Vec<Self::Who>;
    /// 挂着的参与者这会儿能不能行动（比如宿主倒了，它也跟着出局）。
    fn may_go(&self, who: Self::Who) -> bool;
    /// 轮到 `who`（挂在 `host` 身上的才有 `host`）：它这一回合做的所有事。
    fn turn(&mut self, who: Self::Who, host: Option<Self::Who>) -> Flow;
    /// 这一轮所有人都轮过了。
    fn close_round(&mut self, seg: usize, round: u32);
    /// 第 `seg` 段结束：`end` 是怎么了结的，轮数用完没了结是 `None`。返回接着下一段还是整局停下。
    fn close_segment(&mut self, seg: usize, end: Option<Self::End>) -> Flow;
}

/// 推进一步发生了什么。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Beat<W> {
    /// 第几段开始了。
    Begin(usize),
    /// 这一段的第几轮开始了。
    Round(u32),
    /// 轮完了一个（连同挂在它身上的）。
    Turned(W),
    /// 这一轮所有人都轮过了。
    RoundOver,
    /// 一段结束了，接着下一段。
    SegmentOver(usize),
    /// 整局停下了（停在一问上、撤出、或者游戏说到此为止）。之后再推也不动。
    Halted,
    /// 所有段都走完了。
    Done,
}

enum Stage<E> {
    Begin,
    Round,
    Turn,
    Close(Option<E>),
    Over,
    Done,
}

/// 一局回合制推进到哪了：第几段、第几轮、这一轮的先后和轮到第几个。局面在游戏那边，这里只
/// 记位置，所以几局可以共用一份局面、交替推进。
pub struct Session<W, E> {
    seg: usize,
    round: u32,
    order: Vec<W>,
    at: usize,
    stage: Stage<E>,
}

impl<W: Copy, E> Default for Session<W, E> {
    fn default() -> Self {
        Self::new()
    }
}

impl<W: Copy, E> Session<W, E> {
    pub fn new() -> Self {
        Session {
            seg: 0,
            round: 0,
            order: Vec::new(),
            at: 0,
            stage: Stage::Begin,
        }
    }

    /// 现在在第几段（从 0 数）。
    pub fn segment(&self) -> usize {
        self.seg
    }

    /// 现在是这一段的第几轮（还没开始是 0）。
    pub fn round(&self) -> u32 {
        self.round
    }

    /// 走完了或停下了。
    pub fn over(&self) -> bool {
        matches!(self.stage, Stage::Over | Stage::Done)
    }

    /// 推进一步：开一段、开一轮、轮完一个（连同挂在它身上的）、收一轮、或者收一段。
    pub fn next<T: Turns<Who = W, End = E>>(&mut self, game: &mut T) -> Beat<W> {
        match std::mem::replace(&mut self.stage, Stage::Over) {
            Stage::Begin => {
                if self.seg >= game.segments() {
                    self.stage = Stage::Done;
                    return Beat::Done;
                }
                game.open_segment(self.seg);
                self.round = 0;
                self.stage = Stage::Round;
                Beat::Begin(self.seg)
            }
            Stage::Round => {
                if self.round >= game.rounds() {
                    self.stage = Stage::Close(None);
                    return self.next(game);
                }
                self.round += 1;
                game.open_round(self.seg, self.round);
                self.stage = match game.settled() {
                    Some(end) => Stage::Close(Some(end)),
                    None => {
                        self.order = game.order();
                        self.at = 0;
                        Stage::Turn
                    }
                };
                Beat::Round(self.round)
            }
            Stage::Turn => {
                let Some(&who) = self.order.get(self.at) else {
                    game.close_round(self.seg, self.round);
                    self.stage = match game.settled() {
                        Some(end) => Stage::Close(Some(end)),
                        None => Stage::Round,
                    };
                    return Beat::RoundOver;
                };
                self.at += 1;
                if game.turn(who, None) == Flow::Halt || follow(game, who) == Flow::Halt {
                    self.stage = Stage::Over;
                    return Beat::Halted;
                }
                if game.settled().is_some() {
                    // Nobody else goes this round; the round still closes.
                    self.at = self.order.len();
                }
                self.stage = Stage::Turn;
                Beat::Turned(who)
            }
            Stage::Close(end) => {
                if game.close_segment(self.seg, end) == Flow::Halt {
                    self.stage = Stage::Over;
                    return Beat::Halted;
                }
                let seg = self.seg;
                self.seg += 1;
                self.stage = Stage::Begin;
                Beat::SegmentOver(seg)
            }
            Stage::Over => Beat::Halted,
            Stage::Done => {
                self.stage = Stage::Done;
                Beat::Done
            }
        }
    }
}

/// 挂在 `host` 身上的一个个轮到，各自身上挂的紧跟着它；这一段了结了或者它不能行动就跳过。
/// [`Session::next`] 在宿主的回合后面接着调它。
pub fn follow<T: Turns>(game: &mut T, host: T::Who) -> Flow {
    for r in game.attached(host) {
        if !game.may_go(r) || game.settled().is_some() {
            continue;
        }
        if game.turn(r, Some(host)) == Flow::Halt || follow(game, r) == Flow::Halt {
            return Flow::Halt;
        }
    }
    Flow::Go
}

/// 一口气推到底：走完所有段（[`Beat::Done`]）或停下（[`Beat::Halted`]），返回是哪一个。
pub fn run<T: Turns>(game: &mut T) -> Beat<T::Who> {
    let mut s = Session::new();
    loop {
        match s.next(game) {
            b @ (Beat::Done | Beat::Halted) => return b,
            _ => {}
        }
    }
}

/// 一问：游戏把“轮到谁、能做什么”装在里面，[`Preset`] 照它的 `preset` 答。
pub trait Question {
    type Pick: Clone;
    /// 优先表会怎么选。
    fn preset(&self) -> Self::Pick;
}

/// 选择者：轮到谁行动时由它定做什么。返回 `None` 就在这里停下（整局停在这一问上）。
pub trait Decide<Q: Question> {
    fn decide(&mut self, ask: &Q) -> Option<Q::Pick>;
}

/// 优先表：每一问都选 `preset`（自动推进就是这样）。
pub struct Preset;

impl<Q: Question> Decide<Q> for Preset {
    fn decide(&mut self, ask: &Q) -> Option<Q::Pick> {
        Some(ask.preset())
    }
}

/// 按一串已经做好的选择依次回答，用完就停下：逐步推进时存的就是这串选择，“接着走”就是带着多
/// 一个选择从头重放。
pub struct Replay<'p, P> {
    picks: &'p [P],
    next: usize,
}

impl<'p, P> Replay<'p, P> {
    pub fn new(picks: &'p [P]) -> Self {
        Replay { picks, next: 0 }
    }
}

impl<Q: Question> Decide<Q> for Replay<'_, Q::Pick> {
    fn decide(&mut self, _: &Q) -> Option<Q::Pick> {
        let p = self.picks.get(self.next)?.clone();
        self.next += 1;
        Some(p)
    }
}
