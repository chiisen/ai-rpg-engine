# 專案規格書：AI 優先的 2D RPG 引擎與 MCP Server（Rust 版）

> 版本：v0.5（2026-12-26，對齊 v0.3 實作：自動試玩、一鍵匯出、參數產生角色圖、參數產生音效與音樂）
> 本文件給 AI Coding Agent（Claude Code、OpenCode、Codex、Cursor 等）與開發者閱讀。請依「第 10 節 開發階段」逐階段實作，每階段通過驗收再進下一階段。

---

## 1. 願景與設計原則

打造一個輕量、專為 AI 代理（AI Agent）設計的 2D RPG 製作引擎：AI 透過 MCP（Model Context Protocol）工具，用「積木（Block）」組出一款可以玩的遊戲；引擎負責展開積木、驗證、渲染、熱重載（Hot Reload）與跨平台打包。

設計原則：

1. **AI 優先，人類可讀性不是目標。** 格式以「AI 寫得準、驗證擋得住、Token 省」為唯一標準。
2. **積木優先，不寫底層事件。** AI 寫「寶箱」「NPC」「門」「任務」，引擎自動展開成事件、旗標（Flag）與圖片切換。AI 不需要自己管理「寶箱開過沒」這類狀態。
3. **全部用字串 ID 引用。** 一律用 `"potion_hp"` 這類 ID，不用數字編號。
4. **座標畫在地圖上。** 地圖用 ASCII 網格（Grid），位置用網格上的字母標示，AI 不需要計算第幾格。
5. **一個主體一個檔案。** 每張地圖連同它的積木放一個檔；修改時只動小檔案。
6. **選填就省略。** 所有選填欄位都有預設值，AI 只寫跟預設不同的部分。
7. **工具只回必要資訊。** 查詢回摘要，寫入只回「改了什麼」和「錯在哪、怎麼改」，不回整份檔案。
8. **驗證針對合併後的狀態。** 批次寫入時，先把所有變更合併，再整體驗證，避免「事件引用的對話還沒建立」這類寫入順序問題。
9. **不相容 RPG Maker MZ。** 不採用 MZ 的 JSON 格式。曾參考 RPG Reactor（MIT 授權）的功能構想，但不追求相容。

---

## 2. 技術棧與 Workspace 結構

### 2.1 Cargo Workspace

```text
ai-rpg-engine/
├── Cargo.toml                  # workspace 設定
├── crates/
│   ├── rpg-schema/             # 資料結構、JSON Schema、表格格式、驗證、積木展開、範例專案
│   ├── rpg-core/               # 執行期邏輯：遊戲狀態、指令執行、任務、戰鬥、存檔（無渲染、無 IO）
│   ├── rpg-player/             # macroquad 播放器（桌面 + WASM）與 CLI（verify、pack）
│   └── rpg-mcp/                # MCP Server（stdio）
├── assets/                     # 內建素材：字型、像素圖
├── tools/                      # 產生素材的腳本（像素圖、字型子集）
├── examples/slime_quest/       # 範例專案（由 rpg-schema 的範本產生）
└── web/index.html              # WASM 載入頁
```

### 2.2 相依規則

| Crate | 可用依賴 | 禁止依賴 | 原因 |
|---|---|---|---|
| rpg-schema | serde、serde_json、schemars | macroquad、tokio、任何 IO 執行期 | 要能編成 `wasm32-unknown-unknown` |
| rpg-core | rpg-schema、serde | macroquad、tokio | 遊戲邏輯要能無頭（Headless）測試 |
| rpg-player | rpg-core、macroquad、notify（僅桌面）、postcard | tokio | `notify` 用 `cfg(not(target_arch = "wasm32"))` 條件編譯 |
| rpg-mcp | rpg-schema、rmcp（或自寫 JSON-RPC）、tokio、serde_json | macroquad | Server 不需要圖形 |

- 把 `rpg-core` 從播放器拆出來，是為了讓「村長給任務 → 打史萊姆 → 回報」整條流程可以用 `cargo test` 驗證，不必開視窗。
- `schemars` 的版本必須與 `rmcp` 使用的版本一致（rmcp 有 re-export），否則 Schema 型別對不上。
- MCP 協定若 `rmcp` 版本 API 變動太大，可改為自行實作最小 JSON-RPC 2.0 over stdio（`initialize`、`tools/list`、`tools/call`），對外行為相同。

### 2.3 中文字型

- macroquad 內建字型不含中文，必須載入中文字型。
- 內建 **Noto Sans TC**（SIL OFL 1.1）的子集：固定字重 400，保留 ASCII、常用標點、全形符號與 Big5 常用字（約 6,900 字，約 2 MB），以 `tools/subset_font.py` 產生。
- 專案可在 `assets/fonts/game.ttf` 放自己的字型覆蓋內建字型。
- 渲染時找不到的字顯示為方框，`validate` 會對「字型裡沒有的字」給警告。

---

## 3. 專案檔案配置

```text
game_data/
├── project.json            # 標題、起點、玩家初始狀態、成長曲線、自訂圖塊
├── maps/
│   ├── village_01.json     # 一張地圖 + 它的積木
│   └── forest_01.json
├── dialogues.json          # 對話
├── quests.json             # 任務
├── cutscenes.json          # 演出（第二版）
└── data/
    ├── items.json          # 道具（表格式）
    ├── enemies.json        # 怪物（表格式）
    ├── encounters.json     # 遇敵組合（表格式）
    ├── skills.json         # 技能（第二版）
    └── party.json          # 隊伍（第二版）
```

- 所有 ID 必須符合 `^[a-z][a-z0-9_]{0,47}$`。
- 地圖檔名必須等於地圖 `id`。
- 不存在的選填檔案視為空。

---

## 4. 資料格式

### 4.1 兩層格式

| 層 | 誰讀寫 | 格式 |
|---|---|---|
| AI 寫入層 | AI 透過 MCP 工具 | JSON，以 Rust 型別用 schemars 自動產生 JSON Schema，放進 MCP 工具的輸入定義 |
| 引擎儲存層 | 引擎 | 開發時存 JSON（方便除錯）；發行時用 `pack` 打包成單一 `game.json`（v0.1）。之後可改用 postcard 二進位以縮小體積 |

欄位命名：一律 `snake_case`、完整英文單字（`attack`、`defense`，不寫 `atk`、`def`）。

### 4.2 表格式陣列（Table Form）

同型資料（道具、怪物、遇敵）用表格式，欄位名只寫一次：

```json
{
  "cols": ["id", "name", "kind", "price", "heal", "attack"],
  "rows": [
    ["potion_hp", "治療藥水", "consumable", 20, 40],
    ["sword_iron", "鐵劍", "weapon", 120, null, 8]
  ]
}
```

- 每列長度可以少於 `cols`，缺少的尾端欄位用預設值；`null` 也代表預設值。
- `cols` 必須包含 `id`，未知欄位名是錯誤。
- 寫入單筆時也可以用物件形式 `{"id": "potion_hp", "name": "治療藥水"}`，引擎儲存時一律轉回表格式。

### 4.3 project.json

```json
{
  "title": "史萊姆討伐",
  "start": { "map": "village_01", "spawn": "default" },
  "player": {
    "name": "勇者",
    "sprite": "hero",
    "hp": 100,
    "attack": 12,
    "defense": 4,
    "gold": 20,
    "items": [{ "item": "potion_hp", "count": 1 }]
  }
}
```

| 欄位 | 預設 | 說明 |
|---|---|---|
| `player.level` | 1 | |
| `growth.exp_per_level` | 20 | 升到下一級需要 `exp_per_level × 目前等級` |
| `growth.hp` / `attack` / `defense` | 10 / 2 / 1 | 每升一級增加的數值，升級時補滿 HP |
| `tiles` | `{}` | 自訂圖塊：`{"lava": {"walkable": false, "sprite": "lava", "autotile": true}}`；`autotile` 見 4.4 |
| `language` | 原文 | 一開始用的語言，見 7.4 |
| `tile_size` | 16 | 一格幾像素：16、32 或 48，見 9.3.1（v0.8） |
| `ui` | `{}` | 介面外觀（v0.8.8），見 4.3.2 |

### 4.3.1 用參數產生的角色、音效與音樂（v0.3）

AI 沒有美術與音檔也能做出完整的遊戲：在 project.json 寫參數，播放器即時產生。

```json
"characters": {
  "npc_hermit": { "skin": "tan", "hair": "bald", "hair_color": "white", "outfit": "robe", "outfit_color": "purple", "accessory": "beard" }
},
"sounds": {
  "chest": { "wave": "square", "freq": 523, "duration": 0.3, "arpeggio": [0, 4, 7, 12] },
  "bell": { "wave": "sine", "freq": 880, "freq_end": 440, "duration": 0.6 }
},
"music": {
  "town_peaceful": { "tempo": 96, "scale": "major", "root": "C4", "wave": "square", "bars": 8, "seed": 3 }
}
```

角色（`characters`，鍵是圖片名稱）：

| 欄位 | 可用值（預設粗體） |
|---|---|
| `skin` | light、**fair**、tan、brown、dark |
| `hair` | **short**、long、spiky、ponytail、bald、hood（兜帽，衣服色）、helmet（鐵盔） |
| `hair_color`、`outfit_color` | black、**brown**、blonde、red、orange、yellow、green、teal、blue、purple、pink、white、gray |
| `outfit` | **tunic**、robe、armor、dress、vest |
| `accessory` | **none**、beard、glasses、cape、crown |

- 產生 16×16 像素圖，自動有 `_up`、`_down`、`_left`、`_right` 四個方向；NPC 或玩家的 `sprite` 寫這個名稱即可。
- 圖片載入順序：打包檔附帶的圖 → 專案 `assets/` 的 PNG → 參數產生 → 內建圖 → 佔位方塊。
- 角色名稱要符合 ID 格式（`invalid_id`）。

音效（`sounds`）：`wave`（**square**、triangle、saw、sine、noise）、`freq`（Hz，預設 440）、`freq_end`（滑音）、`duration`（秒，預設 0.15）、`volume`（0～1，預設 0.5）、`arpeggio`（半音陣列）。用下列事件名稱就會取代內建音效：`cursor`、`confirm`、`chest`、`door`、`encounter`、`hit`、`hurt`、`victory`、`defeat`、`level_up`、`buy`、`heal`、`save`、`quest`、`error`。其他名稱給 `sound` 指令用；指令引用不存在的音效是 `unknown_reference`。

音樂（`music`，鍵是曲名）：`tempo`（預設 96）、`scale`（**major**、minor、pentatonic、harmonic）、`root`（預設 C4）、`wave`、`bars`（4～32，預設 8）、`seed`（不寫就用曲名）、`volume`、`bass`（預設 true）。

