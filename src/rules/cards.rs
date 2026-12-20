//! 卡牌集合：按字段筛选、排序、分组的只读查询，和引用树（手牌、牌堆）的整体编辑。
//!
//! 不认识任何一个游戏：游戏给一张字段表（[`Schema`]，每个字段是单值、数还是列表）和一批行
//! （[`Rows`]，键是卡的地址，值是这张卡各字段的值）。这里不存局面、不画东西。
//!
//! - 查询 [`Schema::query`]：一份 [`Spec`]（筛选、范围、分组、排序，或一棵写明成员的引用树）读成
//!   一棵带键的树。字段不在表里、层数或工作量超限就拒绝。
//! - 编辑 [`Schema::edit`]：引用树由调用方拿着，这里只返回校验过的新树；任何失败都不动旧树。
//!   单张移动、整批移动、两张并成一堆、整批装成一堆，抽走以后只剩一张的堆退回单牌。
//! - 比较 [`compare`]：两条记录按字段比大小，每个字段说明越大越好还是越小越好。
//!
//! 数一律按十进制原样比（[`Decimal`]），不转浮点：同样的输入在哪里跑都得同一个结果。
use serde::Deserialize;
use serde_json::{json, Value};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Spec {
    filters: Vec<Filter>,
    scope: Option<Vec<String>>,
    groups: Vec<String>,
    sort: String,
    desc: bool,
    entries: Option<Vec<Entry>>,
    name: String,
}
#[derive(Deserialize)]
#[serde(untagged)]
enum Entry {
    Ref(String),
    Pile(Spec),
}
#[derive(Deserialize)]
struct Filter {
    field: String,
    op: String,
    value: Value,
}

