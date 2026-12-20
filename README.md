# engine

不认识任何一个游戏的引擎，Rust 写的，全整数、带种子的随机，同样的输入在哪里跑结果都一样。

| 层 | 模块 | 里面是什么 |
|---|---|---|
| 本地化 | `l10n` | 文字表、`t!` |
| 引擎 | `kernel` | 随机、时钟、存档信封、哈希、实体表和容器、定点倍率、大数、状态图 |
| 数据（通用部分） | `data::grammar` | 句式的格式：条件式、事件、动词登记表、阵营 |
| 规则 | `rules` | 事件总线、连锁和响应、读条件、执行动词、数量写法、标签袋、档位、定时和读秒、回合、空间 |

## 游戏怎么用

按提交号依赖，只要核心就关掉默认的包，再点名要的：

```toml
[dependencies]
engine = { git = "https://github.com/610607/engine", rev = "<提交号>", default-features = false, features = ["turns"] }
```

| 包 | 里面是什么 |
|---|---|
| （核心，总是编） | 随机、比例、大数、列、标签袋、档位、连锁、次数账、定时、条件式和数量、事件分发、反应表的读法、阵营 |
| `text` | 文字表（`l10n`、`t!`） |
| `store` | 实体表和容器、存档信封、离散事件时钟 |
| `sentence` | 句式的壳、动词登记表、读写足迹 |
| `space` | 方格、找路、视线、形状、站位、占地、移动（带上 `store`） |
| `actor` | 角色：见闻、承诺和优先表、看见 / 碰面 / 挑事、睡下醒来 |
| `turns` | 回合骨架、点数、响应栈 |

什么都不写是全开。

游戏给出自己的词汇（实现 `data::grammar::Vocab`、`Kind`、`Verb`），`tests/minigame.rs` 是一个完整的小例子。

文字表（`text` 包）由游戏交：在游戏仓库的 `.cargo/config.toml` 里写

```toml
[env]
ENGINE_LOCALES_DIR = { value = "locales", relative = true }
```

目录下放 `bundle.json`，列每种语言要编进去的文件：

```json
{ "zh-CN": ["game.json"] }
```

引擎自己只带 `locales/<语言>/core.json`（存档读不出来这类报错，键是 `kernel::save::SaveError::key`）。同一个 key 写两遍会在启动时报错。

数值和标签谁先谁后：[docs/timing.md](docs/timing.md)。

## 检查

```
cargo fmt --check
cargo test --profile fast
cargo test --profile fast --no-default-features   # 只编核心
```

新零件放进哪个包：只要核心里的东西就能写的放核心，否则放它依赖的那个包；包之间能不依赖就不依赖。

历史是从 `610607/idle-prototype` 的 `engine/` 里带出来的（到 9cbe937 为止）。