- 地圖的 `music` 寫曲名就會播放；戰鬥時播 `battle`；`music` 裡有 `title` 時標題畫面也會播。
- 沒寫參數的曲名也會播：名稱含 battle／boss 是快節奏和聲小調，含 forest／cave／dungeon／night／dark 是小調，其他是大調。
- 同樣的參數與種子一定產生同樣的曲子；相鄰地圖用同一首曲名時，走過邊緣音樂不會中斷。

### 4.3.2 介面外觀 `ui`（v0.8.8，issue #41）

AI 不用改程式就能調整介面。全部欄位都可省略：

```json
"ui": {
  "colors": { "text": "#fff4e0", "dim": "#c8c0b0", "accent": "#7ad7ff", "hp": "#ff8a5c", "mp": "#8cc0ff", "enemy_hp": "#d84455", "exp": "#f2c75a", "panel": "#3a2416" },
  "font_scale": 1.1,
  "dialogue": { "position": "top", "font_size": 19 },
  "hud": { "show": true, "position": "bottom", "quest": true, "hints": false }
}
```

- `colors`：`"#RRGGBB"` 或 `"#RRGGBBAA"`。`text` 一般文字、`dim` 次要文字、`accent` 強調（說話者名字、金錢、游標選到的項目）、`hp`／`mp`／`enemy_hp`／`exp` 各種條、`panel` 面板底色（邊框跟著變亮）。沒寫的用預設色。
- `font_scale`：所有文字的放大倍率，0.8～1.3。
- `dialogue.position`：`bottom`（預設）或 `top`；`dialogue.font_size`：12～24，預設 17。
- `hud.show` 狀態框、`hud.quest` 右上角任務追蹤、`hud.hints` 下方操作提示，預設都是 true；`hud.position`：狀態框在左上（`top`，預設）或左下（`bottom`）。
- MCP：`apply_changes` 的 `kind` 用 `ui`，`data` 是整段 `ui`，不用重送整份 project；`delete` 回到預設外觀。`read_entry` 與 `get_schema` 也支援 `ui`。改完熱重載馬上看得到。
- 驗證：顏色格式錯、`font_scale` 或 `font_size` 超出範圍是 `invalid_value`。

### 4.4 地圖：`maps/{id}.json`

```json
{
  "id": "village_01",
  "name": "新手村",
  "music": "town_peaceful",
  "floor": "grass",
  "grid": [
    "############",
    "#....E...C.#",
    "#..........#",
    "#..~~~~....#",
    "#.....@f...#",
    "#.....G....#",
    "######D#####"
  ],
  "legend": {
    "#": "wall",
    ".": "grass",
    "~": "water",
    "@": { "spawn": "default" },
    "f": { "spawn": "from_forest" },
    "E": { "npc": "elder", "name": "村長", "sprite": "npc_elder", "talk": "dlg_elder_idle" },
    "C": { "chest": "sword_iron" },
    "G": { "gate": "village_exit", "open_when": { "has_item": "sword_iron" }, "blocked_text": "村外很危險，先找把武器吧。" },
    "D": { "door": "forest_01", "spawn": "from_village" }
  }
}
```

規則：

- `grid` 每列字元數必須相同，字元限 ASCII 可列印字元（空白除外）。
- `legend` 的值是字串時代表圖塊名稱；是物件時代表積木，物件裡必須剛好有一個積木鍵（`npc`、`chest`、`door`…），其值是該積木的主參數。
- 積木格子底下的地面用積木的 `tile` 欄位，預設為地圖的 `floor`（預設 `grass`）。
- 移動是上下左右四方向，不能斜走。
- `neighbors`（選填）：無縫相鄰，`{"north": 地圖, "south": 地圖, "east": 地圖, "west": 地圖}`。玩家走出某一邊，就進到相鄰地圖對面邊緣的同一列（或同一欄，超出對方大小時取最近的一格）；對面那格不能走時不移動。邊緣要留出可通行的格子當出入口。對方沒有接回來時給 `neighbor_one_way` 警告。

```json
"neighbors": { "east": "meadow_01" }
```

- 自動圖塊（Autotile）：`water`、`wall` 和自訂圖塊裡寫 `"autotile": true` 的圖塊，播放器會在它與不同圖塊交界的邊畫出接合邊緣（水是淺色水岸，牆是深色輪廓），凹角也會補上；地圖外緣視為同一種圖塊。AI 只要照常寫 `~`、`#`，不用分邊角圖塊。

內建圖塊：

| 圖塊 | 可通行 | 圖塊 | 可通行 |
|---|---|---|---|
| `grass` | 是 | `wall` | 否 |
| `grass_tall` | 是 | `water` | 否 |
| `dirt` | 是 | `tree` | 否 |
| `sand` | 是 | `rock` | 否 |
| `floor_wood` | 是 | | |
| `floor_stone` | 是 | | |

### 4.5 條件（Condition）

積木、對話選項、任務共用同一種條件物件：

| 寫法 | 意思 |
|---|---|
| `{}` | 永遠成立 |
| `{"flag": "met_elder"}` | 旗標為真（或整數非 0） |
| `{"not_flag": "met_elder"}` | 旗標為假或未設定 |
| `{"has_item": "key_gate", "count": 1}` | 背包或身上裝備持有數量 ≥ count（預設 1） |
| `{"quest": "q_slime", "state": "done"}` | 任務狀態等於 `not_started`、`active`、`ready`、`done` 之一 |
| `{"all": [ ... ]}` / `{"any": [ ... ]}` | 全部成立／任一成立 |

### 4.6 指令（Step）

積木展開後與「萬用後門」都用同一組指令。指令物件以 `cmd` 區分：

| 指令 | 參數 | 說明 |
|---|---|---|
| `say` | `dialogue` | 播放一段對話 |
| `toast` | `text` | 畫面上方短暫提示 |
| `give_item` / `take_item` | `item`、`count`（預設 1） | |
| `give_gold` / `take_gold` | `amount` | |
| `set_flag` | `flag`、`value`（布林或整數，預設 true） | |
| `teleport` | `map`、`spawn`（預設 `default`） | |
| `battle` | `encounter` | 進入戰鬥 |
| `heal` | 無 | 補滿 HP |
| `sound` | `name` | 播放音效（project.json 的 `sounds` 或內建事件音效） |
| `if` | `when`、`then`、`else` | 條件分支 |
| `move` | `who`（預設 `player`）、`path` | 過場走位（v0.8.8）：`path` 是方向字母 U、D、L、R，例如 `"UUR"` |
| `face` | `who`（預設 `player`）、`dir` | 轉向：`up`、`down`、`left`、`right` |
| `camera` | `to: [x, y]` 或 `who` | 鏡頭移到格子或某個 NPC；都不寫就回到主角 |
| `fade` | `to`（`out`／`in`）、`seconds`（預設 0.6） | 畫面淡出變黑或淡入 |
| `wait` | `seconds` | 停頓（0～10 秒） |

AI 自訂的旗標可以任意命名；引擎自己的狀態（寶箱、任務進度）另外存，不佔旗標命名空間。

---

### 4.7 技能、MP 與隊伍（v0.8，issue #22、#23）

技能表 `data/skills.json`（表格式，`apply_changes` 的 kind 是 `skill`）：

| 欄位 | 預設 | 說明 |
|---|---|---|
| `kind` | `attack` | `attack`：傷害 = 攻擊力 × `power` − 防禦（同一般攻擊公式）；`heal`：回復 `heal` 點 HP；`status`（v0.8.8）：不造成傷害，只附加 `inflict` 的狀態 |
| `mp` | 0 | 消耗的 MP |
| `power` | 1.5 | 攻擊技能倍率 |
| `heal` | 0 | 回復量（`heal` 技能必填且大於 0） |
| `all` | false | 全體：回復補全隊；怪物的攻擊招式打全隊 |
| `effect` | 自動 | 戰鬥特效（v0.8.7）：`fire`、`ice`、`thunder`、`poison`、`heal`、`slash`；不寫就依名稱（火、冰、雷、毒）與種類（回復）判斷，其餘是斬擊 |
| `inflict` | 無 | 打中時附加的狀態異常（v0.8.8）：`poison`、`paralysis`、`sleep`；`status` 技能必填 |
| `inflict_rate` | 1 | 附加狀態的機率（0～1，不含 0） |

- 主角：`project.player.mp`（最大 MP）、`project.player.skills: [{"skill": ID, "level": 學會等級}]`。`growth.mp`（預設 3）是每升一級增加的最大 MP，最大 MP 是 0 的角色不增加。升級補滿 HP、MP，並提示學會的技能。
- 怪物：`skills: [技能 ID]`，每回合三成機率改用其中一招，不耗 MP；回復招式補自己。
- 道具：消耗品的 `mp` 欄位回復 MP。旅館、存檔水晶與 `heal` 指令補滿全隊的 HP 與 MP。
- 夥伴：`project.json` 的 `companions`，鍵是夥伴 ID：`{"name", "sprite", "level", "hp", "mp", "attack", "defense", "skills"}`。指令 `{"cmd": "join_party", "member": ID}`、`{"cmd": "leave_party", "member": ID}`；隊伍最多 4 人（含主角），已在隊伍裡或滿了就不做事。夥伴和主角一樣升級，經驗只給戰鬥結束時還站著的人。
- 條件 `{"in_party": ID}`：夥伴在隊伍裡。NPC 積木的 `hidden_when` 成立時從地圖消失（例如加入隊伍後 `{"in_party": "lina"}`）。
- 戰鬥：隊員依序選指令（攻擊、技能、道具、防禦、逃跑），全員選完換怪物行動，怪物隨機打一位還站著的隊員。單體回復技能與回復道具用在 HP 比例最低的隊員，回復 MP 的道具用在 MP 比例最低的隊員。全員倒下才算戰敗（回起點、全隊補滿、金錢減半）；打贏時倒下的隊員以 1 HP 爬起來。
- 選單：左右鍵切換隊員，裝備與道具用在目前顯示的隊員身上；同一件裝備的件數不夠時不能兩人同時穿。
- 滑鼠與觸控（v0.8.6）：點地圖上的格子，主角找路走過去；點 NPC、寶箱、告示牌、商店等實例，走到最近的旁邊格子、面向它並調查；對話、沒有選項的訊息、戰鬥訊息點一下換下一句。按任何鍵或進入戰鬥就取消。點地圖外或地圖邊上、那一邊接著相鄰地圖時，走到邊上再走出去。對話與訊息的選項、是／否確認框、商店（第一下選、再點一下確定，「離開」按鈕或點框外離開）、選單（「關閉」按鈕或點框外）、存檔欄位（「取消」按鈕）、輸入名字（點字）與數字（點數字上半加一、下半減一，「確定」「取消」按鈕）都能點；探索時右上角「選單」按鈕或滑鼠右鍵打開選單。
- 狀態框（v0.8.6）：HP 條下方有經驗條，顯示目前經驗與下一級所需。
- 確認框（v0.8.4）：選單裡使用道具、裝備或卸下，以及商店買賣，都先跳出「是／否」確認，游標預設在「是」，取消鍵或選「否」就不做事。買不起、裝備中不能賣這類情況直接提示，不跳確認。戰鬥中的道具不需確認。v0.8.5 起，旅館住宿、存檔水晶記錄冒險，以及已有存檔時按 F5 存檔、F9 讀檔，也都要再確認一次。
- 地圖上夥伴跟在主角走過的格子後面。
- 狀態異常（v0.8.8，issue #37）：只在戰鬥中有效，戰鬥結束（打贏、逃走、戰敗）全部解除，不寫進存檔。
  - 中毒 `poison`：每回合結束扣最大 HP 的十分之一（至少 1），可能因此倒下；持續 5 回合。
  - 麻痺 `paralysis`：每次輪到時一半機率動不了；持續 3 回合。
  - 睡眠 `sleep`：動不了，2～3 回合後醒，被打到就馬上醒。
  - 同一種狀態再中一次只會重算回合數。隊員與怪物都會中；戰鬥畫面在名字旁顯示「毒」「麻」「眠」標記。
  - 道具的 `cures: ["poison"]` 解除狀態（戰鬥中使用）；只解狀態的道具自動用在身上有那個狀態的隊員。
