//! 读写足迹（#215 算子化）：一步、一条句式读哪些量、写哪些量。
//!
//! 句式的“做什么”当成算子看：读一组量、写一组量，同样的输入给同样的输出。足迹由数据算出来
//! （条件式读的量、每一步按参数登记的读写），不用人手标。用处：
//!
//! - 按依赖唤醒：一个量变了，只叫醒读它的句式（[`Footprint::reads_any`]）。
//! - 先后会不会影响结果：两条句式写的量和对方读写的量不重叠，谁先谁后结果一样
//!   （[`Footprint::clashes`]）。
//!
//! “量”是什么由游戏定（`F`，通常是游戏自己的枚举：条件式能读的量，加上只写不读的状态）。这里
//! 只管集合的合并和比较，不认识任何一个游戏。

/// 足迹里的一样东西：什么时候算和另一样碰上。默认是同一样；游戏可以有粗细两级（比如“所有
/// 标签的层数”碰上“某个标签的层数”）。
pub trait Overlap: Copy + Eq {
    fn overlaps(&self, other: &Self) -> bool {
        self == other
    }
}

impl Overlap for u8 {}
impl Overlap for u16 {}
impl Overlap for u32 {}
impl Overlap for i32 {}
impl Overlap for usize {}

/// 读哪些、写哪些（各自不重复，按第一次登记的先后）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Footprint<F> {
    pub reads: Vec<F>,
    pub writes: Vec<F>,
}

impl<F> Default for Footprint<F> {
    fn default() -> Self {
        Footprint {
            reads: Vec::new(),
            writes: Vec::new(),
        }
    }
}

fn put<F: Overlap>(v: &mut Vec<F>, f: F) {
    if !v.contains(&f) {
        v.push(f);
    }
}

impl<F: Overlap> Footprint<F> {
    pub fn new() -> Self {
        Self::default()
    }

    /// 记一个读的量。
    pub fn read(&mut self, f: F) -> &mut Self {
        put(&mut self.reads, f);
        self
    }

    /// 记一个写的量。
    pub fn write(&mut self, f: F) -> &mut Self {
        put(&mut self.writes, f);
        self
    }

    /// 把另一份并进来。
    pub fn absorb(&mut self, other: &Footprint<F>) -> &mut Self {
        for &f in &other.reads {
            put(&mut self.reads, f);
        }
        for &f in &other.writes {
            put(&mut self.writes, f);
        }
        self
    }

    /// 读不读这些量里的哪一个（碰上就算）。
    pub fn reads_any(&self, fs: &[F]) -> bool {
        fs.iter().any(|f| self.reads.iter().any(|r| r.overlaps(f)))
    }

    /// 写不写这个量（碰上就算）。
    pub fn writes(&self, f: F) -> bool {
        self.writes.iter().any(|w| w.overlaps(&f))
    }

    /// 两份的先后会不会影响结果：一方写的量，另一方读或写。
    pub fn clashes(&self, other: &Footprint<F>) -> bool {
        let hits = |w: &[F], o: &Footprint<F>| {
            w.iter()
                .any(|f| o.reads.iter().chain(&o.writes).any(|x| x.overlaps(f)))
        };
        hits(&self.writes, other) || hits(&other.writes, self)
    }
}

/// 一样东西（一步、一个条件、一条句式）碰到的量。
pub trait Touches<F> {
    /// 把自己读写的量记进 `fp`。
    fn touches(&self, fp: &mut Footprint<F>);

    /// 只有自己的一份足迹。
    fn footprint(&self) -> Footprint<F>
    where
        F: Overlap,
    {
        let mut fp = Footprint::new();
        self.touches(&mut fp);
        fp
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clashes_only_through_a_write() {
        let mut a = Footprint::new();
        a.read(1).write(2);
        let mut b = Footprint::new();
        b.read(1).write(3);
        assert!(!a.clashes(&b), "both only read 1");
        b.read(2);
        assert!(a.clashes(&b) && b.clashes(&a), "b reads what a writes");
        let mut c = Footprint::new();
        c.write(1).write(1);
        assert_eq!(c.writes, vec![1]);
        assert!(c.clashes(&a));
    }
}
