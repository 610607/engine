//! 最小战棋（#205）：第二个只用可复用层搭的小游戏，和 `tests/minigame.rs` 一样不碰游戏层、
//! 客户端和本游戏的内容（`tests/layers.rs` 的 `small_games_use_only_the_reusable_layers` 拦）。
//!
//! 一张五乘五的小图，中间一列是河，只有正中一座桥；桥对岸的林子走进去多花一点。我方一名步兵
//! 有四点移动力；对岸一名弓手警戒着桥头：敌人走进它射程里的格子，它就放一箭（一回合一箭），
//! 中箭掉的血到了门槛，步兵被定身，余下的路不走了。
//!
//! 用到的部件：棋盘几何（`kernel::geom`）、空间（`rules::space`：可达格、最短路）、移动
//! （`rules::walk`：逐步走、没人插手时一口气算完、两者一致的核对）、回合制（`rules::turns`：
//! 几回合里步兵走、弓手射，每回合开头弓手重新上箭、定身解开）。一箭的结算（命中、伤害、
//! 定身）是这里自己写的。
//!
//! 界城那边“同一张图上首趟预演不变”由 `tests/first_trip.rs` 和参考轨迹管：寻路和一趟的走法
//! 换成这两个模块以后，它们逐字节一致。

use idle_engine::kernel::geom::Cell;
use idle_engine::kernel::geom::Grid;
use idle_engine::rules::space::{self, Graph};
use idle_engine::rules::turns::{self, Beat, Turns};
use idle_engine::rules::walk::{self, Flow, Leap, Walker};

const GRID: Grid = Grid { w: 5, h: 5 };

/// 地形。
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Ground {
    Plain,
    Forest,
    River,
    Bridge,
}

/// 地图：河在 x = 2，桥在正中；对岸 (3, 1)、(3, 3) 是林子。
fn ground(i: usize) -> Ground {
    match GRID.xy(i as Cell) {
        (2, 2) => Ground::Bridge,
        (2, _) => Ground::River,
        (3, 1) | (3, 3) => Ground::Forest,
        _ => Ground::Plain,
    }
}

fn at(x: i32, y: i32) -> usize {
    GRID.idx(x, y).unwrap() as usize
}

/// 一张图：平地、桥走进去花 1，林子花 2，河过不去；别的棋子站着的格子也过不去。
struct Map {
    blocked: Vec<usize>,
}

impl Graph for Map {
    type Cost = u32;
    fn size(&self) -> usize {
        GRID.tiles()
    }
    fn neighbors(&self, u: usize) -> impl Iterator<Item = usize> {
        GRID.neighbors(u as Cell).map(|c| c as usize)
    }
    fn enter(&self, v: usize) -> Option<u32> {
        if self.blocked.contains(&v) {
            return None;
        }
        match ground(v) {
            Ground::River => None,
            Ground::Forest => Some(2),
            Ground::Plain | Ground::Bridge => Some(1),
        }
    }
}

/// 对岸的弓手：站在哪、射多远（曼哈顿距离）、一箭多少伤害、这一回合还有没有箭。
#[derive(Clone, Debug, PartialEq)]
struct Archer {
    at: usize,
    range: i32,
    damage: i32,
    ready: bool,
}

/// 局面：弓手和这一回合的记录。
#[derive(Clone, Debug, PartialEq)]
struct Field {
    archer: Archer,
    log: Vec<String>,
}

impl Field {
    fn watches(&self, v: usize) -> bool {
        self.archer.ready && GRID.manhattan(self.archer.at as Cell, v as Cell) <= self.archer.range
    }

    /// 战斗结算：弓手对走进 `v` 的步兵放一箭。
    fn shoot(&mut self, foot: &mut Footman, v: usize) {
        self.archer.ready = false;
        let hit = (self.archer.damage - foot.armor).max(1);
        foot.hp -= hit;
        self.log.push(format!("shot at {v} for {hit}"));
        if foot.hp <= foot.pin_at {
            foot.pinned = true;
            self.log.push(format!("pinned at {v}"));
        }
    }
}

/// 我方步兵。
#[derive(Clone, Debug, PartialEq)]
struct Footman {
    at: usize,
    hp: i32,
    armor: i32,
    /// 血掉到这里（含）就被定身。
    pin_at: i32,
    pinned: bool,
    moved: u32,
}

impl Walker<Field> for Footman {
    /// 逐步：走进一格；在弓手射程里就挨一箭，被定身就停下。
    fn enter(&mut self, field: &mut Field, to: usize) -> Flow {
        self.at = to;
        self.moved += 1;
        if field.watches(to) {
            field.shoot(self, to);
        }
        if self.pinned {
            Flow::Halt
        } else {
            Flow::Go
        }
    }
}