- 防禦（v0.8.8）：指令變成「攻擊、技能、道具、防禦、逃跑」。選防禦的隊員這回合受到的傷害減半（至少 1）。
- 出招預告（v0.8.8）：怪物的下一招在戰鬥開始與每回合結束時就決定好，顯示在怪物名字下方（招式名，加上「全體」「回復」或狀態標籤），輪到牠時照預告出手。單體攻擊打誰仍在出手時隨機決定。
- 自動試玩：有人 HP 低於 35% 先用回復技能或藥水；MP 夠用兩次就用最強的攻擊技能。`balance_report` 的模擬會用技能，並加列全隊一起打的結果（`party` 大於 1）。不變量檢查加上每位隊員的 HP／MP 範圍、隊伍人數上限、重複加入、裝備件數。

## 5. 積木

### 5.1 第一版（MVP）8 個積木

| 積木 | 類別 | 寫在哪 | 主參數 |
|---|---|---|---|
| `npc` | 地圖 | 地圖 legend | NPC 的全域 ID |
| `chest` | 地圖 | 地圖 legend | 道具 ID |
| `door` | 地圖 | 地圖 legend | 目標地圖 ID |
| `encounter_zone` | 地圖 | 地圖 legend | 遇敵組合 ID（或陣列） |
| `gate` | 劇情 | 地圖 legend | 關卡的全域 ID |
| `quest` | 劇情 | `quests.json` | 任務 ID（物件鍵） |
| `item` | 資料 | `data/items.json` | 道具 ID |
| `enemy` | 資料 | `data/enemies.json` | 怪物 ID |

另有兩個地圖輔助標記：`spawn`（出生點，主參數是名稱）與 `encounter`（遇敵組合資料，`data/encounters.json`），屬於基礎結構，不另算積木。

**單一實例積木**（`npc`、`chest`、`door`、`spawn`）的字母在 grid 裡只能出現一次；**區域積木**（`encounter_zone`、`gate`）的字母可以出現多次，視為同一個積木覆蓋多格。

實例 ID：`npc` 與 `gate` 用主參數當全域 ID；其他積木可寫 `id`，未寫時為 `{地圖ID}.{字母}`（例如 `village_01.C`）。換字母會讓該實例的存檔狀態歸零。

#### npc

```json
{ "npc": "elder", "name": "村長", "sprite": "npc_elder", "talk": "dlg_elder_idle" }
```

| 欄位 | 預設 | 說明 |
|---|---|---|
| `name` | NPC ID | 顯示名稱，也是對話的預設說話者 |
| `sprite` | `npc_{id}` | |
| `talk` | 無 | 對話 ID，或 `[{"when": 條件, "dialogue": ID}, ...]`，由上往下取第一個成立的 |
| `solid` | true | 是否擋路 |

對話優先順序：這個 NPC 擔任 `giver` 的任務對話 → `talk`。

#### chest

```json
{ "chest": "sword_iron", "count": 1, "gold": 0 }
```

- 互動時給道具與金錢，標記為已開啟，圖片換成 `chest_open`（預設關閉圖 `chest_closed`）。
- 再次互動顯示「寶箱是空的。」。寶箱擋路。

#### door

```json
{ "door": "forest_01", "spawn": "from_village", "locked_by": "key_gate", "consume_key": false }
```

- 玩家踏上就傳送到目標地圖的指定出生點（`spawn` 預設 `default`）。
- `locked_by`（選填）：持有該道具才能通過，否則提示「門鎖住了。」；`consume_key` 為 true 時第一次通過會扣掉鑰匙並永久開啟。

#### encounter_zone

```json
{ "encounter_zone": "enc_forest_slime", "rate": 0.12, "tile": "grass_tall" }
```

- 每走一步在這些格子上，有 `rate`（預設 0.08）機率觸發戰鬥，從列出的遇敵組合中隨機選一個。

#### gate

```json
{ "gate": "village_exit", "open_when": { "has_item": "sword_iron" }, "blocked_text": "村外很危險，先找把武器吧。" }
```

- 條件不成立時擋路，玩家撞上時顯示 `blocked_text`；成立時可通行且不顯示圖片。
- 預設圖片 `gate_closed`。

#### quest（`quests.json`）

```json
{
  "q_slime": {
    "name": "清除森林史萊姆",
    "giver": "elder",
    "offer": "dlg_q_slime_offer",
    "in_progress": "dlg_q_slime_in_progress",
    "turn_in": "dlg_q_slime_turn_in",
    "objectives": [{ "defeat": "slime_green", "count": 3 }],
    "on_accept": [{ "cmd": "give_item", "item": "potion_hp", "count": 2 }],
    "rewards": { "exp": 30, "gold": 50, "items": [{ "item": "potion_hp", "count": 1 }] }
  }
}
```

| 欄位 | 預設 | 說明 |
|---|---|---|
| `requires` | `{}` | 出現接任務對話的條件 |
| `offer` | 必填 | 任務未接時，跟 giver 說話播放；結尾由引擎自動加上「接受／拒絕」選項，所以這段對話**不能**有自己的選項 |
| `accept_label` / `decline_label` | 「交給我吧！」／「我再想想」 | |
| `in_progress` | 無 | 進行中、目標未完成時的對話 |
| `turn_in` | 無 | 目標完成後回報時的對話，播完發獎勵 |
| `after` | 無 | 完成後的對話；沒寫就回到 NPC 自己的 `talk` |
| `objectives` | 必填 | `{"defeat": 怪物ID, "count": n}`、`{"collect": 道具ID, "count": n}`、`{"talk": NPC ID}` |
| `take_items` | true | 回報時扣掉 `collect` 目標的道具 |
| `on_accept` / `on_complete` | `[]` | 接任務、完成任務時額外執行的指令 |
| `rewards` | `{}` | `exp`、`gold`、`items` |

引擎自動處理的狀態：

```text
not_started ──(接受)──▶ active ──(目標全部達成)──▶ ready ──(跟 giver 回報)──▶ done
```

- `defeat` 只在任務 `active` 時計數；`collect` 隨時看背包數量。
- 目標達成時顯示提示「任務目標完成：清除森林史萊姆」。

#### item（`data/items.json`）

| 欄位 | 預設 | 說明 |
|---|---|---|
| `id`、`name` | 必填 | |
| `kind` | `consumable` | `consumable`、`weapon`、`armor`、`key`、`material` |
| `price` | 0 | |
| `heal` | 0 | 消耗品回復 HP |
| `mp` | 0 | 消耗品回復 MP |
| `cures` | `[]` | 消耗品解除的狀態異常（v0.8.8），例如 `["poison"]` |
| `attack` / `defense` | 0 | 裝備加成 |
| `sprite` | `item_{id}` | |
| `description` | `""` | |

#### enemy（`data/enemies.json`）

| 欄位 | 預設 | 說明 |
|---|---|---|
| `id`、`name` | 必填 | |
| `sprite` | `enemy_{id}` | |
| `hp`、`attack`、`defense` | 必填 | |
| `exp`、`gold` | 0 | |
| `drop`、`drop_rate` | 無、0 | 掉落道具與機率 |

#### encounter（`data/encounters.json`）

| 欄位 | 預設 | 說明 |
|---|---|---|
| `id` | 必填 | |
| `enemies` | 必填 | 怪物 ID 陣列，同時出場，最多 4 隻（v0.8.8，issue #38）；超過 4 隻有 `too_many_enemies` 警告，多的不出場 |
| `can_escape` | true | |
| `on_win` | `[]` | 勝利後的指令 |

一次多隻怪（v0.8.8）：
- 同名的怪自動加上 A、B、C、D（例如「綠史萊姆A」「綠史萊姆B」），英文介面翻譯名字後加字母。
- 戰鬥畫面並排顯示，每隻怪各有名字、HP 條、狀態標記與下一招預告。
- 攻擊與單體的攻擊、狀態技能要選目標：左右鍵切換（預設指向 HP 比例最低的那隻），Enter 確定，Esc 返回。只剩一隻時不用選。全體技能打所有活著的怪。
- 怪物依序照各自的預告出手；全部打倒才算贏。經驗值、金幣是所有怪加起來，掉落物各自擲骰；任務的打倒目標每隻都算。
- `balance_report` 多了 `groups`：多隻怪的組合各自模擬（玩家先打 HP 最少的那隻），有建議等級；地圖建議等級也會算進組合。警告代碼多一個 `group_unwinnable`。

### 5.2 v0.2 新增的 4 個積木（已實作）

```json
"M": { "shop": ["potion_hp", "leather_armor"], "name": "道具店老闆" },
"I": { "inn": 10, "name": "旅館老闆娘" },
"s": { "sign": "東邊的小市集\n往西走回新手村" },
"V": { "save_point": true }
```

