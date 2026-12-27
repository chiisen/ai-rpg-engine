# 32 格子素材來源（LPC Revised、CraftPix.net）

`tile_size` 設成 32 或 48 時用的內建圖。除了敵人（見最後一節），全部切自 **LPC Revised**：
https://github.com/ElizaWy/LPC

- 授權：**OGA-BY 3.0**（https://opengameart.org/content/oga-by-30-faq）。可以免費商用、可以改，但要標註作者。
  Hyptosis 的作品原本是 CC-BY 3.0，作者同意改用 OGA-BY 3.0 釋出。
- 作者：Eliza Wyatt (DeathsDarling)、Lanea Zimmerman (Sharm)、Stephen Challener (Redshrike)、
  Johannes Sjölund (Wulax)、BlueCarrot16、BenCreating、Durrani、YuriNikolai、Craftpix.net、
  Hyptosis、Demetrius、Thecilekli。
- 每張原始圖的作者與修改紀錄在 `credits/` 資料夾（從 LPC Revised 原樣複製的 Credits.txt）。
- 切圖方式：`python3 tools/import_lpc.py <LPC-main 資料夾>`（原始素材約 500 MB，不放進這個 repo）。

| 圖片 | 從哪裡來 |
|---|---|
| tiles/grass、grass_v1～v3、dirt、sand、water、grass_edge、water_edge | Terrain/terrain_summer.png |
| tiles/grass_tall | Terrain/plants_summer.png（疊在草地上） |
| tiles/tree | Terrain/trees_summer.png（樹加影子） |
| tiles/tree_small、bush | 由 tiles/tree 縮小再對回原本的調色盤（`tools/gen_trees32.py`，issue #72） |
| tiles/rock、decor_rock_a～b | Terrain/Rocks, Grasslands.png |
| tiles/decor_flower_a～d | Terrain/wildflowers_summer.png |
| tiles/wall | Structure/Walls/Brick Wall A.png |
| tiles/floor_wood、floor_stone | Structure/Floor/Wood Floor A.png、Tile B.png |
| tiles/bridge | Structure/Bridges/Wood Bridge A - Rails.png |
| sprites/door | Structure/Doors/32x64px Doors/15 Panel Door A.png（門板下半） |
| sprites/gate_closed | Structure/Fences/Plain Fence A.png |
| sprites/chest_closed、chest_open | Objects/Furniture/Chest.png |
| sprites/hero、npc_elder、npc_villager、npc_merchant、npc_innkeeper、npc_traveler | Characters 的身體、頭、眼睛、髮型、衣服、褲子、鞋子分層合成（站立取 Idle.png 第 0 格，走路取 Walk.png 第 2、4、6 格） |

## 敵人（CraftPix.net）

| 圖片 | 從哪裡來 |
|---|---|
| sprites/enemy_slime | CraftPix.net 2D Game Assets「Top-Down RPG Slime Creatures Pixel Art」（https://opengameart.org/content/top-down-rpg-slime-creatures-pixel-art），Idle 第 0 格 |
| sprites/enemy_plant | CraftPix.net 2D Game Assets「Pixel Predator Plant Mob Character」（https://opengameart.org/content/pixel-predator-plant-mob-character），Idle 第 0 格 |

- 授權：**OGA-BY 3.0**，作者 CraftPix.net 2D Game Assets（https://craftpix.net）。切圖方式：`python3 tools/import_craftpix.py <slime1 資料夾> <plant 資料夾>`。

在你的遊戲裡用這些圖時，請在遊戲的製作名單或說明裡寫上上面的作者與 LPC Revised 的網址。

## 程式繪製（本專案）

| 圖片 | 從哪裡來 |
|---|---|
| sprites/sign、save_crystal、boat | `tools/gen_sprites32.py` 依 LPC 的描邊與陰影風格繪製（issue #71），跟引擎同授權（MIT／Apache-2.0），不需要標註 |
