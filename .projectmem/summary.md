# projectmem - ai-rpg-engine

_Last updated: 2026-12-28_

## Project purpose
AI 優先（AI-first）的 2D RPG 製作引擎與 MCP Server，以 Rust 撰寫。

## Recent issues
- No issues logged yet.

## Decisions
- AGENTS.md 與 CLAUDE.md 必須保持內容一致；修改其中一份時須同步更新另一份。 [AGENTS.md, CLAUDE.md]

## Notes
- 📝 docs: README 加上 Windows 安裝、MCP 設定與截圖；規格書對齊 v0.1 實作
- 📝 docs: README 改寫取得執行檔的方式
- Merge: 🐛 fix(player): 穿過門後按住方向鍵會立刻踩回對面的門
- Merge: README 改成英文版，繁體中文版移到 README.zh-TW.md
- Merge: 敵人換成 CraftPix 的 32 格子素材：史萊姆與食人花（v0.8.1）
- Merge: 修正：夥伴倒下後逃走，戰鬥外 HP 仍是 0（亂按測試找到）
- Merge: 發版流程：手動觸發編譯、打包並建立 GitHub Release
- Merge: 網頁版圖片背景下載：先進遊戲，圖片到了再換上
- Merge: v0.8.8：版本號、README 與快速開始
- Merge: 加接手說明 docs/HANDOFF.md 與 CLAUDE.md，方便改用 Claude Code 接著開發

## Key files
- `Cargo.lock`
- `README.md`
- `SPEC.md`
- `crates/rpg-player/Cargo.toml`
- `crates/rpg-mcp/src/main.rs`
- `crates/rpg-core/src/lib.rs`
- `crates/rpg-mcp/Cargo.toml`
- `crates/rpg-player/src/main.rs`
- `crates/rpg-core/Cargo.toml`
- `CLAUDE.md`
- `crates/rpg-schema/template/project.json`
- `crates/rpg-schema/tests/validate.rs`
- `crates/rpg-schema/src/model.rs`
- `crates/rpg-schema/template/maps/forest_01.json`
- `crates/rpg-schema/src/project.rs`
- `crates/rpg-schema/template/quests.json`
- `Cargo.toml`
- `crates/rpg-schema/src/template.rs`
- `crates/rpg-schema/src/validate.rs`
- `crates/rpg-schema/template/dialogues.json`

## Open questions
- None logged yet.