| 積木 | 主參數 | 其他欄位（選填） | 行為 |
|---|---|---|---|
| `shop` | 販賣的道具 ID 陣列 | `name`（預設「商人」）、`sprite`（預設 `npc_merchant`）、`buys`（預設 true） | 面對按確認開商店畫面；價格取道具 `price`，賣出價是一半，價格 0 的道具不能賣；裝備中的最後一件不能賣；買賣前跳「是／否」確認 |
| `inn` | 住一晚的價格 | `name`（預設「旅館老闆」）、`sprite`（預設 `npc_innkeeper`） | 詢問「住一晚／不用了」，選住一晚再跳「是／否」確認價錢，付錢補滿 HP 與 MP，錢不夠只提示 |
| `sign` | 文字，可用 `\n` 換行，可用 `{player}`、`{gold}` | `sprite`（預設 `sign`） | 面對按確認顯示文字 |
| `save_point` | 固定 `true` | `heal`（預設 true）、`sprite`（預設 `save_crystal`） | 詢問「記錄冒險／離開」，選記錄冒險再跳「是／否」確認，記錄時選存檔欄位（v0.12：10 格加 1 格自動存檔，桌面版寫 `save_1.json`～`save_10.json`，可從標題畫面繼續），並補滿 HP |

四個積木都擋路、都可以重複出現、都可加 `id` 與 `tile`。驗證：`shop` 引用的道具要存在且不能是空陣列、`inn` 價格不能是負數、`sign` 不能是空字串（皆為 `unknown_reference` 或 `invalid_value`）。`shop` 販賣的道具算是「拿得到的來源」，不會觸發 `item_no_source`。

### 5.2.1 之後的積木

| 積木 | 說明 |
|---|---|
技能與隊伍已在 v0.8 完成，見 4.7。

### 5.2.2 過場劇情（v0.8.8，issue #39）

寫在地圖檔的 `cutscenes` 陣列（不是 legend 積木），進入這張地圖時自動播放：

```json
"cutscenes": [
  {
    "id": "market_welcome",
    "when": { "not_flag": "met_traveler" },
    "once": true,
    "steps": [
      { "cmd": "camera", "who": "traveler" },
      { "cmd": "move", "who": "traveler", "path": "DD" },
      { "cmd": "face", "who": "traveler", "dir": "left" },
      { "cmd": "say", "dialogue": "dlg_market_welcome" },
      { "cmd": "move", "who": "traveler", "path": "UU" },
      { "cmd": "camera" }
    ]
  }
]
```

- 觸發：走進、被傳送進這張地圖，或新遊戲開始時的起始地圖。`when` 可省略；`once` 預設 true，播過就記在存檔裡（`cutscene:{地圖}:{ID}`），不會再播。同一張地圖有多段成立時依序播放。
- 過場只是一串指令，所有指令都能用；`move`、`face`、`camera`、`fade`、`wait` 也能用在對話選項或 script 積木裡。
- 引擎立刻把位置改好，播放器再照順序演出：走位一格 0.22 秒、鏡頭移動 0.5 秒、淡入淡出與停頓照 `seconds`。播放中不能操作，按任意鍵或點一下就快轉到下一段對話或結束。對話會等前面的演出播完才出現。
- `who` 是 `player` 或 NPC ID（只對目前地圖上的 NPC 有效）。主角走位會被牆和擋路的東西擋住（不會卡進牆裡）；NPC 走位不看地形，只停在地圖範圍內，走完的位置與面向記在存檔裡，之後就在新位置對話、擋路。
- 過場結束時畫面還是黑的會自動淡入，鏡頭自動回到主角。
- 驗證：`id` 不重複、`steps` 不可空、`path` 只能用 U、D、L、R、`who` 必須是 `player` 或存在的 NPC、`camera` 的 `to` 和 `who` 擇一、`seconds` 在 0～10。

### 5.3 萬用後門：script 積木

積木做不到的，可在 legend 寫原始指令：

```json
"S": { "script": [{ "cmd": "toast", "text": "井底好像有東西……" }], "trigger": "interact", "sprite": "well" }
```

- `trigger`：`interact`（面對按確認）或 `touch`（踏上）。
- `get_summary` 會回報 `script` 與原始指令的使用次數；同一種寫法常出現，就升級成新積木。

### 5.4 積木展開（Expansion）

`rpg_schema::compile(project)` 把專案展開成「編譯後遊戲（CompiledGame）」：每張地圖變成圖塊陣列、出生點座標、實例清單（npc、chest、door、gate、script）與每格的遇敵區。執行期（rpg-core）依實例種類產生下表的行為，不再讀 grid 與 legend。

| 積木 | 展開結果 |
|---|---|
| chest | interact 實例；頁 1：已開啟 → toast；頁 2：give_item、give_gold、標記已開啟、換圖 |
| door | touch 實例；鎖住且沒鑰匙 → toast；否則 teleport |
| gate | 依條件決定是否擋路與顯示 |
| npc | interact 實例；依任務狀態與 `talk` 選對話 |
| encounter_zone | 每步擲骰，命中則 battle |
| quest | 在 giver 身上插入任務頁；戰鬥勝利時累計擊倒數 |
| shop、inn、sign、save_point | interact 實例，各自打開商店畫面或訊息框 |
| neighbors | 存在編譯後地圖的 `neighbors`，移動超出邊界時查詢 |

---

## 6. 對話：`dialogues.json`

```json
{
  "dlg_q_slime_offer": {
    "speaker": "村長",
    "portrait": "elder",
    "lines": ["村子外的森林最近出現了史萊姆！", "你願意幫村莊打倒三隻嗎？"]
  },
  "dlg_shop_talk": {
    "speaker": "老闆",
    "lines": ["要買什麼嗎？", { "speaker": "勇者", "text": "我看看。" }],
    "choices": [
      { "label": "買藥水", "next": "dlg_shop_buy", "do": [{ "cmd": "take_gold", "amount": 20 }, { "cmd": "give_item", "item": "potion_hp" }], "when": {} },
      { "label": "不用了" }
    ]
  }
}
```

- `lines` 的元素可以是字串（用對話層的 `speaker`），或 `{"speaker", "text", "portrait", "bust"}` 物件。
- 頭像（v0.8.8，issue #40）：對話框左邊顯示說話者頭像。`portrait` 不寫時，自動找同名的角色（目前地圖上 `name` 相同的 NPC、主角或隊伍中的夥伴），從走路圖面向下的第一格裁出頭部；寫圖片名稱就用那張圖（整張縮放進方框）；寫 `"none"` 不顯示。找不到角色或圖片時不顯示頭像。
- 立繪：`bust` 寫圖片名稱，就在對話框上方左側顯示大張立繪（高約 200，底部貼著對話框）；可以是一般圖片，或角色走路圖（取第一格放大）。
- 表情：每句 `lines` 物件可以各自寫 `portrait`、`bust`，換成不同的圖就是換表情（例如 `lina_smile.png`、`lina_angry.png` 放在 `assets/sprites/`）。句子沒寫就用對話層的設定。
- 頭像與立繪用到的圖片會算進匯出（`used_images`）；素材只能用 CC0 或可再發佈的授權，來源與授權記在 CREDITS。
- `choices`：選擇後執行 `do`，再跳到 `next`；沒有 `next` 就結束。`when` 不成立的選項不顯示。
- 文字內可用 `{player}` 代入玩家名稱、`{gold}` 代入金錢。

---

## 7. 驗證

### 7.1 錯誤（擋下寫入）

| 代碼 | 內容 |
|---|---|
| `invalid_id` | ID 不符合格式 |
| `grid_row_length` | grid 各列長度不一致 |
| `grid_bad_char` | grid 有非 ASCII 或空白字元 |
| `legend_missing` | grid 用到 legend 沒定義的字母 |
| `unknown_tile` | 圖塊名稱不存在 |
| `block_shape` | legend 物件沒有積木鍵或有兩個以上 |
| `single_instance_repeated` | 單一實例積木的字母出現超過一次 |
| `duplicate_id` | NPC、gate 全域 ID 重複；同地圖出生點名稱重複 |
| `unknown_reference` | 引用不存在的地圖、出生點、道具、怪物、遇敵、對話、任務、NPC |
| `spawn_not_walkable` | 出生點底下的圖塊不可通行 |
| `quest_offer_has_choices` | 任務的 offer 對話自己有選項 |
| `table_shape` | 表格式缺 `id` 欄、未知欄位、列太長、型別錯 |
| `start_missing` | 起點地圖或出生點不存在 |

每個錯誤都回傳：

```json
{ "code": "unknown_reference", "path": "maps/village_01.legend.C.chest", "message": "道具 sword_irn 不存在", "hint": "相近的 ID：sword_iron" }
```

### 7.2 警告（不擋寫入）

- `dialogue_cycle`：對話 `next` 形成循環（重複對話是正常的，所以只警告）。
- `legend_unused`：legend 定義了但 grid 沒用到。
- `map_unreachable`：沒有任何門通往、也不是起點的地圖。
- `item_no_source`：條件或任務需要的道具，在任何寶箱、任務獎勵、掉落、指令裡都拿不到。
- `enemy_not_encountered`：任務要打倒的怪物不在任何遇敵組合裡。
- `raw_script_used`：使用了萬用後門。
- `neighbor_one_way`：A 的 `neighbors` 指向 B，B 對面那一邊沒有接回 A。

### 7.4 多語系（v0.7）

- 原文（專案內容與引擎介面）照常用專案的語言寫，翻譯在畫面顯示前才套用（`rpg_schema::i18n::Translator`）。
- 專案翻譯：`game_data/locales/{語言}.json`，內容是 `{"原文": "譯文"}`。原文可以是樣板：`{player}`、`{}` 這類空位會比對實際文字，抓到的部分再翻譯一次填進譯文，例如 `"{player}，你來得正好！": "{player}, perfect timing!"`。
- 引擎介面（選單、提示、系統與戰鬥訊息）的英文內建在引擎裡。
- `apply_changes` 新增 kind `locale`：id 是語言代碼，data 是 `{原文: 譯文}`，upsert 會合併進現有的表，delete 刪掉整個語言。
- 驗證：有翻譯檔的語言，會用 `translation_missing` 警告列出還沒翻的句子。
- `project.json` 的 `language` 是一開始用的語言；玩家在標題畫面切換語言，桌面版會記在 `settings.json`。
- 範例專案附完整英文翻譯。

### 7.3 語意檢查（v0.6，警告）

格式全對時，`validate` 會再做語意檢查（`rpg_schema::lint`），抓「資料沒錯、玩起來會出事」的地方：

- `flag_never_set`：條件讀到的旗標，沒有任何 `set_flag` 設定它（條件永遠不成立）。
- `dialogue_unused`：沒有任何 NPC、腳本、任務或選項用到的對話。
- `soft_lock`：從起點走得到、但回不到起點的地圖（玩家會被困住）。
- `shop_unaffordable`：沒有任何賺錢方式時，價格超過初始金錢的商品。

能自動修的警告會附 `fix` 欄位，內容就是 `apply_changes` 的 `changes` 陣列，AI 可以直接套用（會進寫入紀錄，可 undo）。

缺少圖片素材**永遠不是錯誤**，由播放器產生佔位圖。

---

## 8. 執行期狀態與存檔

