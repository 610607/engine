//! 第三个小游戏（#244）：一块小镇，只用可复用层（`kernel`、`rules`）搭。
//!
//! 十乘十的地，一条横贯的路，一条竖着的河（只有路过河的那一格是桥）。建筑是不旋转的正方形：
//! 水井 1×1、房子 2×2、镇中心 3×3，每座带一个门。小镇自己的规则（不是引擎的）：
//!
//! - 房子边挨着水井，每对多一份收成（长边挨着也只算一次）；
//! - 瞭望塔照看外边缘切比雪夫两格之内的地；
//! - 集市给“走路几步之内”的房子加成（隔着河要绕桥）；
//! - 门要开在路上，并且和镇中心的门连着同一张路网。
//!
//! 引擎只回答几何（`rules::lots`、`rules::space`），加多少全在这里。

use idle_engine::kernel::geom::Grid;
use idle_engine::rules::lots::{Lot, Lots, Metric};
use idle_engine::rules::space::{self, Graph};

const GRID: Grid = Grid { w: 10, h: 10 };
const ROAD_Y: i32 = 5;
const RIVER_X: i32 = 6;

fn at(x: i32, y: i32) -> u16 {
    GRID.idx(x, y).unwrap()
}

fn lot(x: i32, y: i32, size: u8, door: (i32, i32)) -> Lot {
    Lot {
        at: at(x, y),
        size,
        door: Some(at(door.0, door.1)),
    }
}

/// 走路的图：河走不进去（桥除外），地占着的格走不进去，每一格花一步。
struct Ground<'a> {
    lots: &'a Lots,
    roads: &'a [bool],
}

impl Graph for Ground<'_> {
    type Cost = u32;
    fn size(&self) -> usize {
        GRID.tiles()
    }
    fn neighbors(&self, u: usize) -> impl Iterator<Item = usize> {
        GRID.neighbors(u as u16).map(usize::from)
    }
    fn enter(&self, v: usize) -> Option<u32> {
        let (x, _) = GRID.xy(v as u16);
        if (x == RIVER_X && !self.roads[v]) || self.lots.at(v as u16).is_some() {
            return None;
        }
        Some(1)
    }
}

/// 路网的图：只有路上的格走得进去。
struct Roads<'a>(&'a [bool]);

impl Graph for Roads<'_> {
    type Cost = u32;
    fn size(&self) -> usize {
        GRID.tiles()
    }
    fn neighbors(&self, u: usize) -> impl Iterator<Item = usize> {
        GRID.neighbors(u as u16).map(usize::from)
    }
    fn enter(&self, v: usize) -> Option<u32> {
        self.0[v].then_some(1)
    }
}

fn main_road() -> Vec<bool> {
    (0..GRID.tiles() as u16)
        .map(|i| GRID.xy(i).1 == ROAD_Y)
        .collect()
}

#[test]
fn a_house_by_a_well_counts_once_however_long_the_shared_edge() {
    let mut town = Lots::new(GRID);
    let house = town.place(lot(0, 0, 2, (0, 2))).unwrap();
    // 两口井都挨着房子的右边；第二口和第一口也挨着。
    let well = town.place(lot(2, 0, 1, (3, 0))).unwrap();
    let well2 = town.place(lot(2, 1, 1, (3, 1))).unwrap();
    let pairs = town.touching();
    assert_eq!(pairs, vec![(house, well), (house, well2), (well, well2)]);
    // 小镇的规则：房子每挨着一口井多一份（每对一次）。
    let wells = [well, well2];
    let bonus = pairs
        .iter()
        .filter(|(a, b)| (*a == house && wells.contains(b)) || (*b == house && wells.contains(a)))
        .count();
    assert_eq!(bonus, 2);
    // 一座 2×2 房子和一座 3×3 中心整条边挨着，也只是一对。
    let mut t2 = Lots::new(GRID);
    let h = t2.place(lot(0, 0, 2, (0, 2))).unwrap();
    let c = t2.place(lot(2, 0, 3, (2, 3))).unwrap();
    assert_eq!(t2.touching(), vec![(h, c)]);
}

#[test]
fn a_watchtower_covers_from_its_outer_edge() {
    let mut town = Lots::new(GRID);
    let core = town.place(lot(0, 0, 3, (1, 3))).unwrap();
    let tower = town.place(lot(4, 1, 1, (4, 2))).unwrap();
    let near = town.place(lot(6, 2, 2, (6, 4))).unwrap();
    let far = town.place(lot(8, 7, 2, (8, 6))).unwrap();
    // 塔和中心之间隔着 x=3 一列（边挨着算一格），切比雪夫两格。
    assert_eq!(town.gap(tower, core, Metric::Chebyshev), Some(2));
    let watched = town.within(tower, 2, Metric::Chebyshev);
    assert_eq!(watched, vec![core, near]);
    assert!(!watched.contains(&far));
}

#[test]
fn walking_range_goes_round_by_the_bridge() {
    let mut roads = main_road();
    roads[at(RIVER_X, ROAD_Y) as usize] = true;
    let mut town = Lots::new(GRID);
    let market = town.place(lot(4, 1, 1, (4, 2))).unwrap();
    let across = town.place(lot(7, 1, 2, (7, 3))).unwrap();
    // 直线只隔着 x=5 和河两列（三格）；走路要下到路上、过桥、再上去。
    assert_eq!(town.gap(market, across, Metric::Manhattan), Some(3));
    let ground = Ground {
        lots: &town,
        roads: &roads,
    };
    let walked = town.walk_within(&ground, market, 20);
    let cost = walked.iter().find(|(b, _)| *b == across).map(|x| x.1);
    assert!(
        cost.is_some_and(|c| c > 3),
        "goes round by the bridge: {cost:?}"
    );
    assert!(town.walk_within(&ground, market, 2).is_empty());
    // 河上多一座桥，近多了。
    roads[at(RIVER_X, 1) as usize] = true;
    let ground = Ground {
        lots: &town,
        roads: &roads,
    };
    let walked = town.walk_within(&ground, market, 20);
    assert_eq!(
        walked.iter().find(|(b, _)| *b == across).map(|x| x.1),
        Some(1)
    );
}

#[test]
fn doors_must_open_on_the_road_network_of_the_core() {
    let mut roads = main_road();
    let mut town = Lots::new(GRID);
    let core = town.place(lot(0, 2, 3, (1, ROAD_Y))).unwrap();
    let shop = town.place(lot(8, 3, 2, (8, ROAD_Y))).unwrap();
    let shed = town.place(lot(4, 7, 1, (4, 6))).unwrap();
    let on_net = |roads: &[bool], id: u32| {
        let comp = space::components(&Roads(roads));
        let door = |i: u32| town.door(i).and_then(|d| comp[d as usize]);
        door(id).is_some() && door(id) == door(core)
    };
    assert!(on_net(&roads, shop));
    assert!(!on_net(&roads, shed), "the shed's door is off the road");
    // 路断了一格：店和中心不再连着。
    roads[at(5, ROAD_Y) as usize] = false;
    assert!(!on_net(&roads, shop));
}
