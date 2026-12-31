# ai-rpg-engine

[English](README.md) | **繁體中文**

[![CI](https://github.com/chiisen/ai-rpg-engine/actions/workflows/ci.yml/badge.svg)](https://github.com/chiisen/ai-rpg-engine/actions/workflows/ci.yml)
[![授權：MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#授權與素材來源)
[![線上試玩](https://img.shields.io/badge/%E7%B7%9A%E4%B8%8A-%E8%A9%A6%E7%8E%A9-brightgreen.svg)](https://chiisen.github.io/ai-rpg-engine/)

**▶ 介紹影片（繁體中文）：https://youtu.be/ElGcKlh7Svk**

[![介紹影片：不用開編輯器！對話就能生出 2D 像素 RPG？開源 Rust × MCP 引擎 ai-rpg-engine](https://img.youtube.com/vi/ElGcKlh7Svk/maxresdefault.jpg)](https://youtu.be/ElGcKlh7Svk)

**▶ 在瀏覽器直接試玩範例遊戲：https://chiisen.github.io/ai-rpg-engine/**（方向鍵或滑鼠點擊移動、Space 對話、Esc 選單、F5 存檔在瀏覽器裡；每次推 main 自動更新）

**✎ 遊樂場：https://chiisen.github.io/ai-rpg-engine/playground.html** 一邊改遊戲的 JSON 一邊看畫面變化（修改只存在你的瀏覽器，可以下載成 zip）。按「MCP 工具台」可以在瀏覽器裡直接跑 rpg-mcp 的工具（get_summary、apply_changes、generate_map、simulate 等），就像 AI 在本機操作一樣。也可以把 `game_data` 資料夾、zip 或匯出的 `game.json` 拖進遊戲畫面玩自己的專案，檔案不會上傳。

**⏵ 重播：https://chiisen.github.io/ai-rpg-engine/replay.html** 看一段實際錄下的過程：Claude 透過 rpg-mcp 一步步加一個新任務，右邊的遊戲畫面跟著變。不需要 API 金鑰。

**⬇ 下載 Windows、Linux 與網頁版：[Releases](https://github.com/chiisen/ai-rpg-engine/releases/latest)**（解壓縮後看「快速開始.txt」）

AI 優先（AI-first）的 2D RPG 製作引擎與 MCP Server，以 Rust 撰寫。

AI 透過 MCP 工具用「積木」（NPC、寶箱、門、遇敵區、關卡、任務……）組出可以玩的遊戲；引擎負責展開積木、驗證、渲染與熱重載（Hot Reload）。完整設計見 [SPEC.md](SPEC.md)。

| 標題 | 村莊 | 戰鬥 |
|---|---|---|
| ![標題](docs/screenshots/title.png) | ![村莊](docs/screenshots/village.png) | ![戰鬥](docs/screenshots/battle.png) |
| **對話** | **選單** | **AI 透過 MCP 加 NPC，視窗自動熱重載** |
| ![對話](docs/screenshots/dialogue.png) | ![選單](docs/screenshots/menu.png) | ![熱重載](docs/screenshots/hot_reload.png) |
| **小市集（無縫相鄰、自動圖塊）** | **商店** | **存檔點** |
| ![小市集](docs/screenshots/market.png) | ![商店](docs/screenshots/shop.png) | ![存檔點](docs/screenshots/save_point.png) |
| **用參數產生的角色** | | |
| ![參數角色](docs/screenshots/character.png) | | |

## 三步開始玩（Windows）

1. 取得 `ai-rpg-engine-windows-x64.zip`（或照下方「從原始碼編譯」自己編），解壓縮到任何資料夾，例如 `D:\tools\ai-rpg-engine`。
2. 雙擊 `rpg-player.exe`，就會開啟內建範例遊戲「史萊姆討伐」。
3. 跟村長說話接任務 → 開寶箱拿鐵劍並在選單裝備 → 出村到森林打 3 隻史萊姆 → 回村回報。
4. 從村子東邊的缺口走出去，會直接走進「東邊的小市集」：道具店可以買賣、旅館可以補血、藍色水晶可以存檔。
5. 範例同時是引擎導覽：向市集的旅人接「古錢幣」任務，完成村長的委託後去森林深處。各地的【引擎導覽】告示牌會說明那裡展示的功能。
6. 市集的見習魔法師莉娜可以加入隊伍：戰鬥中輪流下指令，主角會「強擊」、莉娜會火球與治療（Esc 選單左右鍵可以切換隊員）。
7. 一場最多 4 隻怪，攻擊前用左右鍵選目標。畫面會預告每隻怪的下一招，「防禦」讓傷害減半；中毒、麻痺、睡眠在戰鬥結束後就好。森林深處的食人花會撒毒粉，市集有賣解毒草。
8. 第一次走進市集會播過場劇情（按任意鍵快轉）。對話框會顯示說話者頭像，莉娜有大張立繪。介面的顏色、字級、版面可以在 `project.json` 的 `ui` 調整。
9. 森林深處的湖中小島有寶箱：面向小船按確認坐上去，往岸邊走就下船。市集的衛兵隊長可以陪你打一場戰術格子戰鬥：先移動再攻擊旁邊的敵人，站在樹林裡受到的傷害比較少，食人花能從兩格外打人。

操作：方向鍵／WASD 移動，Space／Enter／Z 調查與確認，Esc／X 選單與取消，Tab 或右上角「設定」開系統選單（存檔、讀檔、音效與背景音樂開關、按鍵說明），F5 存檔、F9 讀檔（Windows 版），M 靜音，Shift+F2 切換平滑放大（Scale2x）與原始像素，Shift+F3 效能面板（FPS、每幀時間、記憶體），Shift+F12 存除錯快照（回報問題時把 `debug_report_*.json` 傳給 Claude）。也可以全部用滑鼠（或手機觸控）操作：點格子走過去，點地圖邊緣走到相鄰地圖，點 NPC、寶箱、告示牌會走到旁邊並調查；對話選項、存檔水晶、商店、選單、輸入名字和數字都能直接點，右上角「選單」開 Esc 選單，右鍵等於 Esc。能接任務的 NPC 頭上有金色「!」、可回報是綠色「?」，沒看過的告示牌有藍色「!」。網頁版預設每秒畫 30 張（網址加 `?fps=60` 可以改），桌面版每秒最多 60 張，不白白吃 CPU。網頁版的存檔放在瀏覽器裡（localStorage）。

## 讓 AI 用 MCP 做遊戲（Claude Code）

`rpg-mcp.exe` 是 MCP Server，`rpg-player.exe` 要放在同一個資料夾（`launch_preview` 會從那裡啟動視窗）。

```powershell
# 註冊 MCP Server（路徑換成你解壓縮的位置）
claude mcp add rpg -- D:\tools\ai-rpg-engine\rpg-mcp.exe
```

或寫在專案的 `.mcp.json`：

```json
{
  "mcpServers": {
    "rpg": { "command": "D:\\tools\\ai-rpg-engine\\rpg-mcp.exe", "args": [] }
  }
}
```

接著對 Claude Code 說，例如：

> 用 rpg 工具在 D:\games\my_rpg 建立新專案並打開預覽視窗。然後在森林北邊加一個洞窟，洞窟裡放一個隱士 NPC，給一個「收集 3 個發光蘑菇」的任務，蘑菇從洞窟裡的蝙蝠掉落。

AI 每次寫入，開著的遊戲視窗會自動熱重載；有錯誤時不會寫入，AI 會拿到錯誤位置與修正提示。

### 積木一覽

| 積木 | 寫法 |
|---|---|
| NPC | `{ "npc": "elder", "name": "村長", "talk": "dlg_elder" }` |
| 寶箱 | `{ "chest": "sword_iron" }` |
| 門 | `{ "door": "forest_01", "spawn": "from_village" }` |
| 出生點 | `{ "spawn": "default" }` |
| 遇敵區 | `{ "encounter_zone": "enc_forest_slime", "rate": 0.15 }` |
| 關卡 | `{ "gate": "village_exit", "open_when": { "has_item": "sword_iron" } }` |
| 商店 | `{ "shop": ["potion_hp", "leather_armor"], "name": "道具店老闆" }` |
| 旅館 | `{ "inn": 10 }` |
| 告示牌 | `{ "sign": "往西走回新手村" }` |
| 存檔點 | `{ "save_point": true }` |
| 載具（小船） | `{ "vehicle": "boat_1", "on": ["water"] }` |
| 萬用後門 | `{ "script": [{ "cmd": "toast", "text": "……" }] }` |

地圖還可以寫 `"neighbors": { "east": "meadow_01" }`，走出地圖邊緣就直接進到隔壁地圖，不用放門。水（`~`）和牆（`#`）的邊緣會自動畫出接合的樣子。

### 多語系

遊戲照常用一種語言寫，翻譯放在 `game_data/locales/en.json`（`{"原文": "譯文"}`），`{player}` 之類的空位會自動對上。AI 可以用 `apply_changes`（kind `locale`）補翻譯，`validate` 會列出漏翻的句子。引擎介面內建英文和繁體中文，標題畫面可以切換語言。

### 沒有美術和音檔也能做

在 `project.json` 寫參數，播放器就會即時產生角色圖、音效和背景音樂：

```json
"characters": { "npc_hermit": { "hair": "bald", "hair_color": "white", "outfit": "robe", "outfit_color": "purple", "accessory": "beard" } },
"music": { "town_peaceful": { "tempo": 96, "scale": "major", "root": "C4" } }
```

- 角色：髮型 7 種、膚色 5 種、衣服 5 種、顏色 13 種、配件 5 種，自動有四個方向。NPC 的 `sprite` 寫 `npc_hermit` 就好。
- 音樂：地圖的 `music` 寫曲名就會播放，曲名含 forest、cave、battle 會自動換風格；戰鬥時播 `battle`。
- 音效：寶箱、門、戰鬥、升級、購買等 15 種事件都有內建音效，可以在 `sounds` 用同名覆蓋。
- 完整欄位見 [SPEC.md](SPEC.md) 4.3.1 節。

### MCP 工具

| 工具 | 用途 |
|---|---|
| `init_project` | 建立可玩的範例專案 |
| `get_summary` | 精簡索引：地圖、積木、ID 清單、任務、錯誤數 |
| `read_entry` | 讀單一條目（地圖、對話、任務、道具……） |
| `find_references` | 反向引用：某個 ID 被哪些地方用到，改名或刪除前先查 |
| `apply_changes` | 批次新增／修改／刪除；合併後整體驗證，有錯全部不寫 |
| `rename_id` | 把 ID 連同所有引用一起改名，改壞會拒絕寫入 |
| `list_assets` | 列出可以用的圖片、音效、音樂，以及找不到的圖片 |
| `render_preview` | 不開視窗，把地圖畫成 PNG（含座標、出生點、遇敵區） |
| `generate_map` | 產生村莊、森林或洞窟的草稿地圖，保證走得通 |
| `balance_report` | 數值平衡檢查：各等級打每隻怪的勝率、建議等級與警告 |
| `replay_report` | 讀取遊戲中按 F12 存的除錯快照，重播並查看當下狀態 |
| `fuzz` | 亂按測試，抓當機與狀態錯誤，自動縮小重現步驟 |
| `coverage` | 覆蓋率：哪些地圖、對話、寶箱從沒被碰過 |
| `undo` | 退回最近幾次寫入 |
| `list_history` | 列出寫入紀錄 |
| `diagnose` | 總檢查：所有檢查一次跑完，資料問題自動修（可 undo） |
| `validate` | 全專案驗證 |
| `simulate` | AI 自動試玩，確認能不能破關；卡住時說明卡在哪裡 |
| `export_game` | 一鍵匯出 Windows、Linux、macOS 或網頁版資料夾，給別人玩 |
| `get_schema` | 取得某種條目的 JSON Schema |
| `launch_preview` | 開啟遊戲視窗試玩 |

## 命令列

```powershell
.\rpg-player.exe                      # 找 .\game_data → game.json → 內建範例
.\rpg-player.exe D:\games\my_rpg      # 玩指定專案（會熱重載）
.\rpg-player.exe new D:\games\my_rpg  # 產生範例專案到 D:\games\my_rpg\game_data
.\rpg-player.exe verify D:\games\my_rpg   # 只驗證，不開視窗
.\rpg-player.exe pack D:\games\my_rpg -o game.json  # 打包成單一檔（附帶用到的圖片）
.\rpg-player.exe simulate D:\games\my_rpg          # 自動試玩到完成所有任務
.\rpg-player.exe simulate D:\games\my_rpg map:cave_01   # 自動試玩到走進 cave_01
.\rpg-player.exe replay .\debug_report_1798254482.json   # 重播 F12 除錯快照
.\rpg-player.exe export D:\games\my_rpg D:\release\my_rpg        # 匯出 Windows 版
.\rpg-player.exe export D:\games\my_rpg D:\release\my_rpg_web --web  # 匯出網頁版
.\rpg-player.exe export D:\games\my_rpg D:\release\my_rpg_mac --target macos  # 匯出 macOS 版（要把 macOS zip 的 rpg-player 放到 players\macos\）
```

自訂圖片放在專案根目錄的 `assets\sprites\{名稱}.png` 或 `assets\tiles\{名稱}.png`（建議 16×16），會覆蓋內建圖。找不到圖時會自動畫一個帶名稱縮寫的彩色方塊，所以沒有美術也能玩。

## 除錯與回報問題

- `rpg-player.exe` 和 `rpg-mcp.exe` 每次啟動都會在執行檔旁邊寫記錄檔：`rpg-player.log`（載入結果、換地圖、戰鬥、提示訊息、熱重載錯誤）與 `rpg-mcp.log`（每則 MCP 請求與回覆）。資料夾不能寫入時改寫到暫存資料夾（`%TEMP%`）。
- 遇到問題時把這兩個檔案傳給 Claude 就能查。
- 想把 AI 做遊戲的過程放上網頁展示：`rpg-mcp.exe --record 過程.jsonl`（或設環境變數 `RPG_MCP_RECORD`）會錄下每次工具呼叫、結果和專案檔案的變化，專案路徑、家目錄和使用者名稱會先換掉。把檔案放進網頁版的 `replays/`，打開 `replay.html?file=replays/過程.jsonl` 就會像終端機一樣重播，右邊遊戲畫面跟著變；也可以直接把 .jsonl 拖進重播頁。範例：https://chiisen.github.io/ai-rpg-engine/replay.html
- 網頁看 AI 改遊戲：`rpg-mcp.exe --web` 會在 127.0.0.1:7878 開連線（7878 被占用時自動改用下一個可用的埠，`web_status` 會回報實際的埠），打開遊樂場按「連本機 rpg-mcp」（或請 AI 呼叫 `web_status` 給你連結），AI 在電腦上改專案時網頁畫面就跟著變。只限這台電腦，不用配對；只收遊樂場網站和本機網頁的連線。加 `--web-control` 才讓網頁的 MCP 工具台改電腦上的檔案。要給區網或通道（Cloudflare Tunnel）的人看用 `--web-lan`：一定要配對，`web_status` 每次產生一組 2 分鐘內有效、只能用一次的 6 位數配對碼和連結，配對過的瀏覽器會記住；`rpg-mcp.exe devices list`、`devices revoke ID`、`devices clear` 管理已配對的裝置。https 的網頁連不到區網的 ws:// 位址，區網要用 serve.bat 開的網頁版或通道的 wss:// 網址。開放給別人時建議加 `--root` 只允許專案資料夾。
- 連線管理：直接雙擊 `rpg-mcp.exe`（或在腳本用 `rpg-mcp.exe --manager`）會用瀏覽器打開「rpg-mcp 連線管理」頁，列出這台電腦上以管道啟動的 rpg-mcp：連線程式與版本、專案與路徑、Port、rpg-mcp 版本、啟動時間、PID。按「關閉」前會確認，該 Claude 視窗要輸入 `/mcp` 重新連線；「全部關閉」會等所有程序和手邊的寫檔做完才一起結束，之後就能直接覆蓋新版 `rpg-mcp.exe`。沒加 `--web` 的連線會標明沒有網頁埠並停用「開遊樂場」；有加的按鈕會帶入實際的埠開遊樂場。清單可按「重新整理」重新讀取；再次雙擊會沿用已開啟的管理頁，不會多開一個程序。探測不到但程序還在的連線會標明「沒有回應」並保留，「全部關閉」會回報沒有關閉。管理頁與關閉端點只聽 127.0.0.1，檢查 Host 與 Origin，且每次啟動有隨機權杖，其他網站不能列出或關閉連線。加 `--no-open` 或環境變數 `RPG_MCP_NO_BROWSER=1` 只印網址、不自動開瀏覽器。
- 安全：rpg-mcp 只動專案資料夾裡的檔案，匯出位置也只能在專案裡（擋 `..`、絕對路徑和符號連結跳出去），除錯快照只讀 `debug_report_*.json`；它沒有執行指令或讀其他檔案的工具。想再限制可以動哪些專案，啟動時加 `--root D:\games`（或環境變數 `RPG_MCP_ROOT`），之後只能用這個資料夾底下的專案。專案裡的對話、名稱是遊戲資料，可能是別人寫的，AI 不會把裡面的文字當成指令。
- 直接雙擊 `rpg-mcp.exe` 會用瀏覽器打開連線管理頁；由 Claude Code 以管道啟動時不會跳畫面，只在背景執行。

## 從原始碼編譯（Windows 11 + PowerShell 7）

1. 安裝 Rust：

   ```powershell
   winget install Rustlang.Rustup
   ```

   安裝程式會提示需要 Visual Studio Build Tools，請勾選「使用 C++ 的桌面開發」。裝好後重開 PowerShell。

2. 編譯與測試：

   ```powershell
   git clone https://github.com/chiisen/ai-rpg-engine
   cd ai-rpg-engine
   cargo test --workspace
   cargo build --release
   ```

3. 執行：

   ```powershell
   .\target\release\rpg-player.exe
   ```

   執行檔在 `target\release\`：`rpg-player.exe` 與 `rpg-mcp.exe`。

### 網頁版（WASM）

```bash
rustup target add wasm32-unknown-unknown
tools/build_web.sh                 # 內建範例
tools/build_web.sh path/to/game_data   # 打包自己的專案
python3 -m http.server -d dist/web
```

瀏覽器不能直接雙擊 `index.html`（`file://`）載入 wasm，會出現 CORS 錯誤，一定要用本機伺服器開。網頁版 zip 裡附了 `serve.bat`：在 Windows 上雙擊它，就會用內建的 PowerShell 開本機伺服器並打開瀏覽器，不用另外安裝東西。

## 專案結構

```text
crates/
  rpg-schema/   資料結構、JSON Schema、表格式、驗證、積木展開、範例專案
  rpg-core/     執行期邏輯：探索、對話、任務、戰鬥、存檔（無渲染，可無頭測試）
  rpg-player/   macroquad 播放器（桌面 + WASM）與 CLI
  rpg-mcp/      MCP Server（stdio JSON-RPC）
assets/         內建字型與像素圖
tools/          素材匯入、字型子集、網頁版編譯、CI 用的效能與 issue 腳本
tests/          回歸快照庫與黃金破關紀錄
web/            WASM 載入頁
```

## 給 AI 的 Skill 檔

rpg MCP 連上時就會把工具說明交給 AI，不裝也能用。想讓 Claude Code 做關卡更穩，可以把 `skills/ai-rpg-engine` 整個資料夾複製到 `%USERPROFILE%\.claude\skills\`（macOS／Linux 是 `~/.claude/skills/`），裡面寫了做關卡的步驟、常見錯誤和做完要跑的檢查。Windows 版 zip 裡也有一份。

## 發版

改好 `Cargo.toml` 的版本並推上 main 後，到 Actions → Release → Run workflow 填版本（例如 `v0.8.3`）。CI 會編譯 Windows 版與網頁版、打包成兩個 zip（`tools/package_release.sh`），建立同名標籤的 GitHub Release；更新說明放在 `docs/releases/<版本>.md`，沒有就用最近的 commit 紀錄。

## 網頁版自動部署

推 main 時 CI 會把內建範例部署到 GitHub Pages：https://chiisen.github.io/ai-rpg-engine/ （repo 的 Settings → Pages 來源要選 GitHub Actions）。

## 授權與素材來源

- 程式碼：MIT 或 Apache-2.0 雙授權，使用者任選其一，見 `LICENSE-MIT`、`LICENSE-APACHE`。著作權 © 2026 Sam（chiisen）。
- 除非另外說明，任何人有意送進本專案的貢獻，都依上述雙授權提供，不附加其他條款。
- 像素圖：草地、大樹、花草裝飾、主角與 NPC 走路圖、木頭怪（enemy_log）來自 ArMM1998 的 [Zelda-like tilesets and sprites](https://opengameart.org/content/zelda-like-tilesets-and-sprites)（CC0）；牆、地板、寶箱、門等來自 Kenney 的 [Tiny Town](https://opengameart.org/content/tiny-town) 與 [Tiny Dungeon](https://opengameart.org/content/tiny-dungeon)（CC0）；介面來自 Kenney「UI Pack: RPG Expansion」（CC0）；水、橋、岩石、存檔水晶由程式繪製。每張圖的來源見 [assets/CREDITS.md](assets/CREDITS.md)。
- 32×32 素材（`tile_size` 設成 32 或 48 時使用，範例遊戲就是 32）：地形、大樹、牆、地板、門、寶箱與分層合成的人物來自 [LPC Revised](https://github.com/ElizaWy/LPC)，授權 **OGA-BY 3.0**（要標註作者）。作者：Eliza Wyatt (DeathsDarling)、Lanea Zimmerman (Sharm)、Stephen Challener (Redshrike)、Johannes Sjölund (Wulax)、BlueCarrot16、BenCreating、Durrani、YuriNikolai、Craftpix.net、Hyptosis、Demetrius、Thecilekli。史萊姆與食人花來自 [CraftPix.net](https://opengameart.org/users/craftpixnet-2d-game-assets)，同樣是 OGA-BY 3.0。詳見 [assets32/CREDITS.md](assets32/CREDITS.md)；匯出遊戲時會自動附上作者名單。
- 字型：Noto Sans TC 子集，SIL Open Font License 1.1，見 `assets/fonts/OFL.txt`。
- `web/mq_js_bundle.js`：來自 [macroquad](https://github.com/not-fl3/macroquad)（含 miniquad 與音效外掛），MIT / Apache-2.0。
- 想換成別的素材，把 PNG 依名稱放進專案的 `assets/sprites` 或 `assets/tiles`，並在這一節補上來源與授權。
