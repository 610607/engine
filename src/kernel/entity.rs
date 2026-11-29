//! 实体：编号、定义、品质、标签、位置和状态（docs/design-v2-refactor.md，“目标类型”）。
//! 引擎层只管“谁是谁、在哪”，不认识任何游戏内容：定义 id 是一个不透明的字符串，状态的类型
//! 由机制层给，实体表按编号排好。

use serde::{Deserialize, Serialize};

/// A definition id: names an entry of the data layer's definition table.
pub type DefId = String;

/// An entity's number. Numbers below [`HIGH`] come from the game's own counter (the one events and
/// reports also draw from); things that become entities later draw from [`Store::alloc_high`].
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EntityId(pub u32);

impl PartialEq<u32> for EntityId {
    fn eq(&self, other: &u32) -> bool {
        self.0 == *other
    }
}

/// First number of the high range ([`Store::alloc_high`]).
pub const HIGH: u32 = 1 << 30;
/// Board tiles are numbered `TILE_BASE + board index`, so number order is board order.
pub const TILE_BASE: u32 = 1 << 28;
/// Districts are numbered `DISTRICT_BASE + district index`.
pub const DISTRICT_BASE: u32 = 1 << 29;

/// A container's number (containers come with step C1).
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ContainerId(pub u32);

/// Where an entity is: a container and, for a container with positions, which one.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub container: ContainerId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<u16>,
}

