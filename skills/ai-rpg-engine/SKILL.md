---
name: ai-rpg-engine
description: 用 ai-rpg-engine 的 rpg MCP 工具做 2D RPG（地圖、NPC、任務、戰鬥、商店、技能、隊伍、多語系）。使用者要做或修改 RPG 遊戲、關卡、任務、對話，或提到 rpg-mcp、slime_quest、game_data 時使用。
---

# 用 rpg MCP 做 RPG

ai-rpg-engine 沒有編輯器：你用 MCP 工具寫 JSON「積木」，引擎負責展開、驗證、熱重載。
rpg MCP 連上時會給一份使用指引（工具說明與 instructions），這份 skill 補的是**做一個關卡的完整步驟、常見錯誤和做完要跑的檢查**。

## 開始之前

1. 確認專案資料夾（裡面有 `game_data/`）。沒有就 `init_project` 建立範例，範例本身就是引擎導覽，可以照著改。
2. `get_summary` 看全貌：地圖、NPC、任務、道具、怪物、技能、夥伴、哪些 ID 已經用掉。
3. 要改什麼就 `read_entry` 讀那一筆，不要憑記憶寫欄位；不確定欄位用 `get_schema`。
4. 想讓使用者邊做邊看，用 `launch_preview` 開視窗，之後每次寫入都會熱重載。

## 做一個新區域的步驟

1. **地圖**：`generate_map` 產生草稿（village、forest、cave），或自己寫 ASCII grid。每個字元都要在 `legend` 定義；字串是圖塊，物件是積木（一個物件只能有一個積木鍵）。
2. **連接**：用 `door`（傳送到另一張地圖的 spawn）或 `neighbors`（無縫相鄰）。neighbors 兩邊都要寫，A 的 east 是 B、B 的 west 是 A。
3. **人物與對話**：`npc` 積木的 `talk` 指到 `dialogues.json` 的對話 ID；對話用 `choices` 分支，選項的 `do` 是指令陣列。對話的 `speaker` 和 NPC 的 `name` 寫一樣，頭像就會自動出現；重要對話用 `bust` 放立繪，每句換圖換表情。重要的道具名或地名可以用 `{color:red}…{/color}` 標色、`{icon:道具ID}` 加圖示，翻譯時控制碼要原樣保留。想讓村子熱鬧一點，NPC 加 `movement`（`random` 隨機走、`patrol` 巡邏）；必經的窄路別放會走動的 NPC。
4. **任務**：`kind=quest`，寫 giver、offer、in_progress、turn_in、objectives（defeat／collect／talk 與 count）、rewards。**offer 對話不要寫 choices**，引擎會自動加「接受／拒絕」。
5. **戰鬥**：`encounter_zone` 指到遇敵組合（可以給陣列，隨機挑一組），組合裡寫怪物 ID，最多 4 隻同時出場；怪物、道具、技能、遇敵都可以用表格式 `{cols, rows}` 一次寫多筆。技能可以用 `inflict` 附加中毒、麻痺、睡眠；有會下毒的怪，記得在商店放解毒的道具（`cures`）。想要戰棋，遇敵組合加 `"tactics": true`，用 `field` 畫戰場（`.` `T` `#` `~` `a` `e`），怪物的 `move`、`range` 決定走多遠、打多遠；`field` 要讓我方走得到敵方，驗證會檢查。
6. **商店、旅館、告示牌、存檔點**：`shop`、`inn`、`sign`、`save_point` 積木。
7. **過場劇情**：地圖檔的 `cutscenes` 在進入地圖時自動播放（預設只播一次），用 `move`（path 寫 U、D、L、R）、`face`、`camera`、`fade`、`wait` 加上 `say` 演出。NPC 走完會留在新位置，要回原位就再走回去。
8. **載具**：legend 寫 `vehicle` 積木（預設是小船，`on` 列出能走的圖塊，預設 water），玩家面向它按確認坐上去，往陸地走就下船。要做只有坐船到得了的地方，就把寶箱或出口放在水中央的小島上；`simulate` 會自己坐船去拿。
9. **介面外觀**：使用者想改顏色、字大小、對話框位置時，用 `apply_changes` 的 `kind=ui`，不用改程式。
10. **開關與條件**：`gate` 的 `open_when`、NPC 的 `hidden_when`、對話與指令的條件（flag、has_item、quest、in_party、var 搭配 at_least／below／equals、gold、level）。要計數就用 `set_var`（add／sub），對話用 `{var:名稱}` 顯示；機率事件用 `random` 指令。好幾個地方要做同一串事（發獎勵、播同一段劇情），寫成共用事件（`kind=common_event`）再用 `call` 呼叫。讓玩家取名用 `input_name`（中文名字放 `suggestions`），輸入密碼或數量用 `input_number` 存進變數；限時事件用 `timer`（`seconds` 加 `on_end`，`action: stop` 停掉）。演出可以加 `shake`、`flash`、`tint`（傍晚、夜晚）、`weather`（雨、雪、霧），地圖檔也能直接寫 `weather` 和 `tint`。CG 與標題卡用 `show_picture`／`move_picture`／`hide_picture`（圖片放 assets/pictures，演出結束記得 hide）。屋頂、拱門這類要擋住角色的東西放在地圖的 `overlay` 上層（和 grid 同大小，只放圖塊，不影響通行）。梯子、草叢、傷害地板是圖塊屬性（project.json 的 tiles：`ladder`、`bush`、`damage`）；要「走進某一塊地方就發生事情」或換遇敵組合，用地圖的 `regions`／`region`。戰鬥背景會依地形自動挑，要指定就寫遇敵組合的 `background`；想要側視戰鬥就在 project.json 寫 `battle_view: side`。時間制戰鬥寫 `battle_mode: time`，用 `agility` 調整誰比較常行動（頭目可以設快一點）。怪物設 `elements` 弱點讓玩家有策略（例如史萊姆怕火），技能用 `element` 和 `buff`（kind=buff）。角色定位用職業（project.json 的 `classes`，kind=class）：成長、職業技能、可裝備種類；盾、頭盔、飾品用道具的 `slot`。頭目戰用怪物的 `actions`（行動模式）和遇敵組合的 `events`（台詞、援軍、換階段）。破關時用 `ending` 指令播製作人員名單（project.json 的 `credits` 寫製作人員）；標題畫面用 `title_screen` 換背景與副標題；想要硬派一點就把 `on_defeat` 設成 `game_over`（全滅顯示遊戲結束，玩家要讀檔）。有現成的音樂或音效（ogg／wav）就放 assets/audio，地圖 `music`、`sound` 指令寫檔名即可；風聲、雨聲寫地圖的 `ambient`。玩家可以按住 Shift 或手把鍵衝刺，不適合的地圖寫 `no_dash: true`。想要特別的技能特效就在 project.json 的 `effects` 寫粒子參數（顏色、數量、形狀、動法、秒數、音效），技能 `effect` 寫名稱，再用 `render_preview` 的 `effect` 看幾張畫格確認。沒有合適的怪物圖或地板、牆、屋頂配色時，用 project.json 的 `monsters`（外形加顏色）和 `tile_gen`（花紋加顏色）產生，`list_assets` 的 generators 列出可用參數；要手改就 `bake_image` 存成 PNG。村莊要有房子就用 `building` 積木（字母放左下角，門那一格放 door 接室內地圖），驗證會擋超出地圖或蓋到其他積木。夜晚或洞窟的氣氛：地圖 `tint: night`（或 `dark`）加上 `lights` 光源，火把、窗戶這類圖塊可以在 `tiles` 寫 `light`。現成指令做不到的規則（依等級算獎勵、複雜條件）就寫擴充腳本：`plugins/<名稱>.rhai`（Rhai 語言，`kind=plugin`），事件用 `plugin` 指令的 `run: "外掛.函式"` 呼叫、條件用 `plugin`；腳本只看 `game` 狀態、回傳指令陣列或 true／false，寫完用 `run_plugin` 試跑，`list_plugins` 列出外掛提供的指令。音檔一定要確認授權（CC0 或可散佈），來源記在專案的 CREDITS。對話文字可以用 `{color:red}…{/color}`、`{icon:道具ID}`、`{wait:0.5}`、`{speed:fast}`。
11. 一次把相關的改動放進同一個 `apply_changes`；同一批裡的順序不重要，驗證看的是合併後的結果。

