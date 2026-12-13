# engine

不认识任何一个游戏的引擎，Rust 写的，全整数、带种子的随机，同样的输入在哪里跑结果都一样。

| 层 | 模块 | 里面是什么 |
|---|---|---|
| 本地化 | `l10n` | 文字表、`t!` / `txt!`、存下来的文字 |
| 引擎 | `kernel` | 几何、随机、时钟、存档信封、哈希、实体表和容器、定点倍率 |
| 数据（通用部分） | `data::grammar` | 句式的格式：条件式、事件、动词登记表、阵营 |
| 规则 | `rules` | 事件总线、连锁和响应、读条件、执行动词、数量写法、标签袋、档位、定时和读秒、回合、空间 |

## 游戏怎么用

按版本依赖：

```toml
[dependencies]
engine = { git = "https://github.com/610607/engine", tag = "v0.2.0" }
```

游戏给出自己的词汇（实现 `data::grammar::Vocab`、`Kind`、`Verb`），`tests/minigame.rs` 是一个完整的小例子。

文字表由游戏交：在游戏仓库的 `.cargo/config.toml` 里写

```toml
[env]
ENGINE_LOCALES_DIR = { value = "locales", relative = true }
```

目录下放 `bundle.json`，列每种语言要编进去的文件：

```json
{ "zh-CN": ["game.json"] }
```

引擎自己只带 `locales/<语言>/core.json`（存档读不出来这类报错）。同一个 key 写两遍会在启动时报错。

数值和标签谁先谁后：[docs/timing.md](docs/timing.md)。

## 检查

```
cargo fmt --check
cargo test --profile fast
```

历史是从 `610607/idle-prototype` 的 `engine/` 里带出来的（到 9cbe937 为止）。
