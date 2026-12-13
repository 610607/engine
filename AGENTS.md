# 引擎仓库约定

给所有在这个仓库里干活的代理看（`CLAUDE.md` 只是指到这里）。这是**公开仓库**。

## 这里放什么

- 只放不认识任何一个游戏的东西：`l10n`、`kernel`、`data::grammar`、`rules`。不写任何游戏的内容 id、资源、属性、标签名；游戏要的东西给一个 trait 让游戏实现。
- 每层只用排在前面的层（本地化 → 引擎 → 数据的通用部分 → 规则），不用浮点。`tests/layers.rs` 会拦。
- 玩家看得到的文字不写在代码里：引擎自己的放 `locales/<语言>/core.json`，游戏的由游戏交（见 README）。
- 买来的素材、图片、游戏内容不进这个仓库。

## 怎么改

- 活开 issue，在自己的分支上做，开合并请求，不直接推 `main`。检查绿了由 grokbot 或 Claude Code 合：`gh api -X PUT repos/610607/engine/pulls/<号>/merge -f merge_method=squash`。
- 这里全是固定区：新零件带测试（`tests/rules_parts.rs` 放规则零件的性质测试），并且在一个不是提需求的那个游戏的小测试里用一次（`tests/minigame.rs` 这类），证明它不认识那个游戏。
- 游戏按版本（git tag）用引擎。改了对外的接口或算出来的结果，合并后打新版本号，并在合并请求里写明游戏那边要跟着改什么。结果变了的（随机、取整、顺序）要写清楚，用它的游戏靠逐字节对照认变化。
- 提交说明和文档用中文，说清做了什么、为什么。
- 开合并请求前跑 `cargo fmt --check`、`cargo test --profile fast` 和 `cargo test --profile fast --no-default-features`（只编核心），结果贴进合并请求。
- 引擎按包编（`Cargo.toml` 的 `[features]`，说明在 README）：新零件只用核心就能写的放核心，否则放进它依赖的包，包之间能不依赖就不依赖。

## 用它的游戏

- `610607/dungeon-tower`：tower（核心写回 Rust 以后用这里）。
- `610607/idle-prototype`：老仓库，留作备份，里面有一份拆出来之前的通用层，不再改。
