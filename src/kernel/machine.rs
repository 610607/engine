//! 有限状态图。定义在封存后不可变，实例独立，批次中任意一步失败则整批不生效。
use std::collections::{BTreeMap, BTreeSet};
pub type Id = u32;

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Duplicate,
    Unknown,
    InvalidGraph,
    InvalidTransition,
    Sealed,
    Unsealed,
}
#[derive(Default)]
pub struct Registry {
    graphs: BTreeMap<Id, Graph>,
    live: BTreeMap<Id, (Id, Id)>,
    sealed: bool,
}
struct Graph {
    initial: Id,
    count: Id,
    edges: BTreeMap<(Id, Id), Id>,
}
impl Registry {
    pub fn define(&mut self, key: Id, count: Id, initial: Id) -> Result<(), Error> {
        if self.sealed {
            return Err(Error::Sealed);
        }
        if initial >= count {
            return Err(Error::InvalidGraph);
        }
        if self.graphs.contains_key(&key) {
            return Err(Error::Duplicate);
        }
        self.graphs.insert(
            key,
            Graph {
                initial,
                count,
                edges: BTreeMap::new(),
            },
        );
        Ok(())
    }
    pub fn edge(&mut self, key: Id, from: Id, event: Id, to: Id) -> Result<(), Error> {
        if self.sealed {
            return Err(Error::Sealed);
        }
        let g = self.graphs.get_mut(&key).ok_or(Error::Unknown)?;
        if from >= g.count || to >= g.count {
            return Err(Error::InvalidGraph);
        }
        if g.edges.contains_key(&(from, event)) {
            return Err(Error::Duplicate);
        }
        g.edges.insert((from, event), to);
        Ok(())
    }
    /// 每个可复用交互都要能从初态进入，也能返回初态。
    pub fn seal(&mut self) -> Result<(), Error> {
        for g in self.graphs.values() {
            for reverse in [false, true] {
                let mut seen = BTreeSet::from([g.initial]);
                loop {
                    let before = seen.len();
                    for (&(a, _), &b) in &g.edges {
                        let (a, b) = if reverse { (b, a) } else { (a, b) };
                        if seen.contains(&a) {
                            seen.insert(b);
                        }
                    }
                    if seen.len() == before {
                        break;
                    }
                }
                if seen.len() != g.count as usize {
                    return Err(Error::InvalidGraph);
                }
            }
        }
        self.sealed = true;
        Ok(())
    }
    pub fn bind(&mut self, key: Id, instance: Id) -> Result<(), Error> {
        if !self.sealed {
            return Err(Error::Unsealed);
        }
        let g = self.graphs.get(&key).ok_or(Error::Unknown)?;
        if self.live.contains_key(&instance) {
            return Err(Error::Duplicate);
        }
        self.live.insert(instance, (key, g.initial));
        Ok(())
    }
    pub fn state(&self, id: Id) -> Option<Id> {
        self.live.get(&id).map(|x| x.1)
    }
    pub fn dispose(&mut self, id: Id) -> bool {
        self.live.remove(&id).is_some()
    }
    pub fn dispatch(&mut self, events: &[(Id, Id)]) -> Result<(), Error> {
        let mut staged = BTreeMap::new();
        for &(id, event) in events {
            let &(key, current) = self.live.get(&id).ok_or(Error::Unknown)?;
            let from = *staged.get(&id).unwrap_or(&current);
            let to = self.graphs[&key]
                .edges
                .get(&(from, event))
                .ok_or(Error::InvalidTransition)?;
            staged.insert(id, *to);
        }
        for (id, state) in staged {
            self.live.get_mut(&id).unwrap().1 = state;
        }
        Ok(())
    }
}