```rust
pub struct SaveState {
    pub version: u32,
    pub map: String,
    pub x: i32,
    pub y: i32,
    pub facing: Facing,
    pub player: PlayerState,                       // level、exp、hp、mp、gold、weapon、armor
    pub party: Vec<Member>,                        // v2：夥伴（id ＋ 同 PlayerState 的欄位）
    pub inventory: BTreeMap<String, u32>,
    pub flags: BTreeMap<String, FlagValue>,        // 布林或整數
    pub instances: BTreeMap<String, InstanceState>,// 寶箱已開、門已解鎖
    pub quests: BTreeMap<String, QuestProgress>,   // 狀態與擊倒計數
    pub play_seconds: u64,
}
```

- 熱重載、存檔、無頭測試都用同一個結構。
- 第一版：桌面端按 F5 存到 `save_1.json`、F9 讀檔（已有存檔時先跳「是／否」確認，v0.8.5）；WASM 端存到瀏覽器 localStorage（v0.8.6：鍵 `ai-rpg-engine:save:<專案標題>`，另留一份 `.bak1`；語言設定在 `ai-rpg-engine:settings`；JS 外掛在 `web/index.html`，Rust 端在 `storage.rs`）。第二版改由 `save_point` 積木觸發。
- 第三版（issue #57）：10 個存檔欄位加 1 格自動存檔。F5／F9 先選欄位，欄位顯示地點、等級與遊玩時間；換地圖時自動存到 `save_auto.json`（網頁版鍵尾加 `:auto`，2～10 號加 `:N`，1 號沿用舊鍵），`project.json` 寫 `"autosave": false` 可關掉。標題畫面「繼續遊戲」只有一格存檔時直接讀，否則選欄位。
- 讀檔時，存檔中已不存在的地圖、道具、任務自動略過，玩家位置不可通行時移到起點。
- 存檔版本 2（v0.8）加入 MP 與隊伍；版本 1 的存檔照樣能讀，主角的最大 MP 依專案設定補上。

### 8.1 戰鬥

- 一隻怪物對整個隊伍的回合制，指令為「攻擊、技能、道具、逃跑」（v0.8 起，見 4.7）。
- 傷害：`max(1, round(攻擊方 attack × power − 防守方 defense) × 亂數 0.9～1.1)`，一般攻擊 power = 1.0。玩家 attack／defense 含裝備加成。
- 逃跑成功率 50%；`can_escape` 為 false 時不能逃。
- 勝利：獲得 exp、gold、掉落，可能升級；累計任務擊倒數；執行 `on_win`。
- 戰敗：回到起點出生點，HP 補滿，金錢減半。
- 亂數用可設定種子（Seed）的 PRNG，無頭測試固定種子。

---

## 9. 播放器（rpg-player）

### 9.1 遊戲模式（GameMode）

- **Explore**：網格移動（平滑補間）、碰撞（不可通行圖塊、擋路實例、關閉的 gate）、按確認與面前實例互動、踏上觸發。
- **RunningSteps**：依序執行指令佇列。
- **Dialogue**：底部對話框，逐句推進，顯示選項。
- **Battle**：簡潔回合制畫面。
- **Menu**：Esc 開啟，顯示狀態、道具（使用消耗品、裝備武器防具）、任務列表。
- **Message**：告示牌、旅館、存檔點的訊息框，可帶選項。
- **Shop**：買／賣兩個分頁，左右鍵切換，顯示價格、持有數與道具說明。

### 9.2 畫面與輸入

- 邏輯解析度 640×360，視窗縮放時等比例置中（Letterbox）。
- 鍵盤：方向鍵／WASD 移動，Space／Enter／Z 確認，Esc／X 取消與開選單，Tab 系統選單，M 靜音，F5／F9 存讀檔（桌面版），Shift+F2 切換平滑放大，Shift+F3 效能面板，Shift+F12 存除錯快照（v0.8.7 起開發用熱鍵要加 Shift，避免誤按與瀏覽器衝突）。
- 系統選單（v0.8.7）：Tab 或右上角「設定」按鈕開啟，項目為存檔、讀檔、音效開關、背景音樂開關、畫面平滑／像素、效能面板、存除錯快照（桌面版）、按鍵說明、關閉；方向鍵或滑鼠點選。音效、音樂、平滑畫面與語言記在 settings.json（網頁版 localStorage）。
- 任務完成演出（v0.8.7）：引擎在 `Engine::celebration` 放任務名稱與獎勵清單，播放器顯示「任務完成！」大標題、閃光粒子、獎勵逐行出現並播 `fanfare` 音效，半秒後按任意鍵關閉。
- 觸控：不再畫虛擬方向鍵與 A／B 鈕，所有畫面都用點的（同滑鼠）。直式畫面置中，下方提示橫拿。
- 頭上記號：NPC 是任務 giver 且有任務可接（requires 成立）畫金色「!」，有任務可回報畫綠色「?」；告示牌沒看過畫藍色「!」，看過（實例 used）就不畫。引擎 API：`Engine::head_mark`。
- 更新率：網頁版 index.html 把 requestAnimationFrame 節流到每秒 30 張（`?fps=` 可改 10～120），桌面版每秒最多 60 張（自動遊玩不限）。CI 用 `tools/web_check.py` 開無頭 Chromium 量實際每秒畫幾張，超過上限 15% 就失敗。
- 道具小圖示：選單與商店列表在名稱前畫道具圖；道具有 sprite 就用它，沒有就依種類用內建 icon_potion_red／blue／green、icon_sword、icon_dagger、icon_axe、icon_staff、icon_shield（Kenney Tiny Dungeon，CC0）。

### 9.3 素材

- 圖片路徑 `assets/sprites/{name}.png`，圖塊 `assets/tiles/{name}.png`；建議 16×16，畫面以整數倍放大。
- 內建圖：Kenney 的 Tiny Town 與 Tiny Dungeon（CC0）挑出的圖塊與角色（`tools/import_kenney.py`），素材包沒有的由 `tools/gen_sprites.py` 程式繪製。
- 找不到圖片時，依名稱字串雜湊（Hash）產生穩定顏色的方塊，中央畫名稱縮寫。

### 9.3.1 格子大小（v0.8，issue #24）

- `project.json` 的 `tile_size`：16（預設）、32 或 48。畫面一格固定是邏輯解析度的 32 點（1280×720 視窗是 64 像素），
  `tile_size` 決定「原圖幾像素算一格」：16 的圖放大 4 倍，32 的圖放大 2 倍（整數倍、不糊），48 的圖縮放 4/3 倍。
- 32、48：內建圖改用 `assets32/`（LPC Revised，OGA-BY 3.0，作者見 `assets32/CREDITS.md`），由 `tools/import_lpc.py` 從原始素材切出；
  沒有 32 版本的內建圖（敵人、告示牌、存檔水晶）沿用 16×16。16×16 以內的小圖一律填滿一格。平滑放大預設關閉（F2 可開）。
- 圖片載入順序：遊戲打包附帶 → 專案 `assets/` → 32 內建圖（專案 `characters` 有同名參數角色時跳過）→ 參數角色 → 16 內建圖 → 佔位方塊。
- 比一格大的圖：照原圖比例畫，底部對齊格子、左右置中，跟角色一起依腳底排序（大樹、門）。
- 走路圖：64×128（每格 16×32，填滿一格寬）或 256×256（4 列下、右、上、左 × 4 格，每格 64×64，照格子大小換算；
  32 格子是兩格見方，腳底在第 62 列）。
- 自動接邊（`rpg_schema::autotile`）：32 格子時水邊與草地邊緣用四分之一格拼。接邊圖集 3×6 格，上半 3×3 是「島」、下半 3×3 是「洞」，
  每格切四塊，依橫、直、斜三個鄰格是不是同種挑出外角、邊、中間或凹角。草地只在旁邊是泥土或沙地時接邊（`GRASS_EDGE_GROUNDS`），
  透明處露出鄰格的地面。牆維持原本的描邊。
- 匯出遊戲時，`tile_size` 是 32、48 會多附一份 `素材作者-LPC-Revised.txt`。
- 地圖預覽 `render_preview` 也照 `tile_size` 畫。

### 9.4 CLI

```text
rpg-player [game_data 目錄]            # 開視窗遊玩（預設 ./game_data）
rpg-player verify <game_data 目錄>     # 不開視窗，驗證；通過 exit 0，失敗 exit 1 並印出錯誤 JSON
rpg-player new <目錄>                  # 產生範例專案
rpg-player pack <game_data> -o game.json # 驗證後打包成單一 JSON（附帶遊戲用到的專案圖片）
rpg-player simulate <game_data> [目標]  # 自動試玩；成功 exit 0，沒達成 exit 1
rpg-player export <game_data> <資料夾> [--web] # 匯出成可發佈的遊戲資料夾
```

### 9.4.1 自動試玩（simulate）

`rpg_core::sim` 用簡單策略無頭玩遊戲，給 AI 確認改完的關卡能不能破。目標：`all_quests`（預設）、`quest:ID`、`item:ID`、`map:ID`。

- 每一步重新判斷：對話時優先接任務；戰鬥時 HP 低於 35% 且有藥就喝，否則攻擊；探索時依序找可回報的任務、血少時的旅館、沒開的寶箱、沒聊過的 NPC、賣著需要道具的商店、沒去過的地圖、任務要打的怪所在的遇敵格，最後才回頭聽 NPC 的新對話。
- 自動裝備較好的武器防具，HP 低於一半時在探索中喝藥。
- 路徑用整個世界（所有地圖、門、相鄰地圖）的廣度優先搜尋。
- 回報：是否達成、按鍵數、步數、戰績、等級、HP、金錢、去過與沒去過的地圖、任務狀態、背包、重要事件時間軸（太長只留頭尾各 40 筆）。
- 沒達成時 `stuck` 列出：還關著的關卡與條件、鎖住且沒鑰匙的門、走不到的寶箱、沒完成的任務與目標、沒去過的地圖、連輸 5 場。

### 9.4.2 一鍵匯出（export）

- `windows`：複製 rpg-player 執行檔、`game.json`、字型授權與遊戲說明；雙擊執行檔就玩 game.json。
- `web`：複製 rpg-player 旁 `web/` 資料夾的 wasm 與載入頁，加上 `game.json`。
- 只打包遊戲用到的圖片（`used_images`）。Windows 版：專案自己的 PNG 以 Base64 存在 game.json 的 `images/{名稱}.png` 鍵，舊版播放器會忽略。
- 網頁版（v0.8.8，issue #20）：game.json 只放資料，圖片另存成 `images/{名稱}.png`，`images.json` 列出檔名。播放器讀到 game.json 就進遊戲，圖片在背景一張一張下載，到了就換掉佔位方塊（或內建同名圖），畫面左下角顯示「圖片下載中 n/總數」。game.json 在 0.2 秒內讀到就直接進遊戲，超過 0.2 秒才畫「Loading...」畫面。用 `pack` 打包的單一 game.json（圖片在裡面）照樣能玩。
- 回報 `images_included`、`images_builtin`、`images_generated`、`images_missing`（會顯示成佔位方塊）。

