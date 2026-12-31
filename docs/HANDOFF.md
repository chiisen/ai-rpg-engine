# 接手說明（給接著開發的 AI 或人）

這份文件整理到 2026-12-31 為止的開發狀態、慣例與注意事項。先讀這份，再讀 `README.zh-TW.md`、`SPEC.md` 和 GitHub 上還開著的 issue。

## 專案現況

- 版本：Cargo.toml 是 **0.16.0**，最新 Release 是 v0.15.0；v0.16.0 待合併後觸發 release workflow 發版（包含 #92、#93 rpg-mcp 連線管理頁：雙擊 `rpg-mcp.exe` 看連線與 Port、單一或全部關閉、`--web` 自動換埠）。
- 網頁版試玩：https://chiisen.github.io/ai-rpg-engine/ （推 main 後 CI 自動部署到 GitHub Pages）
- 里程碑 4「v1.0 補齊競品功能」、里程碑 5「網頁 DEMO 與遠端 MCP」都做完了。
- 還開著的 issue：
  - #87 macOS 版：等正式發布再跟維護者討論；CI 的 macOS 檢查目前只限手動觸發，v0.15.0、v0.16.0 也不提供 macOS 包。
  - #79 網頁版自帶 API 金鑰（BYOK）：維護者決定**先不做**，而且有使用者安全疑慮，**動手前一定要先問維護者**。
  - #68、#69：未來參考，不用做。

## 架構

Rust workspace，四個 crate：

| crate | 內容 |
|---|---|
| `rpg-schema` | 專案資料模型、讀寫、驗證（validate／lint）、編譯成 CompiledGame、範例專案（`template/`）、Rhai 外掛 |
| `rpg-core` | 無畫面的遊戲引擎（Engine、戰鬥、存檔、模擬試玩 sim、亂按 fuzz、不變量 invariants、覆蓋率 coverage） |
| `rpg-player` | macroquad 播放器（桌面版與 wasm 網頁版），CLI：`new`、`verify`、`simulate`、`fuzz`、`golden`、`pack`、`export` 等 |
| `rpg-mcp` | 給 AI 用的 MCP 伺服器（25 個工具）；`lib` 裡的 `mem` 模組也編進網頁版的「MCP 工具台」 |

其他：

- `web/`：`index.html`（播放器頁，含 localStorage 存檔、`rpg_bridge` 外掛、更新率上限）、`playground.html`（遊樂場）、`replay.html`（終端機風格重播）、`rpg-files.js`、`mq_js_bundle.js`（macroquad 的 JS，改過一行修嚴格模式錯誤）。
- rpg-mcp 連線管理（issue #92）：`crates/rpg-mcp/src/manager.rs` 與 `manager_page.html`。以管道啟動的連線會登記到狀態資料夾（`RPG_MCP_STATE_DIR` 可隔離測試），標準輸入是主控台或加 `--manager` 會開管理頁（已開過就沿用既有頁面，管理頁本身也登記，讓全部關閉一起結束）；關閉是通知對方控制端點設旗標，等工具呼叫與寫檔做完自己返回 main，不依 PID 殺程序；探測不到但 PID 還活著的連線標明「沒有回應」並保留。
- `assets/`（16 格子內建圖）、`assets32/`（32 格子，LPC Revised，OGA-BY 3.0）：素材來源寫在各自的 `CREDITS.md`。**新素材只能用 CC0 或可再散布的授權，並把來源與授權記進 CREDITS。**
- 內建圖要同時加進三個清單：`rpg-player/src/assets.rs`、`rpg-schema/src/assets.rs`、`rpg-mcp/src/preview.rs`（有測試檢查一致）。
- `skills/ai-rpg-engine/SKILL.md`：給 AI 用 MCP 做遊戲的說明。

## 開發慣例

- 回覆、commit 訊息、文件一律用**繁體中文**，技術名詞附英文。
- Demo 階段**直接推 main，不開 PR**。每件事開 GitHub issue，commit 訊息寫 `Closes #N`。
- 推之前先 `git fetch` 再 rebase（維護者有時會直接推 main）。
- 高風險決定先問維護者，用是非題或選擇題。
- 不要用 ngrok 之類的通道把本機開到外網。

## 每次改完要跑的檢查

```
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy -p rpg-player --target wasm32-unknown-unknown -- -D warnings
cargo test --workspace
cargo build --release -p rpg-player
./target/release/rpg-player new /tmp/g
./target/release/rpg-player verify /tmp/g/game_data
./target/release/rpg-player simulate /tmp/g/game_data      # 要「試玩成功」、violations 0
./target/release/rpg-player fuzz /tmp/g/game_data --seconds 30
```

- `rpg-player golden` 會**重錄** `tests/golden/sample.json`，只有改了範例流程才需要跑，跑完看 git diff。
- 網頁版：`tools/build_web.sh` 編譯到 `dist/web`；`python3 tools/web_check.py <網頁資料夾>` 用無頭 Chromium 量每秒畫幾張（上限 30，超過就失敗），需要 `pip install playwright` 和 `python3 -m playwright install chromium`。
- 沒有顯示卡的環境（雲端、CI）要用軟體 WebGL：Chromium 參數 `--use-gl=angle --use-angle=swiftshader --enable-unsafe-swiftshader`，否則畫面全黑。
- CI（`.github/workflows/ci.yml`）會跑上面全部，加上效能與記憶體自動遊玩（只在程式有改時跑）、macOS 試跑（只有手動觸發 workflow_dispatch 時才跑）、部署 Pages；失敗會自動開 issue，恢復時自動關。

## 發版

1. 改 `Cargo.toml` 的版本，寫 `docs/releases/vX.Y.Z.md`。
2. 推 main，等 CI 綠。
3. 觸發 release workflow：
   `gh api -X POST repos/chiisen/ai-rpg-engine/actions/workflows/release.yml/dispatches -f ref=main -f 'inputs[version]=vX.Y.Z'`
   要 macOS 包再加 `-f 'inputs[macos]=true'`（預設不打包，GitHub 的 macOS 機器常排不到）。
4. 產出 Windows、Linux、網頁版三個 zip。

## 最近的設計決定（容易踩到的地方）

- **操作全部能用點的**（#85）：`App::mode_click` 把點擊換成游標移動加確定（`cycle_to`），所以重播和錄影照樣一致；不要直接改引擎的游標。對話、訊息、商店、選單、存檔欄位、輸入名字與數字都有點擊判定，畫面位置改了要一起改判定（共用 `choice_box`、`confirm_layout`、`number_box` 等函式）。
- 手機虛擬方向鍵已拿掉，觸控等同滑鼠。
- 點地圖外或地圖邊上、那邊接著相鄰地圖時，會走到邊上再走出去（`WalkTarget::plan_exit`）。
- 頭上記號：`Engine::head_mark`（任務可接金色 !、可回報綠色 ?、告示牌沒看過藍色 !；告示牌看過會把實例標成 used）。
- 更新率：網頁版在 `index.html` 節流 requestAnimationFrame 到每秒 30 張（`?fps=` 可改 10～120）；桌面版每秒最多 60 張（自動遊玩不限）。
- Rhai 外掛的欄位叫 `run`，因為 `call` 是 Rhai 保留字。
- rpg-mcp 安全：只能動 `--root` 底下的專案資料夾；網頁連本機 rpg-mcp 時，本機 127.0.0.1 檢查 Origin 與 Host 不用配對，區網要一次性配對碼並記住裝置。

## 可以接著做的方向（都還沒排）

- 手機實機測試（直式／橫式、點擊）。
- 其他想法先開 issue 跟維護者確認再做。