## 做完一定要跑的檢查

依序跑，前一步有錯先修：

1. `validate`：錯誤會擋下寫入；警告也要看（`neighbor_one_way`、`item_no_source`、`translation_missing`……）。
2. `diagnose`：總檢查（自動試玩、亂按測試、覆蓋率、語意檢查），資料問題會自動修，可以 `undo`。
3. `simulate`：讓 AI 自動試玩到目標，看 `goal_reached`；沒破關看 `stuck` 列出的關著的關卡、鎖住的門、走不到的寶箱。
4. `balance_report`：每隻怪的建議等級與勝率；新區域的怪不要比玩家到達時的等級強太多。
5. `render_preview`：把地圖畫成 PNG 看一眼排版。
6. 給使用者試玩：`launch_preview`，或 `export_game` 匯出 Windows／網頁版資料夾。

## 常見錯誤

- **改名或刪除前沒查引用**：先 `find_references`，改名用 `rename_id`，會連引用、地圖檔名、圖片一起改。
- **ID 打錯**：所有引用都是字串 ID，寫錯會出現 `unknown_reference`，照錯誤訊息裡的建議修。
- **legend 用了多字元的鍵**：地圖格子一格一個字元。
- **任務拿不到東西**：collect 的道具要有來源（寶箱、商店、怪物掉落），不然會有 `item_no_source`。
- **相鄰地圖對不起來**：兩張地圖走出去的那一列要能走，對方的同一列也要能走。
- **翻譯漏掉**：專案有 `locales/en.json` 時，新加的文字要用 `kind=locale` 補翻譯；原文照常寫中文。
- **寫壞了**：`list_history` 看最近的寫入，`undo` 復原。

## 範例：加一位會給任務的 NPC

1. `read_entry` 讀要放 NPC 的地圖。
2. `apply_changes` 一次寫：地圖 legend 加 `"H": {"npc": "hunter", "name": "獵人", "talk": "dlg_hunter"}` 並在 grid 放 H；對話 `dlg_hunter`；任務 `q_wolf`（giver hunter，objectives `[{"defeat": "wolf", "count": 3}]`，rewards）；怪物 `wolf`；遇敵組合與森林地圖的 `encounter_zone`。
3. `validate` → `simulate`（目標 all_quests）→ `balance_report`。

更完整的格式說明在 repo 的 SPEC.md。
