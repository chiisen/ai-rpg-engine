# ai-rpg-engine 開發規則（Claude Code 會自動讀這份）

- 開工前先讀 `docs/HANDOFF.md`（目前狀態、架構、檢查指令、發版流程、容易踩到的地方）。
- 回覆、commit 訊息、文件一律用繁體中文，技術名詞附英文。
- Demo 階段直接推 main，不開 PR；每件事開 GitHub issue，commit 寫 `Closes #N`；推之前先 `git fetch` 再 rebase。
- 改完一定跑：`cargo fmt --all`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`，以及 HANDOFF 裡的 verify／simulate／fuzz。動到網頁版再跑 `tools/web_check.py`。
- 新素材只能用 CC0 或可再散布的授權，來源與授權寫進 `assets/CREDITS.md` 或 `assets32/CREDITS.md`。
- 高風險決定先問維護者（是非題或選擇題）。#79 自帶 API 金鑰有安全疑慮，動手前一定要問。
- `AGENTS.md` 與 `CLAUDE.md` 必須保持內容完全一致；修改其中一份時，須同步更新另一份。
