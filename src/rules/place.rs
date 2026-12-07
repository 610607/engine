//! 实体和容器的通用读写（docs/design-v2-decouple.md“R8 记录”）。
//!
//! 引擎层的实体表（`kernel::entity::Store`）只管“谁在哪”，不判断能不能放。能不能放分两半：
//! 这个容器**收不收**这种东西（容器的用途 `role` 是游戏给的数，收什么由游戏按定义的接口块说，
//! 这里叫 `takes`），和这个位置**空不空**（看容器的形状，这里管）。放（[`place`]）和交换
//! （[`swap`]）都先问 [`fits`]。这个游戏的 `takes` 在 `mech/query.rs`（`Cycle::fits`）。

use crate::kernel::entity::{Container, ContainerId, DefId, Entity, EntityId, Place, Shape, Store};

/// `to` 这个位置对实体 `id` 来说是空的：一袋总是；有编号的槽，这一格没别人；前后排，这一个
/// 次序上没别人（自己不算）。
pub fn free<S: Clone>(store: &Store<S>, id: EntityId, c: &Container, to: Place) -> bool {
    match (c.shape, to.slot) {
        (Shape::Bag, None) => true,
        (Shape::Slots(n), Some(k)) => {
            k < n && store.within(c.id).all(|(s, x)| s != Some(k) || x == id)
        }
        (Shape::Rows(rows), Some(k)) if rows > 0 => store
            .within(c.id)
            .all(|(s, x)| s.map(|s| s / rows) != Some(k / rows) || x == id),
        _ => false,
    }
}

/// 实体 `id` 能不能放到 `to`：容器收这种东西（`takes`，游戏说；它能看整张实体表，比如容器挂在
/// 谁身上），位置空着。
#[inline]
pub fn fits<S: Clone>(
    store: &Store<S>,
    id: EntityId,
    to: Place,
    takes: impl FnOnce(&Store<S>, &Entity<S>, &Container) -> bool,
) -> bool {
    let (Some(e), Some(c)) = (store.get(id), store.container(to.container)) else {
        return false;
    };
    takes(store, e, c) && free(store, id, c, to)
}

/// 把实体 `id` 放到 `to`（从原来的地方拿出来）；放不下（`fits` 说不）就什么也不动，返回 false。
pub fn place<S: Clone>(
    store: &mut Store<S>,
    id: EntityId,
    to: Place,
    fits: impl FnOnce(&Store<S>, EntityId, Place) -> bool,
) -> bool {
    fits(store, id, to) && store.try_place(id, to)
}

/// 交换 `a`、`b` 的位置；两个都得放得进对方原来的位置（判断时对方已经让开）。不行就都放回原处，
/// 返回 false。
pub fn swap<S: Clone>(
    store: &mut Store<S>,
    a: EntityId,
    b: EntityId,
    mut fits: impl FnMut(&Store<S>, EntityId, Place) -> bool,
) -> bool {
    let at = |s: &Store<S>, id| s.get(id).and_then(|e| e.at);
    let (Some(pa), Some(pb)) = (at(store, a), at(store, b)) else {
        return false;
    };
    // Each is judged with the other already out of the way.
    store.take(a);
    store.take(b);
    let ok = fits(store, a, pb) && fits(store, b, pa);
    let (ta, tb) = if ok { (pb, pa) } else { (pa, pb) };
    store.place(a, ta);
    store.place(b, tb);
    ok
}

/// 按 `ids` 的顺序找第一对换得成的（`try_swap` 说成），换一次就停。换成了返回 true。
pub fn swap_first_pair(
    ids: &[EntityId],
    mut try_swap: impl FnMut(EntityId, EntityId) -> bool,
) -> bool {
    for (k, a) in ids.iter().enumerate() {
        for b in &ids[k + 1..] {
            if try_swap(*a, *b) {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::entity::ContainerId;

    #[test]
    fn failed_placements_preserve_occupancy_across_a_save() {
        let mut store = Store::default();
        let id = EntityId(7);
        store.insert(Entity::new(id, "piece", ()));
        let slots = store.open(None, 0, Shape::Slots(2));
        let home = Place {
            container: slots,
            slot: Some(0),
        };
        store.place(id, home);

        let missing = Place {
            container: ContainerId(slots.0 + 1),
            slot: Some(0),
        };
        assert!(!place(&mut store, id, missing, |_, _, _| true));
        assert_eq!(store.get(id).unwrap().at, Some(home));
        assert_eq!(store.in_slot(slots, 0), Some(id));

        let rows = store.open(None, 0, Shape::Rows(0));
        let no_row = Place {
            container: rows,
            slot: Some(0),
        };
        assert!(!fits(&store, id, no_row, |_, _, _| true));
        store.remove(id);
        assert!(!place(&mut store, id, home, |_, _, _| true));
        assert_eq!(store.within(slots).len(), 0);
        let loaded: Store<()> =
            serde_json::from_str(&serde_json::to_string(&store).unwrap()).unwrap();
        assert_eq!(loaded.in_slot(slots, 0), store.in_slot(slots, 0));
    }
}

/// 局面里放着（在某个容器里）至少一个实体的定义，按 `ids` 的顺序，同一个定义只算一次。
pub fn placed<'s, 'i: 's, S: Clone>(
    store: &'s Store<S>,
    ids: &'i [DefId],
) -> impl Iterator<Item = &'i DefId> + 's {
    ids.iter()
        .filter(move |id| store.iter().any(|e| e.def == **id && e.at.is_some()))
}

/// 链能有多深：再深就当成绕回来了，不再走（引擎层不禁止容器成环）。
const CHAIN_MAX: u8 = 32;

/// 往上的链：`id` 所在容器的主人，那一个所在容器的主人……（不含 `id`），每个带它离 `id` 几步
/// （1 起），最多 `n` 步（`None`：到头）。
pub fn up<S: Clone>(store: &Store<S>, id: EntityId, n: Option<u8>) -> Vec<(EntityId, u8)> {
    let mut out = Vec::new();
    let mut at = id;
    for d in 1..=n.unwrap_or(CHAIN_MAX).min(CHAIN_MAX) {
        let Some(owner) = store
            .get(at)
            .and_then(|e| e.at)
            .and_then(|p| store.container(p.container))
            .and_then(|c| c.owner)
        else {
            break;
        };
        out.push((owner, d));
        at = owner;
    }
    out
}

/// 往下：`held(e)` 说实体 `e` 名下有哪些容器（引擎层不反查，由游戏给）；从 `id` 名下的容器起，
/// 一层层收里面的东西，每个带它离 `id` 几步（1 起）和它所在的容器，最多 `n` 步（`None`：
/// 到头）。先近后远，同一层按容器、再按容器里的次序。
pub fn down<S: Clone>(
    store: &Store<S>,
    id: EntityId,
    n: Option<u8>,
    held: impl Fn(EntityId) -> Vec<ContainerId>,
) -> Vec<(EntityId, u8, ContainerId)> {
    let mut out = Vec::new();
    let mut level = vec![id];
    for d in 1..=n.unwrap_or(CHAIN_MAX).min(CHAIN_MAX) {
        let mut next = Vec::new();
        for e in &level {
            for c in held(*e) {
                for (_, x) in store.within(c) {
                    out.push((x, d, c));
                    next.push(x);
                }
            }
        }
        if next.is_empty() {
            break;
        }
        level = next;
    }
    out
}
