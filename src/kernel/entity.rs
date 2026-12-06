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

/// A container's number: its place in the store's container table.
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

/// Whether a container's members have positions.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    /// No positions: members are just in it.
    Bag,
    /// This many numbered slots, one member each.
    Slots(u16),
    /// A lineup in this many rows: slot = order in the lineup × rows + row. One member per order
    /// number; members read in slot order are in lineup order.
    Rows(u16),
}

/// Something entities can be in: a group's line, a shelf, a slot on a place…
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Container {
    pub id: ContainerId,
    /// The entity it hangs on (a group's line hangs on the group); none for a shared one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<EntityId>,
    /// What it is for, as a number the rules above the store give meaning to (a lineup, an
    /// equipment slot, the stash…): what may go in is decided by this.
    pub role: u16,
    pub shape: Shape,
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
    /// Tags this entity carries itself, by tag id, on top of what its definition carries (a
    /// plot: the origin tags of what it used to be).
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

/// Who is in one container, as (slot or 0, number), sorted. The first few sit in the struct
/// itself: most containers hold one or two things (a place's building, a person's item), and
/// the game copies its whole state often, so those must not each cost an allocation.
#[derive(Clone, Debug, Default)]
struct Members {
    few: [(u16, u32); FEW],
    /// How many of `few` are used; `SPILT` when the members are in `rest` instead.
    n: u8,
    rest: Vec<(u16, u32)>,
}

const FEW: usize = 2;
const SPILT: u8 = u8::MAX;

impl Members {
    #[inline]
    fn as_slice(&self) -> &[(u16, u32)] {
        if self.n == SPILT {
            &self.rest
        } else {
            &self.few[..self.n as usize]
        }
    }

    fn insert(&mut self, key: (u16, u32)) {
        if self.n != SPILT && (self.n as usize) < FEW {
            let n = self.n as usize;
            let at = self.few[..n].partition_point(|x| *x < key);
            self.few.copy_within(at..n, at + 1);
            self.few[at] = key;
            self.n += 1;
            return;
        }
        if self.n != SPILT {
            self.rest = self.few.to_vec();
            self.n = SPILT;
        }
        let at = self.rest.partition_point(|x| *x < key);
        self.rest.insert(at, key);
    }

    fn remove(&mut self, id: u32) {
        if self.n == SPILT {
            self.rest.retain(|x| x.1 != id);
            return;
        }
        let n = self.n as usize;
        if let Some(at) = self.few[..n].iter().position(|x| x.1 == id) {
            self.few.copy_within(at + 1..n, at);
            self.n -= 1;
        }
    }
}

/// The entity store: every entity by number, iterated in number order.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(bound(serialize = "S: Serialize", deserialize = "S: Deserialize<'de>"))]
#[serde(from = "Repr<S>")]
pub struct Store<S: Clone> {
    next_high: u32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    containers: Vec<Container>,
    /// The entities, in the same order as `ids`.
    items: Vec<Entity<S>>,
    /// The numbers, sorted, one per entity: lookups search this small array, then index `items`.
    #[serde(skip_serializing)]
    ids: Vec<u32>,
    /// Where each number band (`id >> BAND_BITS`) starts in `ids`. A band numbered densely from
    /// its base (all of a game's places, say) is then found without searching.
    #[serde(skip_serializing)]
    starts: [u32; BANDS + 1],
    /// Who is in each container, as (slot or 0, number), sorted. Rebuilt from the entities' `at`
    /// on load: where an entity is is stored once, on the entity.
    #[serde(skip_serializing)]
    inside: Vec<Members>,
}

/// Numbers are grouped in bands of `1 << BAND_BITS`; `HIGH` starts one, and a game numbers its own
/// kinds of thing from the others (this game: `mech::query::TILE_BASE` and its neighbours).
const BAND_BITS: u32 = 28;
const BANDS: usize = 1 << (32 - BAND_BITS);

/// The first number of band `k` (`HIGH` is band 4): a game numbers a kind of thing of its own from
/// one, densely, so the store finds it without searching.
pub const fn band(k: u32) -> u32 {
    k << BAND_BITS
}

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

#[derive(Deserialize)]
struct Repr<S> {
    next_high: u32,
    #[serde(default)]
    containers: Vec<Container>,
    items: Vec<Entity<S>>,
}

impl<S: Clone> From<Repr<S>> for Store<S> {
    fn from(r: Repr<S>) -> Self {
        let mut items = r.items;
        items.sort_by_key(|e| e.id);
        let ids: Vec<u32> = items.iter().map(|e| e.id.0).collect();
        let mut keys: Vec<(u32, u16, u32)> = Vec::new();
        for e in &items {
            if let Some(at) = e.at {
                keys.push((at.container.0, at.slot.unwrap_or(0), e.id.0));
            }
        }
        keys.sort_unstable();
        let mut inside = vec![Members::default(); r.containers.len()];
        for (c, slot, id) in keys {
            inside[c as usize].insert((slot, id));
        }
        Store {
            starts: band_starts(&ids),
            ids,
            items,
            next_high: r.next_high,
            containers: r.containers,
            inside,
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
            containers: Vec::new(),
            inside: Vec::new(),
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

    #[inline(always)]
    fn slot(&self, id: EntityId) -> Result<usize, usize> {
        let band = (id.0 >> BAND_BITS) as usize;
        let (lo, hi) = (self.starts[band] as usize, self.starts[band + 1] as usize);
        // Numbers in a band are distinct and at least its base, so number `base + k` sits at
        // place `k` or, when some before it are gone, a little to the left. A band numbered
        // densely from its base (all of a game's places, say) is found here at once.
        let guess = lo + (id.0 & ((1 << BAND_BITS) - 1)) as usize;
        if guess < hi && self.ids[guess] == id.0 {
            return Ok(guess);
        }
        self.search(id.0, lo, hi, guess)
    }

    /// The rest of `slot`: start at the guess and widen leftward.
    #[inline(never)]
    fn search(&self, id: u32, lo: usize, hi: usize, guess: usize) -> Result<usize, usize> {
        if lo == hi {
            return Err(lo);
        }
        let mut right = guess.min(hi - 1);
        if self.ids[right] < id {
            return Err(right + 1);
        }
        let mut step = 1;
        let mut left = right;
        while left > lo {
            left = left.saturating_sub(step).max(lo);
            if self.ids[left] <= id {
                break;
            }
            right = left;
            step *= 2;
        }
        self.ids[left..=right]
            .binary_search(&id)
            .map(|at| left + at)
            .map_err(|at| left + at)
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
                if let Some(p) = e.at {
                    self.index(e.id, p);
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
        let e = self.items.remove(at);
        if let Some(p) = e.at {
            self.unindex(e.id, p);
        }
        Some(e)
    }

    #[inline]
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

    // ---- containers ----

    /// Open a new container; its number is its place in the table.
    pub fn open(&mut self, owner: Option<EntityId>, role: u16, shape: Shape) -> ContainerId {
        let id = ContainerId(self.containers.len() as u32);
        self.containers.push(Container {
            id,
            owner,
            role,
            shape,
        });
        self.inside.push(Members::default());
        id
    }

    pub fn container(&self, id: ContainerId) -> Option<&Container> {
        self.containers.get(id.0 as usize)
    }

    fn index(&mut self, id: EntityId, p: Place) {
        self.inside[p.container.0 as usize].insert((p.slot.unwrap_or(0), id.0));
    }

    fn unindex(&mut self, id: EntityId, p: Place) {
        self.inside[p.container.0 as usize].remove(id.0);
    }

    /// Put entity `id` at `to`, taking it out of wherever it was. Says nothing about whether it
    /// belongs there or the slot is free: the rules above the store check that first.
    pub fn place(&mut self, id: EntityId, to: Place) {
        self.try_place(id, to);
    }

    /// Move only when both endpoints exist. A failed move leaves both indexes unchanged.
    pub fn try_place(&mut self, id: EntityId, to: Place) -> bool {
        let Ok(at) = self.slot(id) else { return false };
        if self.container(to.container).is_none() {
            return false;
        }
        if let Some(previous) = self.items[at].at.replace(to) {
            self.unindex(id, previous);
        }
        self.index(id, to);
        true
    }

    /// Take entity `id` out of the container it is in; it is then nowhere.
    pub fn take(&mut self, id: EntityId) {
        let Some(e) = self.get_mut(id) else { return };
        if let Some(p) = e.at.take() {
            self.unindex(id, p);
        }
    }

    /// Who is in container `c`, with their slots, in slot order (then number order).
    pub fn within(
        &self,
        c: ContainerId,
    ) -> impl DoubleEndedIterator<Item = (Option<u16>, EntityId)> + ExactSizeIterator + '_ {
        let slotted = !matches!(self.container(c).map(|x| x.shape), Some(Shape::Bag) | None);
        self.inside
            .get(c.0 as usize)
            .map(|v| v.as_slice())
            .unwrap_or(&[])
            .iter()
            .map(move |(slot, id)| (slotted.then_some(*slot), EntityId(*id)))
    }

    /// Who sits in slot `k` of container `c` (the first, if the rules above let several share).
    #[inline]
    pub fn in_slot(&self, c: ContainerId, k: u16) -> Option<EntityId> {
        let v = self.inside.get(c.0 as usize)?.as_slice();
        v.iter().find(|x| x.0 == k).map(|x| EntityId(x.1))
    }

    /// Whether the lookup tables (`ids`, `starts`, `inside`) agree with the entities, as a load
    /// would rebuild them. For tests and self-checks: the tables are never saved, so a slip in
    /// keeping them would not show in a save until the next load.
    pub fn consistent(&self) -> bool {
        let ids: Vec<u32> = self.items.iter().map(|e| e.id.0).collect();
        if ids != self.ids || band_starts(&ids) != self.starts || !ids.is_sorted() {
            return false;
        }
        let mut keys: Vec<(u32, u16, u32)> = Vec::new();
        for e in &self.items {
            if let Some(at) = e.at {
                if at.container.0 as usize >= self.containers.len() {
                    return false;
                }
                keys.push((at.container.0, at.slot.unwrap_or(0), e.id.0));
            }
        }
        keys.sort_unstable();
        let mut inside = vec![Vec::new(); self.containers.len()];
        for (c, slot, id) in keys {
            inside[c as usize].push((slot, id));
        }
        self.inside.len() == self.containers.len()
            && inside
                .iter()
                .zip(&self.inside)
                .all(|(want, have)| want.as_slice() == have.as_slice())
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
    /// Two bands of the test's own, as a game would number its tiles and districts.
    const TILE_BASE: u32 = 1 << 28;
    const DISTRICT_BASE: u32 = 1 << 29;

    #[test]
    fn writing_a_store_borrows_the_entity_state() {
        #[derive(Serialize)]
        struct State;
        impl Clone for State {
            fn clone(&self) -> Self {
                panic!("serializing the store cloned an entity")
            }
        }
        let mut store = Store::default();
        store.insert(Entity::new(EntityId(7), "piece", State));
        let json = serde_json::to_string(&store).unwrap();
        let expected =
            format!(r#"{{"next_high":{HIGH},"items":[{{"id":7,"def":"piece","state":null}}]}}"#);
        assert_eq!(json, expected);
    }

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
        // Lookups agree with a plain search whatever has been removed.
        let mut t: Store<i32> = Store::default();
        let mut live = Vec::new();
        for k in 0..200u32 {
            for id in [k * 3 + 1, TILE_BASE + k, HIGH + k] {
                t.insert(Entity::new(EntityId(id), "x", id as i32));
                live.push(id);
            }
        }
        for (n, id) in live.clone().into_iter().enumerate() {
            if n % 7 == 3 || n % 11 == 0 {
                t.remove(EntityId(id));
                live.retain(|x| *x != id);
            }
        }
        for probe in (0..700)
            .chain(TILE_BASE - 2..TILE_BASE + 210)
            .chain(HIGH - 2..HIGH + 210)
        {
            assert_eq!(
                t.get(EntityId(probe)).map(|e| e.state),
                live.contains(&probe).then_some(probe as i32),
                "{probe}"
            );
        }
        t.insert(Entity::new(EntityId(HIGH + 500), "x", 0));
        t.insert(Entity::new(EntityId(2), "x", 0));
        let ids: Vec<u32> = t.iter().map(|e| e.id.0).collect();
        assert!(ids.windows(2).all(|w| w[0] < w[1]));

        let bag = s.open(None, 0, Shape::Bag);
        let line = s.open(Some(EntityId(7)), 1, Shape::Rows(2));
        let slot = |k| Place {
            container: line,
            slot: Some(k),
        };
        s.place(EntityId(7), slot(3));
        s.place(EntityId(3), slot(0));
        let order = |s: &Store<i32>, c| s.within(c).map(|(_, e)| e.0).collect::<Vec<_>>();
        assert_eq!(order(&s, line), vec![3, 7]);
        s.place(
            EntityId(3),
            Place {
                container: bag,
                slot: None,
            },
        );
        assert_eq!(order(&s, line), vec![7]);
        assert_eq!(order(&s, bag), vec![3]);
        let h = s.alloc_high();
        assert_eq!(h, EntityId(HIGH));
        assert_eq!(s.alloc_high(), EntityId(HIGH + 1));
        let ids: Vec<u32> = s.iter().map(|e| e.id.0).collect();
        assert_eq!(ids, vec![3, 7]);
        let json = serde_json::to_string(&s).unwrap();
        let back: Store<i32> = serde_json::from_str(&json).unwrap();
        assert_eq!(serde_json::to_string(&back).unwrap(), json);
        assert_eq!(order(&back, line), vec![7]);
        assert_eq!(order(&back, bag), vec![3]);
        assert_eq!(back.alloc_high_peek(), HIGH + 2);
    }

    impl<S: Clone> Store<S> {
        fn alloc_high_peek(&self) -> u32 {
            self.next_high
        }
    }
}
