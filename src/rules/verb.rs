//! 动词的执行表（docs/design-v2-decouple.md“R6 记录”“R8 记录”）。
//!
//! 一个游戏的动词是它自己的枚举，带一张登记表（`data::grammar::Verb::SPECS`）。执行的地方另有
//! 一张同样下标的表：第 `i` 行是第 `i` 个动词的执行函数，`None` 是不在这里执行（常驻的、由别的
//! 地方做的）。读内容时动词已经是枚举，所以执行是按下标取函数（[`perform`]），热循环里不查名字。
//! 执行函数要什么（局面、场合）由游戏定，这里只按顺序把一串步交给它。

use crate::data::grammar::Verb;

/// 按顺序做一串步：每一步按它的动词下标在 `table` 里取函数，有就交给 `call`。
#[inline]
pub fn perform<O: Verb, R: Copy>(steps: &[O], table: &[Option<R>], mut call: impl FnMut(R, &O)) {
    for o in steps {
        if let Some(run) = table[o.verb()] {
            call(run, o);
        }
    }
}

/// 执行表和登记表对不上的地方（测试里用）：表的长度不对；或者登记表说“触发时执行”、不在
/// `elsewhere`（由别的地方执行的动词名）里，执行表却没有函数；或者反过来。
pub fn mismatches<O: Verb, R>(table: &[Option<R>], elsewhere: &[&str]) -> Vec<String> {
    let specs = O::SPECS;
    let mut out = Vec::new();
    if table.len() != specs.len() {
        out.push(format!(
            "the table has {} rows, the register {}",
            table.len(),
            specs.len()
        ));
    }
    for (spec, run) in specs.iter().zip(table) {
        let want = spec.runs && !elsewhere.contains(&spec.name);
        if run.is_some() != want {
            out.push(format!(
                "{}: runs here {want}, table has a function {}",
                spec.name,
                run.is_some()
            ));
        }
    }
    out
}