impl Leap<Field> for Footman {
    /// 没人插手：路上没有一格在弓手的射程里（弓手没箭了也算）。
    fn quiet(&self, field: &Field, path: &[usize]) -> bool {
        !path.iter().any(|&v| field.watches(v))
    }

    /// 一口气走完：直接站到终点。
    fn leap(&mut self, _: &mut Field, path: &[usize]) -> usize {
        if let Some(&last) = path.last() {
            self.at = last;
        }
        self.moved += path.len() as u32;
        path.len()
    }
}

fn footman() -> Footman {
    Footman {
        at: at(0, 2),
        hp: 10,
        armor: 1,
        pin_at: 6,
        pinned: false,
        moved: 0,
    }
}

fn field(range: i32, damage: i32) -> Field {
    Field {
        archer: Archer {
            at: at(4, 2),
            range,
            damage,
            ready: true,
        },
        log: Vec::new(),
    }
}

/// 步兵走到 `to` 的路（不含站着的格子）。
fn path_to(map: &Map, from: usize, to: usize) -> Vec<usize> {
    let first: Vec<usize> = GRID
        .neighbors(from as Cell)
        .map(|c| c as usize)
        .filter(|&v| map.enter(v).is_some())
        .collect();
    space::shortest(map, &first, to).unwrap()
}

#[test]
fn four_moves_reach_across_the_bridge() {
    let map = Map {
        blocked: vec![at(4, 2)],
    };
    let reach = space::reach(&map, &[at(0, 2)], 4);
    let cost = |x, y| reach.iter().find(|(v, _)| *v == at(x, y)).map(|(_, c)| *c);
    assert_eq!(cost(0, 2), Some(0));
    assert_eq!(cost(2, 2), Some(2), "the bridge is two steps away");
    assert_eq!(cost(3, 2), Some(3));
    assert_eq!(cost(3, 1), None, "forest costs two: 3 + 2 is past four");
    assert_eq!(cost(4, 2), None, "the archer stands there");
    assert_eq!(cost(4, 1), None, "five steps away");
    assert_eq!(cost(2, 0), None, "the river");
    assert_eq!(cost(1, 4), Some(3));
    // 花费由小到大、一样时下标小的先：起点在最前，没有重复。
    assert!(reach
        .windows(2)
        .all(|w| (w[0].1, w[0].0) < (w[1].1, w[1].0)));
    // 这一岸十格，加上桥和桥头。
    assert_eq!(reach.len(), 12);
}

#[test]
fn the_way_over_the_river_takes_the_bridge() {
    let map = Map { blocked: vec![] };
    let way = path_to(&map, at(0, 2), at(3, 2));
    assert_eq!(way, vec![at(1, 2), at(2, 2), at(3, 2)]);
    // 去对岸的林子：先过桥，再上去（林子花 2，绕不开）。
    let way = path_to(&map, at(0, 0), at(3, 1));
    assert!(way.contains(&at(2, 2)));
    assert_eq!(way.last(), Some(&at(3, 1)));
}

#[test]
fn overwatch_pins_the_footman_on_the_bridgehead() {
    let map = Map {
        blocked: vec![at(4, 2)],
    };
    let mut foot = footman();
    let mut f = field(1, 5);
    let way = path_to(&map, foot.at, at(3, 2));
    assert!(!foot.quiet(&f, &way), "the bridgehead is in range");
    let n = walk::advance(&mut foot, &mut f, &way);
    // 走到 (3, 2) 进了射程：中一箭 5 - 1 = 4，血 10 → 6，到门槛，定身在那里。
    assert_eq!(n, 3);
    assert_eq!(foot.at, at(3, 2));
    assert!(foot.pinned);
    assert_eq!(foot.hp, 6);
    assert_eq!(f.log, vec!["shot at 13 for 4", "pinned at 13"]);
    assert!(!f.archer.ready);
}

#[test]
fn a_light_arrow_does_not_stop_the_march() {
    let map = Map { blocked: vec![] };
    let mut foot = footman();
    let mut f = field(2, 3);
    // 射程 2 罩住桥：在桥上中一箭 3 - 1 = 2，血 10 → 8，不到门槛；一回合只一箭，接着走。
    let way = path_to(&map, foot.at, at(3, 3));
    let n = walk::advance(&mut foot, &mut f, &way);
    assert_eq!(n, way.len());
    assert_eq!(foot.at, at(3, 3));
    assert_eq!(foot.hp, 8);
    assert!(!foot.pinned);
    assert_eq!(f.log, vec![format!("shot at {} for 2", at(2, 2))]);
}