#[derive(Clone, Copy)]
pub enum Kind {
    Scalar,
    Number,
    List,
}
pub struct Schema<'a>(pub &'a [(&'a str, Kind)]);
impl Schema<'_> {
    pub fn names(&self) -> Vec<&str> {
        self.0.iter().map(|f| f.0).collect()
    }
    fn contains(&self, field: &str) -> bool {
        self.0.iter().any(|f| f.0 == field)
    }
    pub fn query(&self, rows: &Rows, s: &Spec) -> Result<Value, InvalidSpec> {
        self.query_refs(rows, s, &BTreeSet::new())
    }
    /// 额外的地址只在写明成员的引用里有效，不参加筛选、分面和计数。
    pub fn query_refs(
        &self,
        rows: &Rows,
        s: &Spec,
        refs: &BTreeSet<String>,
    ) -> Result<Value, InvalidSpec> {
        resolve(self, rows, s, refs, 0, &mut 100_000).map_err(|_| InvalidSpec)
    }
    pub fn edit(&self, rows: &Rows, req: Value) -> Value {
        self.edit_refs(rows, req, &BTreeSet::new())
    }
    pub fn edit_refs(&self, rows: &Rows, req: Value, refs: &BTreeSet<String>) -> Value {
        let Ok(plan) = serde_json::from_value::<HandMove>(req) else {
            return json!({"ok":false,"err":"invalid"});
        };
        plan.apply(self, rows, refs)
            .unwrap_or_else(|err| json!({"ok":false,"err":err}))
    }
    pub fn facets(&self, rows: &Rows) -> Value {
        let mut result = json!({});
        for &(field, kind) in self.0 {
            let mut values = BTreeMap::new();
            for row in rows.values() {
                let v = &row[field];
                for item in v
                    .as_array()
                    .map(Vec::as_slice)
                    .unwrap_or(std::slice::from_ref(v))
                {
                    if !item.is_null() {
                        values.insert(item.to_string(), item);
                    }
                }
            }
            let mut list: Vec<_> = values.into_values().collect();
            let numeric = matches!(kind, Kind::Number);
            if numeric {
                list.sort_by(|a, b| num_cmp(a, b).unwrap_or(Ordering::Equal));
            }
            let ops = if matches!(kind, Kind::List) {
                vec!["has"]
            } else if numeric {
                vec!["eq", "min", "max"]
            } else {
                vec!["eq"]
            };
            result[field] = json!({"values":list,"ops":ops});
        }
        result
    }
}

#[derive(Debug)]
pub struct InvalidSpec;

pub enum Preference {
    Higher,
    Lower,
}
pub fn compare(a: &Value, b: &Value, fields: &[(&str, Preference)]) -> Value {
    let mut scores = json!({});
    for (name, order) in fields {
        if let Some(ord) = num_cmp(&a[*name], &b[*name]) {
            let ord = match order {
                Preference::Higher => ord,
                Preference::Lower => ord.reverse(),
            };
            scores[*name] = json!(match ord {
                Ordering::Greater => 1,
                Ordering::Less => -1,
                Ordering::Equal => 0,
            });
        }
    }
    scores
}
pub type Rows = BTreeMap<String, Value>;

/// 十进制数，原样比大小。值 = 0.`digits` × 10^`point`，`digits` 头尾都没有零；零是空串。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decimal {
    neg: bool,
    point: i64,
    digits: Vec<u8>,
}
impl Decimal {
    /// 读一个 JSON 数的十进制写法（整数、小数、带指数的都认）。
    pub fn parse(text: &str) -> Option<Self> {
        let (neg, body) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text),
        };
        let (mantissa, exp) = match body.split_once(['e', 'E']) {
            Some((m, e)) => (m, e.parse::<i64>().ok()?),
            None => (body, 0),
        };
        let (int, frac) = mantissa.split_once('.').unwrap_or((mantissa, ""));
        if int.is_empty() || !int.bytes().chain(frac.bytes()).all(|c| c.is_ascii_digit()) {
            return None;
        }
        let mut digits: Vec<u8> = int.bytes().chain(frac.bytes()).collect();
        let mut point = (int.len() as i64).checked_add(exp)?;
        let lead = digits.iter().take_while(|&&c| c == b'0').count();
        digits.drain(..lead);
        point -= lead as i64;
        while digits.last() == Some(&b'0') {
            digits.pop();
        }
        if digits.is_empty() {
            return Some(Decimal {
                neg: false,
                point: 0,
                digits,
            });
        }
        Some(Decimal { neg, point, digits })
    }
}
impl Ord for Decimal {
    fn cmp(&self, other: &Self) -> Ordering {
        let size = |d: &Decimal| (!d.digits.is_empty(), d.point);
        match (self.neg, other.neg) {
            (false, true) => Ordering::Greater,
            (true, false) => Ordering::Less,
            (neg, _) => {
                let ord = size(self)
                    .cmp(&size(other))
                    .then_with(|| self.digits.cmp(&other.digits));
                if neg {
                    ord.reverse()
                } else {
                    ord
                }
            }
        }
    }
}
impl PartialOrd for Decimal {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
/// 两个值都是数才比得出来。
fn num_cmp(a: &Value, b: &Value) -> Option<Ordering> {
    let read = |v: &Value| Decimal::parse(&v.as_number()?.to_string());
    Some(read(a)?.cmp(&read(b)?))
}
fn matches(v: &Value, f: &Filter) -> bool {
    let x = &v[&f.field];
    match f.op.as_str() {
        "eq" => x == &f.value || num_cmp(x, &f.value) == Some(Ordering::Equal),
        "in" => f
            .value
            .as_array()
            .is_some_and(|choices| match x.as_array() {
                Some(list) => list.iter().any(|v| choices.contains(v)),
                None => choices.contains(x),
            }),
        "has" => x
            .as_array()
            .is_some_and(|a| a.contains(&f.value) || (a.is_empty() && f.value.is_null())),
        "min" => num_cmp(x, &f.value).is_some_and(Ordering::is_ge),
        "max" => num_cmp(x, &f.value).is_some_and(Ordering::is_le),
        _ => false,
    }
}
fn group(
    rows: &Rows,
    keys: &[String],
    groups: &[String],
    budget: &mut usize,
) -> Result<Vec<Value>, ()> {
    let Some((field, rest)) = groups.split_first() else {
        return Ok(vec![]);
    };
    let mut by = BTreeMap::<String, (Value, Vec<String>)>::new();
    for k in keys {
        let x = &rows[k][field];
        let values = match x.as_array() {
            Some(a) if a.is_empty() => std::slice::from_ref(&Value::Null),
            Some(a) => a.as_slice(),
            None => std::slice::from_ref(x),
        };
        for value in values {
            *budget = budget.checked_sub(1).ok_or(())?;
            by.entry(value.to_string())
                .or_insert_with(|| (value.clone(), vec![]))
                .1
                .push(k.clone());
        }
    }
    by.into_values()
        .map(|(value, list)| {
            let children = group(rows, &list, rest, budget)?;
            Ok(json!({"field":field,"value":value,"keys":list,"children":children}))
        })
        .collect()
}
fn resolve(
    schema: &Schema,
    rows: &Rows,
    s: &Spec,
    refs: &BTreeSet<String>,
    depth: usize,
    budget: &mut usize,
) -> Result<Value, ()> {
    if depth > 8
        || s.groups.len() > 5
        || s.filters.len() > 24
        || s.groups.iter().collect::<BTreeSet<_>>().len() != s.groups.len()
        || s.groups.iter().any(|x| !schema.contains(x.as_str()))
        || (!s.sort.is_empty() && !schema.contains(s.sort.as_str()))
        || s.filters.iter().any(|f| {
            !schema.contains(f.field.as_str())
                || !["eq", "has", "min", "max", "in"].contains(&f.op.as_str())
        })
    {
        return Err(());
    }
    let mut children = vec![];
    let mut keys = vec![];
    if let Some(entries) = &s.entries {
        if s.scope.is_some() || !s.groups.is_empty() || !s.filters.is_empty() || !s.sort.is_empty()
        {
            return Err(());
        }
        let mut seen = BTreeSet::new();
        for (index, entry) in entries.iter().enumerate() {
            let mut node = match entry {
                Entry::Ref(k) if rows.contains_key(k) || refs.contains(k) => {
                    json!({"card":k,"keys":[k]})
                }
                Entry::Ref(_) => continue,
                Entry::Pile(sub) => resolve(schema, rows, sub, refs, depth + 1, budget)?,
            };
            node["index"] = json!(index);
            for key in node["keys"].as_array().unwrap() {
                let k = key.as_str().unwrap();
                if seen.insert(k.to_owned()) {
                    keys.push(k.to_owned())
                }
            }
            children.push(node);
        }
    } else {
        if let Some(scope) = &s.scope {
            *budget = budget.checked_sub(scope.len()).ok_or(())?;
            let mut seen = BTreeSet::new();
            for k in scope {
                if seen.insert(k)
                    && rows
                        .get(k)
                        .is_some_and(|v| s.filters.iter().all(|f| matches(v, f)))
                {
                    keys.push(k.clone());
                }
            }
        } else {
            *budget = budget.checked_sub(rows.len()).ok_or(())?;
            keys.extend(
                rows.iter()
                    .filter(|(_, v)| s.filters.iter().all(|f| matches(v, f)))
                    .map(|(k, _)| k.clone()),
            );
        }
        if !s.sort.is_empty() {
            keys.sort_by(|a, b| {
                let x = &rows[a][&s.sort];
                let y = &rows[b][&s.sort];
                if x.is_null() || y.is_null() {
                    return x.is_null().cmp(&y.is_null());
                }
                let ord = num_cmp(x, y).unwrap_or_else(|| x.to_string().cmp(&y.to_string()));
                if s.desc {
                    ord.reverse()
                } else {
                    ord
                }
            });
        }
        children = group(rows, &keys, &s.groups, budget)?;
    }
    Ok(json!({"name":s.name,"keys":keys,"children":children}))
}
// 手牌由调用方持有。只返回校验后的新树，任何失败都不改变旧树或游戏局面。
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HandMove {
    hand: Value,
    from: Option<Vec<usize>>,
    entry: Option<Value>,
    to: Option<Vec<usize>>,
    at: Option<usize>,
    pair: Option<String>,
    #[serde(default)]
    compact: bool,
    #[serde(default)]
    batch: Vec<Pick>,
    bundle: Option<String>,
}
fn children<'a>(mut value: &'a mut Value, path: &[usize]) -> Option<&'a mut Vec<Value>> {
    for &i in path {
        value = value.get_mut("entries")?.get_mut(i)?;
    }
    value.get_mut("entries")?.as_array_mut()
}
impl HandMove {
    fn apply(
        mut self,
        schema: &Schema,
        rows: &Rows,
        refs: &BTreeSet<String>,
    ) -> Result<Value, &'static str> {
        if !self.batch.is_empty() {
            return batch_edit(rows, refs, schema, self);
        }
        let mut dst = self.to;
        let entry = if let Some(src) = self.from {
            let (&index, parent) = src.split_last().ok_or("source")?;
            let list = children(&mut self.hand, parent).ok_or("source")?;
            if self.entry.is_some() || index >= list.len() {
                return Err("source");
            }
            if let Some(path) = dst.as_mut() {
                if path.starts_with(&src) {
                    return Err("cycle");
                }
                if path == parent {
                    if let Some(at) = self.at.as_mut() {
                        if *at > index {
                            *at -= 1
                        }
                    }
                } else if path.starts_with(parent) && path[parent.len()] > index {
                    path[parent.len()] -= 1;
                }
            }
            let moved = list.remove(index);
            // 抽走倒数第二张时，原堆在同一位置退回单牌。命名集合默认不折叠。
            if self.compact && list.len() == 1 && dst.as_deref() != Some(parent) {
                if let Some((&i, outer)) = parent.split_last() {
                    let last = list[0].clone();
                    let siblings = children(&mut self.hand, outer).ok_or("source")?;
                    if !siblings.contains(&last) {
                        siblings[i] = last;
                    }
                }
            }
            moved
        } else {
            if dst.is_none() {
                return Err("source");
            }
            self.entry.ok_or("source")?
        };
        let mut inserted = None;
        if let Some(ref path) = dst {
            let target = children(&mut self.hand, path).ok_or("target")?;
            if target.contains(&entry) {
                return Err("duplicate");
            }
            let at = self.at.unwrap_or(target.len());
            if at > target.len() {
                return Err("target");
            }
            if entry
                .as_str()
                .is_some_and(|k| !rows.contains_key(k) && !refs.contains(k))
            {
                return Err("source");
            }
            if let Some(name) = self.pair {
                let card = target
                    .get_mut(at)
                    .filter(|v| v.is_string())
                    .ok_or("target")?;
                *card = json!({"name":name,"entries":[card,entry]});
            } else {
                target.insert(at, entry);
            }
            inserted = Some(at);
        }
        let spec: Spec = serde_json::from_value(self.hand.clone()).map_err(|_| "invalid")?;
        let tree = schema.query_refs(rows, &spec, refs).map_err(|_| "limit")?;
        Ok(json!({"ok":true,"hand":self.hand,"tree":tree,"to":dst,"at":inserted}))
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pick {
    entry: Value,
    from: Option<Vec<usize>>,
}

// 路径都指原来那棵树。先在旁边搭好新树，失败（包括路径过期）不会留下搬到一半的结果。
fn batch_edit(
    rows: &Rows,
    refs: &BTreeSet<String>,
    schema: &Schema,
    mut op: HandMove,
) -> Result<Value, &'static str> {
    if op.batch.is_empty() || op.batch.len() > 512 || op.from.is_some() || op.entry.is_some() {
        return Err("source");
    }
    let mut paths = BTreeSet::new();
    let mut entries = Vec::new();
    for pick in op.batch {
        if let Some(path) = pick.from {
            let (&i, parent) = path.split_last().ok_or("source")?;
            if children(&mut op.hand, parent).and_then(|a| a.get(i)) != Some(&pick.entry)
                || !paths.insert(path)
            {
                return Err("source");
            }
        } else if op.to.is_none() {
            return Err("source");
        }
        if pick
            .entry
            .as_str()
            .is_some_and(|k| !rows.contains_key(k) && !refs.contains(k))
        {
            return Err("source");
        }
        entries.push(pick.entry);
    }
    let mut affected = BTreeSet::new();
    for path in paths.iter().rev() {
        if paths
            .iter()
            .any(|p| p.len() < path.len() && path.starts_with(p))
        {
            return Err("cycle");
        }
        let (&i, parent) = path.split_last().unwrap();
        if let Some(dst) = op.to.as_mut() {
            if dst.starts_with(path) {
                return Err("cycle");
            }
            if dst == parent {
                if let Some(at) = op.at.as_mut() {
                    if op.pair.is_some() && *at == i {
                        return Err("cycle");
                    }
                    if *at > i {
                        *at -= 1
                    }
                }
            } else if dst.starts_with(parent) && dst[parent.len()] > i {
                dst[parent.len()] -= 1
            }
        }
        children(&mut op.hand, parent).ok_or("source")?.remove(i);
        for depth in 1..=parent.len() {
            affected.insert(parent[..depth].to_vec());
        }
    }
    // 选中的路径指原来的手牌：抽走以后把每个祖先的下标挪一次，再补上下面插进去的那一段。
    let inserted = if op.pair.is_some() {
        0
    } else if op.bundle.is_some() {
        1
    } else {
        entries.len()
    };
    let mut at = 0;
    if let Some(dst) = &op.to {
        let list = children(&mut op.hand, dst).ok_or("target")?;
        at = op.at.unwrap_or(list.len());
        if at > list.len() {
            return Err("target");
        }
        if let Some(name) = op.pair {
            let other = list.get(at).filter(|v| v.is_string()).ok_or("target")?;
            if entries.contains(other) {
                return Err("duplicate");
            }
            entries.insert(0, other.clone());
            list[at] = json!({"name":name,"entries":entries});
        } else if let Some(name) = op.bundle {
            list.insert(at, json!({"name":name,"entries":entries}));
        } else {
            for (j, value) in entries.into_iter().enumerate() {
                if list.contains(&value) {
                    return Err("duplicate");
                }
                list.insert(at + j, value);
            }
        }
    }
    // 只收拢动过的分支，别的只剩一张的集合不碰。
    for original in affected.iter().rev() {
        let mut path = original.clone();
        for (j, idx) in path.iter_mut().enumerate() {
            *idx -= paths
                .iter()
                .filter(|p| p.len() == j + 1 && p[..j] == original[..j] && p[j] < original[j])
                .count();
        }
        if let Some(dst) = &op.to {
            if dst.starts_with(&path) {
                continue;
            }
            if path.starts_with(dst) && path[dst.len()] >= at {
                path[dst.len()] += inserted;
            }
        }
        let (&i, parent) = path.split_last().unwrap();
        if let Some(list) = children(&mut op.hand, parent) {
            if let Some(kids) = list.get(i).and_then(|v| v["entries"].as_array()) {
                if kids.is_empty() {
                    list.remove(i);
                    if let Some(dst) = op.to.as_mut() {
                        if dst == parent && at > i {
                            at -= 1
                        } else if dst.len() > parent.len()
                            && dst.starts_with(parent)
                            && dst[parent.len()] > i
                        {
                            dst[parent.len()] -= 1
                        }
                    }
                } else if kids.len() == 1 && !list.contains(&kids[0]) {
                    list[i] = kids[0].clone()
                }
            }
        }
    }
    let spec: Spec = serde_json::from_value(op.hand.clone()).map_err(|_| "invalid")?;
    let tree = schema.query_refs(rows, &spec, refs).map_err(|_| "limit")?;
    Ok(json!({"ok":true,"hand":op.hand,"tree":tree,"to":op.to,"at":at}))
}
