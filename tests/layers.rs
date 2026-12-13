//! 分层：本地化 → 引擎 → 数据的通用部分 → 规则，每层只用排在前面的层。
use std::fs;
use std::path::Path;

/// 每层的目录，和它不许提到的模块。
const LAYERS: &[(&str, &[&str])] = &[
    ("src/l10n", &["kernel", "data", "rules"]),
    ("src/kernel", &["l10n", "t", "data", "rules"]),
    ("src/data", &["rules"]),
    ("src/rules", &[]),
];

fn walk(dir: &Path, out: &mut Vec<(String, String)>) {
    for e in fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            walk(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push((p.display().to_string(), fs::read_to_string(&p).unwrap()));
        }
    }
}

#[test]
fn layers_only_look_up() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut bad = Vec::new();
    for (dir, banned) in LAYERS {
        let mut files = Vec::new();
        walk(&root.join(dir), &mut files);
        assert!(!files.is_empty(), "{dir} 是空的");
        for (path, text) in files {
            for (n, line) in text.lines().enumerate() {
                if line.trim_start().starts_with("//") {
                    continue;
                }
                for m in *banned {
                    if line.contains(&format!("crate::{m}::"))
                        || line.contains(&format!("crate::{m};"))
                    {
                        bad.push(format!("{path}:{}: {}", n + 1, line.trim()));
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "下层用了上层：\n{}", bad.join("\n"));
}

/// 引擎不用浮点：同样的输入在哪里跑都得同一个结果。
#[test]
fn no_floats() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    walk(&root.join("src"), &mut files);
    let mut bad = Vec::new();
    for (path, text) in files {
        for (n, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap();
            if ["f32", "f64"].iter().any(|f| {
                code.split(|c: char| !c.is_alphanumeric() && c != '_')
                    .any(|w| w == *f)
            }) {
                bad.push(format!("{path}:{}: {}", n + 1, line.trim()));
            }
        }
    }
    assert!(bad.is_empty(), "用了浮点：\n{}", bad.join("\n"));
}
