# projectmem - ai-rpg-engine

_Last updated: 2026-12-26_

## Project purpose
AI 優先（AI-first）的 2D RPG 製作引擎與 MCP Server，以 Rust 撰寫。

## Recent issues
- No issues logged yet.

## Decisions
- No decisions logged yet.

## Notes
- 📝 docs: 新增 AI 優先 RPG 引擎規格書 v0.2
- ✨ feat(schema): 新增 rpg-schema 資料層與範例專案
- ✨ feat(core): 新增 rpg-core 執行期邏輯
- ✨ feat(player): 新增 macroquad 播放器與內建像素圖
- ✨ feat(mcp): 新增 rpg-mcp MCP Server
- 📝 docs: README 加上 Windows 安裝、MCP 設定與截圖；規格書對齊 v0.1 實作
- 📝 docs: README 改寫取得執行檔的方式
- Merge: 🐛 fix(player): 穿過門後按住方向鍵會立刻踩回對面的門
- Merge: README 改成英文版，繁體中文版移到 README.zh-TW.md

## Key files
- `Cargo.lock`
- `README.md`
- `SPEC.md`
- `crates/rpg-mcp/src/main.rs`
- `crates/rpg-core/Cargo.toml`
- `crates/rpg-player/Cargo.toml`
- `crates/rpg-core/src/lib.rs`
- `crates/rpg-player/src/main.rs`
- `crates/rpg-mcp/Cargo.toml`
- `crates/rpg-schema/src/compile.rs`
- `crates/rpg-schema/tests/validate.rs`
- `crates/rpg-schema/src/model.rs`
- `crates/rpg-schema/template/quests.json`
- `crates/rpg-schema/Cargo.toml`
- `crates/rpg-schema/src/table.rs`
- `crates/rpg-schema/template/maps/village_01.json`
- `crates/rpg-schema/template/dialogues.json`
- `crates/rpg-schema/template/project.json`
- `crates/rpg-schema/template/data/enemies.json`
- `crates/rpg-schema/src/lib.rs`

## Open questions
- None logged yet.