### 9.4.3 聲音

- 引擎依按鍵前後的狀態差異推出事件音效（`Engine::sounds`），播放器取走後播放；同一次按鍵最多兩個。
- 畫面表現（v0.4）：圖片預設以 Scale2x（EPX）放大兩次再顯示，邊緣較平滑；F2 切回原始像素。對話框、選單、血條、游標使用 `assets/ui/` 的 Kenney CC0 介面圖（九宮格面板）。角色有腳下陰影、待機呼吸、走路上下跳動與壓扁、面向上下時左右腳交替；水面有明暗起伏與反光；戰鬥中傷害與回復數字會往上飄。這些都是播放器端的程序動畫，資料格式不用改。
- 畫面表現（v0.6）：主角、內建 NPC 與參數角色都改用 16×32 的四方向四格走路圖（64×128，列順序：下、右、上、左），參數角色以換色產生（膚色、髮色、衣服顏色；髮型與配件只影響舊的 16×16 單張圖）。專案放 64×128 的 PNG 也會被當成走路圖。比一格大的圖（例如 32×32 的大樹）底部對齊格子、往上長；角色、大樹依腳底排序，走到樹後會被擋住。內建草地會依地圖與座標固定地換花紋並散落花草石頭（專案自己放了 grass.png 就不套用）。
- M 鍵切換靜音；環境變數 `RPG_NO_AUDIO` 關掉聲音。沒有音效裝置時音效執行緒會停止並寫入記錄檔，遊戲照常進行。

### 9.5 熱重載（僅桌面）

- `notify` 監聽 `game_data/` 下的 `.json`，去抖動（Debounce）200 ms。
- 重新載入時保留 SaveState（位置、背包、旗標、實例、任務）。目前地圖被刪除時回到起點；所在格子變成不可通行時移到最近的可通行格。
- 驗證失敗時不套用新資料，畫面頂端顯示紅色錯誤橫幅，遊戲繼續用舊資料。

### 9.6 WASM

- 目標 `wasm32-unknown-unknown`，使用 macroquad 的 JS 載入器（`mq_js_bundle.js`），不用 wasm-bindgen。
- WASM 版啟動時讀取同目錄的 `game.json`，讀不到就玩內建範例；不支援熱重載與存檔。

---

## 10. MCP Server（rpg-mcp）

stdio 傳輸（自行實作最小 JSON-RPC 2.0：`initialize`、`tools/list`、`tools/call`、`ping`）。只暴露 21 個高階工具（v0.6 起；這些工具取代人類用的編輯介面）：

| 工具 | 輸入 | 說明 |
|---|---|---|
| `init_project` | `project_dir`、`title`（選填） | 建立可玩的範例專案（村長任務、森林、史萊姆），已通過驗證 |
| `get_summary` | `project_dir` | 回傳精簡索引：每張地圖的大小、legend 字母與積木、所有 ID 清單、任務目標、驗證錯誤與警告數、萬用後門使用次數 |
| `read_entry` | `project_dir`、`kind`、`id` | 讀單一條目（一張地圖、一段對話、一個任務、一筆道具），回傳精簡 JSON |
| `find_references` | `project_dir`、`id` | 反向引用：列出這個 ID 被哪些地方用到（例如 `maps.village_01.legend.C.chest`、`quests.q_slime.on_accept[0].item`），以及它定義成什麼（`defined_as`）；改名或刪除前先查。條目自己的 `id` 欄位不算引用 |
| `apply_changes` | `project_dir`、`changes`、`dry_run`（預設 false） | 批次新增／修改／刪除。先合併全部變更再整體驗證；有錯誤就全部不寫入，回傳錯誤清單；成功時原子寫入（先寫暫存檔再改名） |
| `rename_id` | `project_dir`、`old_id`、`new_id`、`dry_run` | 把 ID 連同所有引用一起改名；地圖連檔名一起改，專案 `assets/` 裡的同名 PNG（含四方向）也改名。名稱、台詞等顯示文字與列舉欄位不會被換。同一個 ID 同時是兩種條目、新 ID 已被使用或格式不合法時拒絕；改完驗證失敗也不寫入 |
| `list_assets` | `project_dir`、`kind`（sprites／tiles／sounds／music／all） | 列出可用素材：名稱、類別、來源（`built_in`、`project`、`character`、`generated`）、是否已使用、角色圖是否有四方向；另列專案用到卻找不到的圖片（`missing_images`） |
| `render_preview` | `project_dir`、`map`、`grid`（預設 true）、`markers`（預設 true） | 不開視窗，把地圖畫成 PNG 回傳（MCP image 內容），含 x／y 座標、格線、出生點（青色虛線框）、遇敵區（淡紅）與看不見的劇情觸發點（黃點）；同時存到專案根目錄 `export/preview/<地圖>.png`。圖片載入順序與播放器相同 |
| `generate_map` | `project_dir`、`id`、`kind`（village／forest／cave）、`width`（8～64，預設 20）、`height`（6～48，預設 12）、`seed`、`exits`（north／south／east／west）、`name`、`dry_run`（預設 true） | 產生保證可通行的草稿地圖：出口在邊的正中央，旁邊有 `from_<方向>` 出生點，地圖中央有 `default` 出生點，全部用 BFS 檢查互相連通，不通就換種子重試。預設只回傳 grid、legend 和預覽圖；`dry_run=false` 才寫入 |
| `balance_report` | `project_dir`、`levels`（預設 1、3、5、10） | 數值平衡：用戰鬥的傷害公式（玩家先攻、不用道具、不逃跑），每個組合模擬 300 場，列出勝率、平均回合、平均損血；每隻怪的建議等級＝穿最佳裝備時勝率 ≥ 90% 且平均損血 ≤ 50% 的最低等級；每張地圖的建議等級與從起始等級練上去大約要打幾場；警告代碼 `one_hit`、`no_damage`、`too_long`、`unwinnable`、`no_exp`、`group_unwinnable`；多隻怪的遇敵組合列在 `groups`（v0.8.8） |
| `replay_report` | `report_path`、`stop_at`、`last_steps`（預設 30） | 讀取 F12 除錯快照（見 9.5.2）：回傳當下狀態、目前畫面在記憶體裡的內容、記錄檔最後幾行，並重播確認能重現 |
| `fuzz` | `project_dir`、`seeds`（預設 20）、`steps`（預設 5000）、`seconds`（預設 30） | 亂按測試：隨機輸入，抓當機與不變量違反，找到後以 delta debugging 縮小重現步驟，快照存到 `export/fuzz/`（CLI：`rpg-player fuzz`，只給 `--seconds` 時跑到時間到） |
| `coverage` | `project_dir`、`seeds`、`steps`、`seconds` | 覆蓋率：主線試玩 3 個種子（完成後繼續亂走）加亂按，統計地圖、可走格子、對話、寶箱與一次性事件、怪物、商店的觸及比例，列出沒碰到的（CLI：`rpg-player coverage`） |
| `undo` | `project_dir`、`steps`（預設 1） | 退回最近幾次寫入（見 9.5.1） |
| `list_history` | `project_dir` | 列出寫入紀錄，新的在前 |
| `diagnose` | `project_dir`、`auto_fix`、`seconds` | 總檢查：驗證、語意檢查、三個種子自動試玩、亂按、覆蓋率、數值平衡一次跑完；有建議修法的資料問題自動套用（修前備份，可 undo） |
| `validate` | `project_dir` | 全專案驗證，回傳錯誤與警告（格式全對時附語意警告） |
| `simulate` | `project_dir`、`goal`、`max_steps`（預設 6000）、`seed`（預設 1） | 自動試玩（9.4.1），回傳是否破關與卡住的原因 |
| `export_game` | `project_dir`、`target`（windows／web，預設 windows）、`out_dir`（預設專案根目錄 `export/{target}`） | 一鍵匯出（9.4.2），呼叫同資料夾的 rpg-player |
| `get_schema` | `kind` | 回傳某種條目的 JSON Schema，AI 寫錯欄位時查 |
| `launch_preview` | `project_dir` | 在背景啟動 rpg-player 視窗；已開啟就不重複開（熱重載會自動套用變更） |

### 9.5.1 寫入紀錄與復原

`apply_changes`、`rename_id`、`generate_map` 每次實際寫入前，把整份 `game_data` 的 JSON 備份到 `game_data/.history/<毫秒時間>_<序號>/files/`，並寫一份 `meta.json`（時間、摘要、搬動過的圖片）。只保留最近 20 份。`undo` 把指定的備份整份放回：備份裡沒有的檔案會刪掉，被刪的檔案會回來，搬動的圖片會搬回原處，用過的紀錄隨即移除（目前不支援重做）。讀取專案時會略過以 `.` 開頭的資料夾，所以 `.history` 不會被當成專案資料，也不會進到匯出檔。

### 9.5.3 存檔保護（v0.6）

存檔格式 v2：`{"format":"rpg-save","version":2,"checksum":"<FNV-1a 64>","state":{…SaveState}}`，舊版純 SaveState 仍可讀。寫入流程：存檔前跑不變量檢查（狀態異常就拒絕）→ 寫 `.tmp` 並 `sync` → 讀回驗證 → 舊檔輪替成 `.bak1`～`.bak3` → 改名換上。讀檔依序試主檔與三份備份，檢查碼不符或不是完整 JSON 就換下一份；讀進來後對照目前專案修正不存在的地圖、道具、裝備、任務與異常數值，修正內容寫進記錄檔。

### 9.5.4 不變量（v0.6）

`rpg_core::invariants::check` 每步檢查位置可走、HP／金錢／經驗範圍、背包與裝備、任務與畫面狀態；`check_transition` 檢查前後兩步（任務不倒退、等級不下降、用過的寶箱不復原）。simulate 報告附 `violations`；播放器每種違反第一次出現時自動存除錯快照。

### 9.5.6 記憶體（v0.6）

- 字型瘦身：內建 Noto Sans TC 子集有 6,883 字，字型庫載入時會把每個字的外框展開（約 34 MB）。播放器載入時只保留 ASCII、引擎與播放器原始碼裡的介面文字（build.rs 收集）和專案用到的字，其他字的外框清空（字碼不變）；熱重載出現新字會自動重建。範例專案約保留 1,000 字、6 MB。
- 字型快取只用 12、16、20 三種點陣大小，其他字級從較大一級縮小畫。
- 文字貼圖自己管理（`glyphs.rs`，v0.8.3）：一張固定的 1024² 貼圖（字級很大時 2048²），只上傳新畫的字，不留整張圖的副本；每幀開始時快滿就清空重來。不再用 macroquad 的字型快取，它塞滿時長寬各加倍（記憶體四倍），v0.8.2 因此偶爾從 14 MB 跳到 26 MB 以上，壓力測試還撐到 256 MB。開頭只預先畫數字和標點，對話的字第一次出現時才畫。
- 換地圖時，上一張地圖沒用到的圖片從記憶體移除，需要時再載入。
- 啟動時記錄檔會寫各階段的記憶體用量。範例專案遊戲自己配置的記憶體約 14 MB（工作管理員看到的還包含顯示卡驅動與音效系統）。

