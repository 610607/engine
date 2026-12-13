//! 把文字表编进库里。引擎自己只有 `locales/<语言>/core.json`（存档读不出来这类报错）；
//! 游戏的文字表由游戏交：环境变量 `ENGINE_LOCALES_DIR` 指到游戏的 `locales/` 目录，
//! 目录下的 `bundle.json` 写每种语言要编进去的文件（`{"zh-CN": ["content.json", …]}`）。
//! 游戏一般在自己的 `.cargo/config.toml` 的 `[env]` 里设（`relative = true`）。
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::{env, fs};

/// 默认语言，排第一（和 `l10n::DEFAULT` 一样）。
const DEFAULT: &str = "zh-CN";

fn main() {
    // 没开文字包就不编文字表。
    if env::var_os("CARGO_FEATURE_TEXT").is_none() {
        return;
    }
    let here = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let mut files: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();

    let own = here.join("locales");
    println!("cargo:rerun-if-changed={}", own.display());
    for dir in fs::read_dir(&own).expect("locales/") {
        let dir = dir.unwrap().path();
        let core = dir.join("core.json");
        if core.is_file() {
            let lang = dir.file_name().unwrap().to_string_lossy().into_owned();
            files.entry(lang).or_default().push(core);
        }
    }

    println!("cargo:rerun-if-env-changed=ENGINE_LOCALES_DIR");
    if let Some(game) = env::var_os("ENGINE_LOCALES_DIR").filter(|d| !d.is_empty()) {
        let game = PathBuf::from(game);
        let manifest = game.join("bundle.json");
        println!("cargo:rerun-if-changed={}", manifest.display());
        let text = fs::read_to_string(&manifest)
            .unwrap_or_else(|e| panic!("ENGINE_LOCALES_DIR: {}: {e}", manifest.display()));
        let bundle: BTreeMap<String, Vec<String>> =
            serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", manifest.display()));
        for (lang, names) in bundle {
            for name in names {
                let f = game.join(&lang).join(&name);
                assert!(f.is_file(), "{}: 没有 {}", manifest.display(), f.display());
                println!("cargo:rerun-if-changed={}", f.display());
                files.entry(lang.clone()).or_default().push(f);
            }
        }
    }

    let mut out = String::from("const BUNDLED: &[(&str, &[&str])] = &[\n");
    let mut row = |lang: &str, list: &[PathBuf]| {
        writeln!(out, "    ({lang:?}, &[").unwrap();
        for f in list {
            writeln!(out, "        include_str!({:?}),", f.display().to_string()).unwrap();
        }
        out.push_str("    ]),\n");
    };
    if let Some(list) = files.get(DEFAULT) {
        row(DEFAULT, list);
    }
    for (lang, list) in files.iter().filter(|(l, _)| l.as_str() != DEFAULT) {
        row(lang, list);
    }
    out.push_str("];\n");
    let dest = Path::new(&env::var("OUT_DIR").unwrap()).join("bundled.rs");
    fs::write(dest, out).unwrap();
}
