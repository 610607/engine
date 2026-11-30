//! 动词登记表的格式（docs/design-v2-decouple.md“第二阶段”R6；R8 起是数据层的通用部分）。
//!
//! 句式的“做什么”是一串步，每一步是一个动词加它的参数（`{"verb": "add", …}`）。一个游戏的动词
//! 是它自己的一个枚举（serde 按 `verb` 认名字，参数多了少了都报错），外加一张同样顺序的登记表
//! （[`VerbSpec`] 的数组）：名字、是通用的还是这个游戏独有的、句式触发时执行还是常驻被读。
//! 执行的地方按 [`Verb::verb`] 的下标查执行函数的表（`rules::verb`），热循环里不查名字。

/// 动词登记表的一行。
#[derive(Clone, Copy, Debug)]
pub struct VerbSpec {
    /// 内容里写的名字（`"verb"` 的值）。
    pub name: &'static str,
    /// 通用动词（不认识具体玩法的动作：改一个量、发一个事件、开关……）还是游戏独有的。
    pub general: bool,
    /// 句式触发时执行（true），还是常驻、由规则去读（false）。
    pub runs: bool,
}

impl VerbSpec {
    /// 通用动词。
    pub const fn general(name: &'static str, runs: bool) -> VerbSpec {
        VerbSpec {
            name,
            general: true,
            runs,
        }
    }

    /// 游戏独有的、触发时执行的动词。
    pub const fn own(name: &'static str) -> VerbSpec {
        VerbSpec {
            name,
            general: false,
            runs: true,
        }
    }
}

/// 一个游戏的动词（一步）：它在登记表里是第几行。
pub trait Verb {
    /// 登记表，下标就是 [`Verb::verb`]。
    const SPECS: &'static [VerbSpec];
    fn verb(&self) -> usize;
    fn spec(&self) -> &'static VerbSpec {
        &Self::SPECS[self.verb()]
    }
}