/// 没人插手时跳跃和逐步一样：每个起点到每个能到的格子，弓手没箭（或射不到）时都比一遍。
#[test]
fn leaping_matches_walking_when_nobody_watches() {
    let map = Map {
        blocked: vec![at(4, 2)],
    };
    let mut checked = 0;
    for ready in [false, true] {
        for from in 0..GRID.tiles() {
            if map.enter(from).is_none() {
                continue;
            }
            for (to, _) in space::reach(&map, &[from], 6) {
                if to == from {
                    continue;
                }
                let mut foot = footman();
                foot.at = from;
                let mut f = field(1, 5);
                f.archer.ready = ready;
                let way = path_to(&map, from, to);
                if foot.quiet(&f, &way) {
                    checked += 1;
                }
                assert!(walk::leap_agrees(&foot, &f, &way, |a, b| a == b));
            }
        }
    }
    assert!(checked > 100, "only {checked} quiet paths");
}

/// 几回合的推进：每回合开头弓手上箭、步兵的定身解开；先步兵走（这一回合四点移动力能走到哪
/// 算到哪，进射程照样挨箭），再弓手对射程里的步兵放还剩的那一箭。步兵到了 `goal` 或倒下，这一
/// 局了结。
struct March {
    map: Map,
    goal: usize,
    foot: Footman,
    field: Field,
    /// 每回合走了几格。
    steps: Vec<usize>,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Side {
    Foot,
    Archer,
}

impl Turns for March {
    type Who = Side;
    /// 到了是 `true`，倒下是 `false`。
    type End = bool;

    fn segments(&self) -> usize {
        1
    }

    fn rounds(&self) -> u32 {
        5
    }

    fn open_segment(&mut self, _: usize) {}

    fn open_round(&mut self, _: usize, _: u32) {
        self.field.archer.ready = true;
        self.foot.pinned = false;
    }

    fn settled(&self) -> Option<bool> {
        if self.foot.hp <= 0 {
            Some(false)
        } else if self.foot.at == self.goal {
            Some(true)
        } else {
            None
        }
    }

    fn order(&mut self) -> Vec<Side> {
        vec![Side::Foot, Side::Archer]
    }

    fn attached(&self, _: Side) -> Vec<Side> {
        Vec::new()
    }

    fn may_go(&self, _: Side) -> bool {
        true
    }

    fn turn(&mut self, who: Side, _: Option<Side>) -> turns::Flow {
        match who {
            Side::Foot => {
                let way = path_to(&self.map, self.foot.at, self.goal);
                // 这一回合的四点移动力够走到哪。
                let mut left = 4;
                let n = way
                    .iter()
                    .take_while(|&&v| {
                        left -= self.map.enter(v).unwrap() as i32;
                        left >= 0
                    })
                    .count();
                let done = walk::advance(&mut self.foot, &mut self.field, &way[..n]);
                self.steps.push(done);
            }
            Side::Archer => {
                let v = self.foot.at;
                if self.field.watches(v) {
                    self.field.shoot(&mut self.foot, v);
                }
            }
        }
        turns::Flow::Go
    }

    fn close_round(&mut self, _: usize, _: u32) {}

    fn close_segment(&mut self, _: usize, _: Option<bool>) -> turns::Flow {
        turns::Flow::Go
    }
}

#[test]
fn the_footman_takes_the_bridgehead_over_rounds() {
    let mut m = March {
        map: Map { blocked: vec![] },
        goal: at(3, 1),
        foot: footman(),
        field: field(1, 3),
        steps: Vec::new(),
    };
    assert_eq!(turns::run(&mut m), Beat::Done);
    assert_eq!(m.settled(), Some(true), "{:?}", m.field.log);
    assert!(
        m.steps.len() >= 2,
        "it took more than one round: {:?}",
        m.steps
    );
    // 一回合最多一箭：箭数不超过回合数。
    let shots = m.field.log.iter().filter(|l| l.starts_with("shot")).count();
    assert!(shots >= 1 && shots <= m.steps.len(), "{:?}", m.field.log);
    // 第一回合走三格到桥头（林子那一格要两点，不够），弓手在自己的回合射一箭 3 - 1 = 2；第二
    // 回合走进林子。
    assert_eq!(m.steps, vec![3, 1]);
    assert_eq!(m.field.log, vec![format!("shot at {} for 2", at(3, 2))]);
    assert_eq!(m.foot.hp, 8);
}