fn is_zero(v: &u8) -> bool {
    *v == 0
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entity<S> {
    pub id: EntityId,
    pub def: DefId,
    /// Quality; 0 everywhere during the refactor.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub tier: u8,
    /// Tags kept between battles (none yet: battle tags do not leave the battle).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// The container it is in; `None` when it is nowhere (every entity until C1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<Place>,
    pub state: S,
}

impl<S> Entity<S> {
    pub fn new(id: EntityId, def: impl Into<DefId>, state: S) -> Self {
        Entity {
            id,
            def: def.into(),
            tier: 0,
            tags: vec![],
            at: None,
            state,
        }
    }
}

/// The entity store: every entity by number, iterated in number order.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(bound(serialize = "S: Serialize", deserialize = "S: Deserialize<'de>"))]
#[serde(from = "Repr<S>", into = "Repr<S>")]
pub struct Store<S: Clone> {
    /// The numbers, sorted, one per entity: lookups search this small array, then index `items`.
    ids: Vec<u32>,
    /// The entities, in the same order as `ids`.
    items: Vec<Entity<S>>,
    /// Where each number band (`id >> BAND_BITS`) starts in `ids`. A band numbered densely from
    /// its base (board tiles, districts) is then found without searching.
    starts: [u32; BANDS + 1],
    next_high: u32,
}

/// Numbers are grouped in bands of `1 << BAND_BITS`; `TILE_BASE`, `DISTRICT_BASE` and `HIGH` each
/// start one.
const BAND_BITS: u32 = 28;
const BANDS: usize = 1 << (32 - BAND_BITS);

fn band_starts(ids: &[u32]) -> [u32; BANDS + 1] {
    let mut starts = [0u32; BANDS + 1];
    for id in ids {
        starts[(id >> BAND_BITS) as usize + 1] += 1;
    }
    for b in 0..BANDS {
        starts[b + 1] += starts[b];
    }
    starts
}

#[derive(Clone, Serialize, Deserialize)]
struct Repr<S> {
    next_high: u32,
    items: Vec<Entity<S>>,
}

impl<S: Clone> From<Repr<S>> for Store<S> {
    fn from(r: Repr<S>) -> Self {
        let mut items = r.items;
        items.sort_by_key(|e| e.id);
        let ids: Vec<u32> = items.iter().map(|e| e.id.0).collect();
        Store {
            starts: band_starts(&ids),
            ids,
            items,
            next_high: r.next_high,
        }
    }
}

impl<S: Clone> From<Store<S>> for Repr<S> {
    fn from(s: Store<S>) -> Self {
        Repr {
            next_high: s.next_high,
            items: s.items,
        }
    }
}

impl<S: Clone> Default for Store<S> {
    fn default() -> Self {
        Store {
            ids: Vec::new(),
            items: Vec::new(),
            starts: [0; BANDS + 1],
            next_high: HIGH,
        }
    }
}

impl<S: Clone> Store<S> {
    /// A number from the high range, never handed out before in this store.
    pub fn alloc_high(&mut self) -> EntityId {
        let id = EntityId(self.next_high);
        self.next_high += 1;
        id
    }

    #[inline]
    fn slot(&self, id: EntityId) -> Result<usize, usize> {
        let band = (id.0 >> BAND_BITS) as usize;
        let (lo, hi) = (self.starts[band] as usize, self.starts[band + 1] as usize);
        // A band numbered densely from its base holds number `base + k` at place `k`.
        let guess = lo + (id.0 & ((1 << BAND_BITS) - 1)) as usize;
        if guess < hi && self.ids[guess] == id.0 {
            return Ok(guess);
        }
        self.ids[lo..hi]
            .binary_search(&id.0)
            .map(|at| lo + at)
            .map_err(|at| lo + at)
    }

    /// Where the entities numbered `lo..hi` sit in `items`.
    fn span(&self, lo: u32, hi: u32) -> std::ops::Range<usize> {
        let a = self.ids.partition_point(|x| *x < lo);
        let b = self.ids.partition_point(|x| *x < hi);
        a..b.max(a)
    }

    /// Put `e` in under its number. Panics when the number is taken: two things with one number
    /// would be a bug in whoever handed it out.
    pub fn insert(&mut self, e: Entity<S>) {
        match self.slot(e.id) {
            Ok(_) => panic!("entity {} inserted twice", e.id.0),
            Err(at) => {
                for s in &mut self.starts[(e.id.0 >> BAND_BITS) as usize + 1..] {
                    *s += 1;
                }
                self.ids.insert(at, e.id.0);
                self.items.insert(at, e);
            }
        }
    }

    pub fn remove(&mut self, id: EntityId) -> Option<Entity<S>> {
        let at = self.slot(id).ok()?;
        for s in &mut self.starts[(id.0 >> BAND_BITS) as usize + 1..] {
            *s -= 1;
        }
        self.ids.remove(at);
        Some(self.items.remove(at))
    }

    pub fn get(&self, id: EntityId) -> Option<&Entity<S>> {
        self.slot(id).ok().map(|at| &self.items[at])
    }

    pub fn get_mut(&mut self, id: EntityId) -> Option<&mut Entity<S>> {
        self.slot(id).ok().map(|at| &mut self.items[at])
    }

    pub fn contains(&self, id: EntityId) -> bool {
        self.slot(id).is_ok()
    }

    /// Every entity in number order.
    pub fn iter(&self) -> impl Iterator<Item = &Entity<S>> + '_ {
        self.items.iter()
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut Entity<S>> + '_ {
        self.items.iter_mut()
    }

    /// The entities numbered `lo..hi`, in number order.
    pub fn range(
        &self,
        lo: u32,
        hi: u32,
    ) -> impl DoubleEndedIterator<Item = &Entity<S>> + ExactSizeIterator + '_ {
        self.items[self.span(lo, hi)].iter()
    }

    pub fn range_mut(
        &mut self,
        lo: u32,
        hi: u32,
    ) -> impl DoubleEndedIterator<Item = &mut Entity<S>> + ExactSizeIterator + '_ {
        let span = self.span(lo, hi);
        self.items[span].iter_mut()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iterates_by_number_and_round_trips() {
        let mut s: Store<i32> = Store::default();
        s.insert(Entity::new(EntityId(7), "b", 1));
        s.insert(Entity::new(EntityId(3), "a", 2));
        for k in [2, 0, 1] {
            s.insert(Entity::new(EntityId(TILE_BASE + k), "t", 10 + k as i32));
        }
        s.insert(Entity::new(EntityId(DISTRICT_BASE), "d", 20));
        assert_eq!(s.get(EntityId(TILE_BASE + 1)).map(|e| e.state), Some(11));
        assert_eq!(s.get(EntityId(DISTRICT_BASE)).map(|e| e.state), Some(20));
        assert_eq!(s.get(EntityId(7)).map(|e| e.state), Some(1));
        assert!(s.get(EntityId(5)).is_none());
        assert_eq!(s.range(TILE_BASE, DISTRICT_BASE).len(), 3);
        for k in 0..3 {
            s.remove(EntityId(TILE_BASE + k));
        }
        s.remove(EntityId(DISTRICT_BASE));
        assert!(s.get(EntityId(TILE_BASE)).is_none());
        let h = s.alloc_high();
        assert_eq!(h, EntityId(HIGH));
        assert_eq!(s.alloc_high(), EntityId(HIGH + 1));
        let ids: Vec<u32> = s.iter().map(|e| e.id.0).collect();
        assert_eq!(ids, vec![3, 7]);
        let json = serde_json::to_string(&s).unwrap();
        let back: Store<i32> = serde_json::from_str(&json).unwrap();
        assert_eq!(serde_json::to_string(&back).unwrap(), json);
        assert_eq!(back.alloc_high_peek(), HIGH + 2);
    }

    impl<S: Clone> Store<S> {
        fn alloc_high_peek(&self) -> u32 {
            self.next_high
        }
    }
}