### 9.5.5 效能統計（v0.6）

播放器以計數配置器（global allocator）記錄堆積記憶體與每幀配置次數，並計數新建貼圖與繪圖次數；每幀時間拆成更新、地圖、介面、音效。F3 顯示面板（FPS、拆解、計數器、記憶體、圖片快取）。暖機（120 幀）後一幀工作超過 33 毫秒寫入記錄檔（每秒最多一筆）。F12 快照附最近 600 幀統計（平均、p95、最大、慢幀數、每幀繪圖與配置、暖機後新貼圖、記憶體每 1000 幀的增加斜率、最慢 5 幀）。環境變數 `RPG_AUTOPLAY=<幀數>`（可加 `RPG_AUTOPLAY_SEED`）自動遊玩，跑完把統計寫到 `RPG_PERF_OUT` 指定的檔案並結束，CI 與長時間測試用。統計含整段最高記憶體 `heap_kb_max` 與文字貼圖清空次數 `font_rebuilds`；`tools/check_perf.py` 要求最高記憶體低於 `PERF_MAX_HEAP_MB`（預設 16 MB）。`RPG_FONT_STRESS=1` 時每幀用三種字級畫 8 個新字，CI 在 1920×1080 的虛擬畫面跑，確認文字貼圖不會越長越大。

### 9.5.2 除錯快照與重播（F12）

引擎隨時記著「最近一次平靜時刻」（走路畫面、沒有待執行指令）的 `SaveState` 與亂數狀態，以及之後的每個輸入；累積滿 200 個輸入且回到平靜時刻，就把起點往後移（一直不平靜時最多記 5000 個，超過標記為無法重播）。遊戲中按 F12，在執行檔旁寫出 `debug_report_<Unix 秒>.json`，內容：

- `project_bundle`：當下的專案資料（不含圖片），重播不需要對方的 game_data
- `base_state`、`base_rng`、`inputs`：重播起點與之後的輸入
- `current_state`、`current_rng`、`mode`、`mode_detail`：按下當下的狀態，`mode_detail` 是目前畫面（對話、戰鬥、商店、選單）在記憶體裡的完整內容
- `toasts`、`log_tail`（記錄檔最後 50 行）、`engine_version`

`rpg-player replay <快照檔> [步數]` 與 MCP 的 `replay_report` 會載入起點、重播輸入，列出每一步的模式、地圖、座標、HP，最後比對和快照是否一致（遊玩秒數除外）。引擎邏輯不依賴畫面與時間，所以同樣的起點與輸入一定得到同樣的結果。

`apply_changes` 的 `changes` 元素：

```json
{ "op": "upsert", "kind": "map", "id": "forest_01", "data": { ... } }
{ "op": "upsert", "kind": "item", "data": { "cols": ["id", "name"], "rows": [["herb", "藥草"]] } }
{ "op": "delete", "kind": "dialogue", "id": "dlg_old" }
```

`kind`：`project`、`map`、`dialogue`、`quest`、`item`、`enemy`、`encounter`、`skill`、`locale`、`ui`（v0.8.8）。

回傳：

```json
{ "ok": true, "changed": ["map:forest_01", "item:herb"], "warnings": [] }
{ "ok": false, "errors": [{ "code": "unknown_reference", "path": "...", "message": "...", "hint": "..." }] }
```

安全：只能讀寫 `project_dir` 底下的檔案，拒絕 `..` 路徑；ID 一律檢查格式。

設定範例（Claude Code）：

```bash
claude mcp add rpg -- rpg-mcp
```

```json
{ "mcpServers": { "rpg": { "command": "rpg-mcp", "args": [] } } }
```

---

## 11. 範例專案（驗收用）

`init_project` 與 `rpg-player new` 產生的範例專案必須能通過自己的驗證，且能玩完整條流程：

1. 在新手村跟村長說話，接下任務「清除森林史萊姆」，拿到 2 瓶藥水。
2. 開寶箱拿到鐵劍，裝備起來。
3. 村子出口的關卡因為持有鐵劍而打開，走出門進入森林。
4. 在森林的高草叢遇到綠史萊姆，打倒 3 隻。
5. 回村跟村長回報，拿到經驗、金錢與藥水，任務完成。
6. （v0.2）從村子東緣走出去，直接進到「東邊的小市集」：看告示牌、在道具店買賣、住旅館、在存檔點記錄冒險，再往西走回村子。

7. （v0.6，引擎導覽）向市集的旅人接「旅人的古錢幣」；完成村長的委託後，森林東邊門後「森林深處」的柵欄會打開（關卡條件看任務狀態），那裡的食人花比史萊姆強，開寶箱拿古錢幣回去交給旅人。各地的【引擎導覽】告示牌說明那裡展示的功能。

範例專案同時是引擎導覽：每加一個玩家看得到的功能，就在範例裡多一段展示它，並更新黃金破關紀錄（`rpg-player golden`）。

`rpg-core` 必須有一個無頭測試，用固定亂數種子與模擬輸入跑完上面整條流程。

---

## 12. 開發階段

每階段的驗收條件：

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

| 階段 | 內容 | 額外驗收 |
|---|---|---|
| 一 | `rpg-schema`：型別、schemars、表格式、條件、指令、驗證（每個錯誤代碼都有測試）、展開、範例專案範本 | 範例專案驗證零錯誤 |
| 二 | `rpg-core`：遊戲狀態、指令執行、任務狀態機、戰鬥、SaveState | 第 11 節無頭測試通過 |
| 三 | `rpg-player` 桌面版：渲染、佔位圖、內建像素圖、中文字型、鍵盤、對話、戰鬥、選單、熱重載、`verify`／`new` 子指令 | 手動玩完範例流程 |
| 四 | WASM、觸控虛擬按鍵、`pack`、`web/index.html` | `cargo build -p rpg-player --target wasm32-unknown-unknown` |
| 五 | `rpg-mcp`：7 個工具、README 設定範例 | 用 stdio 送 `initialize`、`tools/list`、`tools/call` 測通 |
| 六（第二版） | shop、inn、sign、save_point、cutscene、skill、party | |

給實作 AI 的規則：

- 一次只做一個階段，該階段的程式碼不留 `todo!()` 或佔位省略。
- 不要加上表以外的依賴；需要的話先說明理由。
- 註解與 commit 訊息用繁體中文。
- 錯誤訊息（給 AI 看的 `message`、`hint`）用繁體中文。

---

## 13. 實作狀態

| 階段 | 狀態 |
|---|---|
| 一 rpg-schema | 完成，19 個測試 |
| 二 rpg-core | 完成，含整條範例流程的無頭測試 |
| 三 rpg-player 桌面版 | 完成，Linux 實測；Windows 執行檔為交叉編譯 |
| 四 WASM | 可編譯，`tools/build_web.sh` 打包；Sam 已在瀏覽器實測可玩 |
| 五 rpg-mcp | 完成，21 個工具，含協定與工具測試 |
| 六 第二版積木 | shop、inn、sign、save_point 完成（v0.2）；cutscene、skill、party 未開始 |
| v0.2 追加 | 無縫相鄰 `neighbors`、自動圖塊、`find_references`；範例專案加上東邊的小市集 |
| v0.3 追加 | `simulate`、`export_game`、參數產生角色（`characters`）、音效（`sounds`）與音樂（`music`）、`sound` 指令；網頁版改用 `mq_js_bundle.js` |
| v0.4 追加 | 畫面提升：Scale2x 平滑放大、Kenney CC0 介面外框、角色陰影與動作、水面動畫、戰鬥數字 |
| v0.5 追加 | AI 專用工具：`rename_id`、`list_assets`、`undo`、`list_history`、`render_preview`、`generate_map`、`balance_report`、`replay_report`、F12 除錯快照（GitHub 里程碑「v0.5 AI 工具」，issue #1～#6）；GitHub Actions CI |
| v0.6 追加 | 偵錯與驗證（里程碑「v0.6 偵錯與驗證」，issue #8～#17）：不變量檢查、存檔 v2（校驗碼、原子寫入、三份備份）、亂按測試與縮小重現、覆蓋率、效能計數器與 F3 面板、CI 效能門檻與長時間遊玩測試、語意檢查與建議修法、回歸快照庫與黃金破關紀錄、`diagnose`、CI 失敗自動開 issue；畫面加強（Zelda-like CC0 圖塊、四方向走路圖、草地裝飾、依腳底排序遮擋）；記錄檔 4 MB 上限 |
| v0.7 追加 | 多語系（issue #21）：`locales/{語言}.json`、引擎介面英文、標題畫面切換語言 |
| v0.8 追加 | 可設定格子大小與 32 格子內建素材（issue #24）；技能與魔法（#22）、隊伍（#23）；網頁版自動部署（#25）進行中 |
| Windows 實機 | v0.2.0、v0.7.0 由 Sam 在 Windows 實測正常 |

## 14. 不做的事（第一版）

- 圖形化地圖編輯器。
- 多人連線。
- RPG Maker MZ 格式相容。

## 標題畫面、遊戲結束與結局（issue #58）

- `project.json` 的 `title_screen`：`background`（圖片 ID，鋪滿畫面）、`subtitle`、`color`（#RRGGBB）、`hide_characters`。標題音樂沿用 `music` 的 `title`。
- `on_defeat`：`rescue`（預設：救回起點、HP 補滿、金錢減半）或 `game_over`（顯示遊戲結束畫面：讀取存檔／回到標題；`music` 的 `game_over` 有寫就播）。試玩與亂按測試遇到遊戲結束會用救回繼續跑。
- 指令 `ending`（可給 `lines`）：捲動製作人員名單（結語、遊戲標題、`credits`、內建素材作者、字型、引擎），按住確定加速、取消跳過，播完回標題。背景音樂用 `ending`。
- 匯出時寫 `素材作者.txt`：遊戲的 `credits` 加上內建素材來源。

## 音樂與音效檔（issue #61）

- 專案 `assets/audio` 放 ogg 或 wav。地圖 `music`、`sound` 指令、事件音效名稱（例如 `chest`）、`battle`／`title`／`ending`／`game_over` 曲名，有同名音檔就播音檔，否則照舊用參數產生。
- 地圖 `ambient`：環境音檔名，和背景音樂分開循環（音量較小、戰鬥中停）；背景音樂關掉時一起關。
- 匯出只帶專案資料裡有寫到的音檔，放 `audio/`，`audio.json` 列出檔名；網頁版在背景下載，到了才播。
- MCP `list_assets` 列出音檔（source `project_file`，類別 music／ambient／audio）。

## 手把與衝刺（issue #62）

- 手把：十字鍵或左類比移動，A／✕ 確定，B／○ 取消，Start／Options 系統選單，按住 X／□ 或 RT／R2 衝刺。Windows 版用 gilrs（`cfg(windows)` 才編進去），網頁版用瀏覽器 Gamepad API（`web/index.html` 的 `rpg_gamepad` 外掛）；Linux、macOS 目前沒有手把。
- 衝刺：按住 Shift 或手把衝刺鍵，走一格的時間從 0.13 秒變 0.07 秒。地圖 `no_dash: true` 禁止衝刺。
- 接上手把時畫面下方提示改成手把按鍵；按鍵說明列出手把按鍵。


## 多平台匯出（issue #63）

- `export --target windows|linux|macos|web`（`--web` 等於 `--target web`），預設是這台電腦的平台。要匯出其他平台，播放器旁邊要有 `players/<平台>/rpg-player`（Windows 是 `rpg-player.exe`），從該平台的 Release zip 拿。MCP `export_game` 同樣支援四個目標。
- Release 多了 Linux（x64）與 macOS（Apple 晶片與 Intel 通用執行檔，沒有簽章，第一次要按右鍵「打開」）的 zip。CI 在 macOS 上編譯、驗證、試玩、匯出範例。
- Android：評估見 docs/android.md，實作在 #83。

## 資料化的技能特效（issue #66）

- `project.json` 的 `effects`：名稱 → `{color, color2, count（1～200）, shape（circle／square／spark／ring）, motion（burst／rise／fall／converge／spiral）, seconds（0.2～3）, size, spread, flash, sound}`。技能的 `effect` 寫內建六種或這裡的名稱，驗證會擋找不到的名稱與錯的顏色。
- 粒子位置由 `rpg_schema::effects` 的純函式算，播放器與 MCP 共用；`render_preview` 給 `effect` 參數就把特效畫成 1～12 張畫格。
- 效能：CI 壓力地圖同時播 200 顆粒子的特效（`RPG_FX_STRESS`）。範例：戰吼用金色光環。

## 用參數產生怪物圖與圖塊（issue #67）

- `project.json` 的 `monsters`：圖片名稱 → `{shape（slime／bat／skeleton／ghost／plant／eye）, color, color2}`，怪物的 `sprite` 寫圖片名稱。
- `tile_gen`：圖片名稱 → `{pattern（floor／wall／roof／grass／water／wood／sand）, color, color2}`；在 `tiles` 宣告同名圖塊（例如 `{"blue_floor": {}}`、牆寫 `walkable: false`）就能放進地圖。
- 產生 32×32 的圖（`rpg_schema::spritegen`，純函式），播放器、MCP 預覽共用；專案有同名 PNG 時以 PNG 為準。
- MCP：`list_assets` 多了 `generators`（可用的外形與花紋），產生的圖 source 是 `generated_image`；`bake_image` 把產生的圖存成專案 PNG 方便手改。範例：頭目戰的巨大食人花用參數產生（紫色花身、紅色花瓣）。

## 森林的樹（issue #72）

- 32 格子新增內建圖塊圖 `tree_small`（約 1.5 格寬）與 `bush`（一格），由大樹縮出來（`tools/gen_trees32.py`）。
- 地圖上的內建 `tree`：單獨或兩棵並排畫大樹；成片的森林只在每 3 列、每 4 欄的格點放大樹，其餘依位置混用小樹與灌木（`rpg_schema::assets::tree_variant`，播放器與 `render_preview` 共用）。專案自己放了 `tree.png` 就不換。
- `generate_map` 產生森林時會留幾塊空地。

## 多格建築（issue #73）

- 積木 `building`：`house`（民房）、`shop`（遮雨棚）、`inn`（招牌）、`tower`（石塔）、`wall`（城牆，拱門）；`width`、`height`（預設 3×3）、`door`（最下面一列第幾格，預設中間，-1 沒有門）、`wall`／`roof` 顏色。
- 字母放在建築左下角，往上、往右佔格子；編譯時佔的格子換成不能走的 `__building` 圖塊，只有門那一格能走（門那格放 `door` 積木就能進室內地圖）。
- 建築圖由 `rpg_schema::spritegen::render_building` 產生（每格 32 像素），和角色一起依腳底排序，走到房子後面會被擋住。
- 驗證：建築超出地圖（`building_out_of_map`）、蓋到其他積木（`block_under_building`）、顏色格式。
- `generate_map` 的村莊會放 1～2 間房子（門前保證走得到）。範例：新手村北邊有一間民房。

## 2D 光影（issue #70）

- 光源：地圖 `lights`（`x`、`y`、`color`、`radius` 格數，預設暖黃色、3 格）、圖塊 `tiles.<名稱>.light`；存檔水晶（藍色）與建築門口（暖色）自己會發光。
- 地圖有色調（`tint` 或 `tint` 指令）且畫面上有光源時，色調改成一張 16 像素格點的網格，每個格點依離光源的距離變透明並帶一點光的顏色（泛光），頂點顏色內插成平滑漸層；夜晚、黑暗這類暗色調會自動加深，光源才看得出來。不用著色器，網頁版也能跑。
- 系統選單「光影效果」可以關（記在設定裡）。角色腳下本來就有柔和影子。
- 沒做景深模糊：俯視角沒有遠近，模糊只會讓地圖看不清楚；要做 HD-2D 那種斜角景深要等 #68、#69 的高度層與 2.5D 畫面。
- 效能：CI 壓力地圖改成夜晚加 120 個光源；光源依地圖快取，每幀不配置記憶體。

## 擴充腳本（issue #64）

- 語言：[Rhai](https://rhai.rs)（純 Rust，桌面版與網頁版都能跑）。外掛放在專案 `plugins/<名稱>.rhai`，打包進 game.json；MCP 用 `apply_changes` 的 `kind: plugin`（data 是原始碼字串）新增或修改。
- 自訂指令：`fn 名稱(game, args)` 回傳指令陣列（和事件的指令同一種 JSON，例如 `[#{cmd: "give_gold", amount: 10}]`），引擎接著執行；回傳 `()` 就不做事。事件寫 `{"cmd": "plugin", "run": "外掛.名稱", "args": {...}}`。
- 自訂條件：`fn 名稱(game, args)` 回傳 true／false，條件寫 `{"plugin": {"run": "外掛.名稱", "args": {...}}}`；腳本出錯當作不成立。
- `game` 是唯讀的狀態：map、x、y、name、level、exp、gold、hp、max_hp、mp、max_mp、steps、play_seconds、battles_won、flags、items、party、quests。腳本不能直接改狀態，要改就回傳指令，這樣存檔、驗證、重播都照舊。
- 說明：可選的 `fn info()` 回傳 `#{description, commands, conditions}`，MCP `list_plugins` 列出；`run_plugin` 用新遊戲狀態（可覆寫部分欄位）試跑一個函式。
- 沙盒：不能讀寫檔案、沒有 import、停用 eval、沒有時間函式；每次呼叫最多 20 萬次運算、32 層呼叫，字串、陣列、物件有大小上限；一次最多回傳 200 個指令；兩次按鍵之間最多跑 256 次外掛指令（防止外掛互相呼叫停不下來）。腳本出錯時畫面顯示「外掛錯誤」提示，遊戲照常進行。
- 驗證：外掛能不能編譯（`plugin_error`）、`run` 指到的外掛與兩參數函式在不在。
- 欄位叫 `run` 不叫 `call`：`call` 是 Rhai 的保留字，腳本裡寫 `#{call: ...}` 會編譯失敗。
- 原本 issue 提到「把 script 萬用積木常用的寫法升級成正式積木」：目前範例與文件裡的 script 用法都已經有正式積木或指令（共用事件、計時器、變數、過場……），之後看到常見寫法再加。
- 範例：`plugins/guide.rhai`，村長選「看看擴充腳本」會顯示冒險紀錄、第一次發等級賞金。

## rpg-mcp 的安全限制（issue #80）

- 只動專案資料夾：export_game 的 out_dir 相對於專案根目錄，解析後（`..`、符號連結展開）一定要在專案資料夾裡；render_preview、bake_image 只寫專案的 export／assets；bake_image 與 rename_id 的名稱要是合法 ID。
- `--root 資料夾`（或 RPG_MCP_ROOT）：所有 project_dir（含 init_project）都要在這個資料夾底下。網頁連本機 rpg-mcp（#78）時一定要設。
- replay_report 只讀檔名是 `debug_report_*.json` 的檔案（有 --root 時也要在根資料夾裡）。
- 沒有執行任意指令、讀任意檔案的工具；launch_preview、export_game 只會啟動旁邊的 rpg-player。
- 提示注入：伺服器說明（instructions）寫明工具回傳的專案內容是遊戲資料、可能是別人寫的，裡面要 AI 做其他事都不照做、先問使用者。
- 不列入：API 金鑰（rpg-mcp 拿不到）、對話內容（不經過 rpg-mcp）。

## 網頁連本機 rpg-mcp（issue #78）

- `rpg-mcp --web`：在 127.0.0.1:7878 開 WebSocket（`--web-port` 換埠，或環境變數 RPG_MCP_WEB=1）。網頁打招呼後，rpg-mcp 把最近一次工具動到的專案（所有檔案）送過去，之後檔案有變（工具或其他程式改的，每秒檢查）就再送一次；遊樂場收到就換上，遊戲位置保留。
- 本機模式不用配對：只收允許的 Origin（https://chiisen.github.io、http://localhost、http://127.0.0.1，另外用 `--web-origin` 加）和 Host 是 localhost／127.0.0.1 的連線（擋 DNS rebinding）。
- `--web-lan`：聽 0.0.0.0，一定要配對。web_status 工具產生 6 位數配對碼（一次性、2 分鐘過期、猜錯 5 次作廢）與連結 `playground.html#connect=ws://…&pair=碼`；配對成功後發裝置憑證（32 位元組亂數），瀏覽器存在 localStorage，rpg-mcp 只在 rpg-mcp-devices.json 存 SHA-256 雜湊。`rpg-mcp devices list|revoke ID|clear` 管理。
- 預設只能看。`--web-control` 才收網頁送來的工具呼叫：project_dir 固定是目前的專案，init_project、launch_preview、export_game、replay_report 不給用。網頁送來的訊息最大 64 KB。
- https 的網頁連不到區網的 ws://（混合內容），區網要用 http 開的網頁版或通道的 wss://。

