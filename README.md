# ai-rpg-engine

**English** | [繁體中文](README.zh-TW.md)

[![CI](https://github.com/chiisen/ai-rpg-engine/actions/workflows/ci.yml/badge.svg)](https://github.com/chiisen/ai-rpg-engine/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license-and-asset-credits)
[![Play in browser](https://img.shields.io/badge/play-in%20browser-brightgreen.svg)](https://chiisen.github.io/ai-rpg-engine/)

**▶ Watch the intro video (Traditional Chinese): https://youtu.be/ElGcKlh7Svk**

[![Intro video (Traditional Chinese): build a 2D pixel RPG through conversation with the open-source Rust × MCP engine ai-rpg-engine](https://img.youtube.com/vi/ElGcKlh7Svk/maxresdefault.jpg)](https://youtu.be/ElGcKlh7Svk)

**▶ Play the sample game in your browser: https://chiisen.github.io/ai-rpg-engine/** (arrow keys or mouse clicks to move, Space to talk, Esc for the menu, F5 to save in the browser; rebuilt automatically on every push to main).

**✎ Playground: https://chiisen.github.io/ai-rpg-engine/playground.html** edit the game's JSON next to the running game and see changes at once (your edits stay in your browser; download them as a zip). The "MCP 工具台" (MCP console) button runs rpg-mcp tools such as get_summary, apply_changes, generate_map and simulate right in the browser, the same calls an AI makes locally. You can also drag a `game_data` folder, a zip or an exported `game.json` onto the game to play your own project; nothing is uploaded.

**⏵ Replay: https://chiisen.github.io/ai-rpg-engine/replay.html** watch a recorded session of Claude adding a quest through rpg-mcp, tool call by tool call, while the game on the right follows along. No API key needed.

**⬇ Download the Windows, Linux and web builds: [Releases](https://github.com/chiisen/ai-rpg-engine/releases/latest)** (the quick-start guide inside is in Traditional Chinese).

An **AI-first** 2D RPG engine and MCP server, written in Rust.

There is no editor. You describe the game to an AI agent (for example Claude Code), and the agent builds it through MCP tools out of high-level **blocks**: NPCs, chests, doors, encounter zones, gates, quests, shops, inns and more. The engine expands the blocks, validates every change, renders the game and hot-reloads the running window. The full design is in [SPEC.md](SPEC.md) (Traditional Chinese).

| Title | Village | Battle |
|---|---|---|
| ![Title](docs/screenshots/title.png) | ![Village](docs/screenshots/village.png) | ![Battle](docs/screenshots/battle.png) |
| **Dialogue** | **Menu** | **AI adds an NPC over MCP, the window hot-reloads** |
| ![Dialogue](docs/screenshots/dialogue.png) | ![Menu](docs/screenshots/menu.png) | ![Hot reload](docs/screenshots/hot_reload.png) |
| **Market (seamless neighbors, autotiles)** | **Shop** | **Save point** |
| ![Market](docs/screenshots/market.png) | ![Shop](docs/screenshots/shop.png) | ![Save point](docs/screenshots/save_point.png) |
| **Character generated from parameters** | | |
| ![Generated character](docs/screenshots/character.png) | | |

> The game can switch between English and Traditional Chinese on the title screen (Language option). Your own projects can be written in any language and translated with `locales/{lang}.json`.

## Why AI-first

- **Data an AI writes correctly**: JSON with JSON Schema generated from the Rust types, ASCII maps with a legend, tables for items and enemies, string IDs everywhere.
- **Every write is validated** against the merged result. A broken change is rejected as a whole, with the exact path and a fix hint, so the agent can correct itself.
- **Tools that replace the editor**: rename with references, undo, map previews as PNG, map generator, balance report.
- **RPG depth**: skills and MP, enemy skills, and companions who join the party (`join_party`) and fight in turn order. The sample's apprentice mage Lina joins you in the market.
- **Pick your grid**: `tile_size` 16, 32 or 48 in `project.json`. The sample uses 32×32 art from LPC Revised, with quarter-tile autotiling for shores and grass edges.
- **The agent can test its own work**: `simulate` plays the game headlessly to the goal, `fuzz` presses random keys to find crashes and broken state, `coverage` lists what was never reached, and `diagnose` runs everything at once and auto-fixes data problems.

## Play in three steps (Windows)

1. Get `ai-rpg-engine-windows-x64.zip` (or build from source, below) and unzip it anywhere, for example `D:\tools\ai-rpg-engine`.
2. Double-click `rpg-player.exe`. The built-in sample game "Slime Quest" (史萊姆討伐) starts.
3. Talk to the village elder, open the chest and equip the iron sword, fight three slimes in the forest, then report back.
4. Walk out of the village's east edge to reach the market seamlessly: buy and sell at the shop, rest at the inn, save at the crystal.
5. The sample doubles as an engine tour. Take the "Ancient Coin" quest from the traveler in the market and head to the deep forest. The 【引擎導覽】 signs explain the feature shown in each area.
6. Lina, the apprentice mage in the market, can join your party. Party members take turns in battle: the hero knows Power Strike, Lina knows Fireball and Heal (in the Esc menu, Left/Right switches members).
7. Battles can have up to four enemies (pick a target with Left/Right). The screen shows each enemy's next move, Guard halves damage, and poison, paralysis and sleep wear off after the battle. The Man-Eater in the deep forest uses Poison Powder; Antidotes are sold in the market.
8. The first time you enter the market, a short cutscene plays (press any key to fast-forward). Dialogue shows the speaker's portrait, and Lina has a large standing picture. Colors, font size and layout can be changed in `project.json` (`ui`).
9. A lake in the deep forest hides an island with a chest: face the boat and press Confirm to sail, then walk toward the shore to get off. The guard captain in the market offers a practice match on a tactical grid: move first, then attack adjacent enemies; woods cut the damage you take, and the Man-Eater hits from two squares away.

Controls: arrow keys or WASD to move, Space / Enter / Z to confirm, Esc / X for the menu, Tab or the Settings button (top right) for the system menu (save, load, sound effects and music on/off, controls), F5 save and F9 load (Windows), M mute, Shift+F2 toggle smooth scaling (Scale2x), Shift+F3 performance panel (FPS, frame time, memory), Shift+F12 save a debug snapshot. Click (or tap) a tile to walk there; click an NPC, chest or sign to walk over and interact; click to advance dialogue. Touch screens get on-screen buttons automatically. The web build saves to the browser (localStorage).

## Build games with an AI agent (Claude Code)

`rpg-mcp.exe` is the MCP server. Keep `rpg-player.exe` in the same folder, because `launch_preview` starts the game window from there.

```powershell
# Register the MCP server (use the folder you unzipped to)
claude mcp add rpg -- D:\tools\ai-rpg-engine\rpg-mcp.exe
```

Or add it to your project's `.mcp.json`:

```json
{
  "mcpServers": {
    "rpg": { "command": "D:\\tools\\ai-rpg-engine\\rpg-mcp.exe", "args": [] }
  }
}
```

Then ask Claude Code, for example:

> Use the rpg tools to create a new project in D:\games\my_rpg and open the preview window. Then add a cave north of the forest with a hermit NPC who gives a quest to collect 3 glowing mushrooms, dropped by bats in the cave.

Every write hot-reloads the open game window. A write with errors is not saved, and the agent gets the error location and a hint.

### Blocks

| Block | Example |
|---|---|
| NPC | `{ "npc": "elder", "name": "Elder", "talk": "dlg_elder" }` |
| Chest | `{ "chest": "sword_iron" }` |
| Door | `{ "door": "forest_01", "spawn": "from_village" }` |
| Spawn point | `{ "spawn": "default" }` |
| Encounter zone | `{ "encounter_zone": "enc_forest_slime", "rate": 0.15 }` |
| Gate | `{ "gate": "village_exit", "open_when": { "has_item": "sword_iron" } }` |
| Shop | `{ "shop": ["potion_hp", "leather_armor"], "name": "Shopkeeper" }` |
| Inn | `{ "inn": 10 }` |
| Sign | `{ "sign": "West to the village" }` |
| Save point | `{ "save_point": true }` |
| Vehicle (boat) | `{ "vehicle": "boat_1", "on": ["water"] }` |
| Script (escape hatch) | `{ "script": [{ "cmd": "toast", "text": "..." }] }` |

A map can also set `"neighbors": { "east": "meadow_01" }` to walk straight into the next map without a door. Water (`~`) and walls (`#`) draw their edges automatically.

### Multiple languages

Write the game in one language, then add translations as a plain table in `game_data/locales/en.json` (`{"source text": "translation"}`). Placeholders such as `{player}` are matched automatically. The agent can add translations with `apply_changes` (kind `locale`), and `validate` lists every untranslated line. The engine's own UI ships with English and Traditional Chinese.

### No art or audio needed

Describe characters and music with parameters in `project.json`, and the player generates sprites, sound effects and background music on the fly:

```json
"characters": { "npc_hermit": { "hair": "bald", "hair_color": "white", "outfit": "robe", "outfit_color": "purple", "accessory": "beard" } },
"music": { "town_peaceful": { "tempo": 96, "scale": "major", "root": "C4" } }
```

- Characters: 7 hair styles, 5 skin tones, 5 outfits, 13 colors and 5 accessories, with four-direction walking animation.
- Music: set a map's `music` to a track name. Names containing forest, cave or battle change the style.
- Sound effects: 15 built-in events (chest, door, battle, level up, purchase…), each can be overridden in `sounds`.

### MCP tools

| Tool | What it does |
|---|---|
| `init_project` | Create a playable sample project |
| `get_summary` | Compact index: maps, blocks, IDs, quests, error count |
| `read_entry` | Read one entry (map, dialogue, quest, item…) |
| `find_references` | Where an ID is used; check before renaming or deleting |
| `apply_changes` | Batch add / update / delete; validated as a whole, nothing is written on error |
| `rename_id` | Rename an ID together with every reference |
| `list_assets` | Available images, sounds and music, plus missing images |
| `render_preview` | Render a map to PNG without opening a window |
| `generate_map` | Draft village, forest or cave maps that are guaranteed walkable |
| `balance_report` | Win rates, recommended levels and warnings per enemy |
| `replay_report` | Load an F12 debug snapshot, replay it and inspect the state |
| `fuzz` | Random key presses to catch crashes and broken state, with minimized repro steps |
| `coverage` | Which maps, dialogues and chests were never reached |
| `undo` | Revert the last writes |
| `list_history` | List the write history |
| `diagnose` | Run every check at once and auto-fix data problems (undoable) |
| `validate` | Validate the whole project |
| `simulate` | Play headlessly to the goal and explain where it got stuck |
| `export_game` | Export a Windows, Linux, macOS or web build to share |
| `get_schema` | JSON Schema of one entry type |
| `launch_preview` | Open the game window |

## Command line

```powershell
.\rpg-player.exe                          # .\game_data → game.json → built-in sample
.\rpg-player.exe D:\games\my_rpg          # play a project (hot reload)
.\rpg-player.exe new D:\games\my_rpg      # create the sample project
.\rpg-player.exe verify D:\games\my_rpg   # validate only
.\rpg-player.exe simulate D:\games\my_rpg # auto-play until all quests are done
.\rpg-player.exe fuzz D:\games\my_rpg --seconds 30   # random-input testing
.\rpg-player.exe coverage D:\games\my_rpg            # coverage report
.\rpg-player.exe replay .\debug_report_1798254482.json   # replay an F12 snapshot
.\rpg-player.exe export D:\games\my_rpg D:\release\my_rpg            # Windows build
.\rpg-player.exe export D:\games\my_rpg D:\release\my_rpg_web --web  # web build
.\rpg-player.exe export D:\games\my_rpg D:\release\my_rpg_mac --target macos  # needs players\macos\rpg-player from the macOS zip
```

Custom images go in `assets\sprites\{name}.png` or `assets\tiles\{name}.png` at the project root and override the built-in ones. A missing image is drawn as a colored placeholder with its initials, so a game is playable without any art.

## Testing and debugging

- **Invariants** are checked after every step (HP in range, not inside walls, quests never go backwards).
- **Save files** use checksums, atomic writes and three rotating backups; a damaged save falls back to the latest good backup.
- **Regression snapshots** (`tests/regressions/`) and a **golden playthrough** (`tests/golden/`) are replayed on every `cargo test`.
- **CI** runs tests, clippy, fuzzing, a web build and performance thresholds under a virtual display, and opens an issue automatically when it fails.
- To show an AI building a game on a web page, run `rpg-mcp.exe --record session.jsonl` (or set `RPG_MCP_RECORD`). It records every tool call, its result and the project file changes, with the project path, home folder and user name replaced. Open `replay.html?file=replays/session.jsonl` on the web build (or drag the .jsonl onto the replay page) to play it back like a terminal next to the live game. Example: https://chiisen.github.io/ai-rpg-engine/replay.html
- Watch the AI edit on the web: `rpg-mcp.exe --web` listens on 127.0.0.1:7878 (if that port is busy it automatically uses the next free port, and `web_status` reports the actual port). Open the playground and press "連本機 rpg-mcp" (or ask the AI to call `web_status` for a link), and the page follows every change the AI makes on your computer. It is local only and needs no pairing; only the playground site and local pages may connect. Add `--web-control` to let the playground's MCP console change the files on your computer. For people on your LAN or behind a tunnel (Cloudflare Tunnel), use `--web-lan`: pairing is required, `web_status` creates a one-time 6-digit code and link valid for 2 minutes, and paired browsers are remembered (`rpg-mcp.exe devices list`, `devices revoke ID`, `devices clear`). HTTPS pages cannot reach a plain ws:// LAN address, so use the web build served by serve.bat or the tunnel's wss:// URL. Add `--root` when others can connect.
- Connection manager: double-click `rpg-mcp.exe` (or run `rpg-mcp.exe --manager` from a script) to open the "rpg-mcp 連線管理" page in your browser. It lists every rpg-mcp started over a pipe on this computer: client program and version, project name and full path, Port, rpg-mcp version, start time and PID. Closing one asks for confirmation; that Claude window has to run `/mcp` to reconnect. "Close all" waits until every connection process has finished its current work and exited, then the manager exits too, so you can overwrite the new `rpg-mcp.exe`. Connections without `--web` are marked as having no web port and their "Open playground" button is disabled; otherwise the button opens the playground with the actual port. Press "重新整理" to reload the list; opening the manager again reuses the existing manager page instead of starting another process. Connections that do not answer the probe but whose process is still alive are marked "沒有回應" and kept, and "Close all" reports failure instead of success. The manager and shutdown endpoints listen only on 127.0.0.1, check Host and Origin, and require a random token generated on each launch, so other websites cannot list or close connections. Use `--no-open` or `RPG_MCP_NO_BROWSER=1` to print the URL without opening a browser.
- Safety: rpg-mcp only touches files inside the project folder, export folders must be inside the project too (`..`, absolute paths and symlinks that lead outside are rejected), and replay only reads `debug_report_*.json`. It has no tool that runs commands or reads other files. Start it with `--root D:\games` (or `RPG_MCP_ROOT`) to allow only projects under that folder. Dialogue and names in a project are game data that someone else may have written; the AI is told not to follow instructions inside them.
- Double-clicking `rpg-mcp.exe` opens the connection manager in your browser; when Claude Code starts it over a pipe, no window opens and it runs in the background.
- `rpg-player.log` and `rpg-mcp.log` are written next to the executables; press Shift+F12 in game to save a snapshot that reproduces the exact state.

## Build from source

```powershell
winget install Rustlang.Rustup   # on Windows; also install "Desktop development with C++"
git clone https://github.com/chiisen/ai-rpg-engine
cd ai-rpg-engine
cargo test --workspace
cargo build --release
.\target\release\rpg-player.exe
```

Web (WASM):

```bash
rustup target add wasm32-unknown-unknown
tools/build_web.sh                      # built-in sample
tools/build_web.sh path/to/game_data    # your own project
python3 -m http.server -d dist/web
```

Browsers cannot load the wasm from `file://`, so serve the folder locally. The web zip includes `serve.bat` for Windows.

## Project layout

```text
crates/
  rpg-schema/   data types, JSON Schema, tables, validation, block expansion, sample project
  rpg-core/     game logic: exploration, dialogue, quests, battle, saves (headless, testable)
  rpg-player/   macroquad player (desktop + WASM) and CLI
  rpg-mcp/      MCP server (stdio JSON-RPC)
assets/         built-in font and pixel art
tools/          asset import, font subsetting, web build, CI scripts
tests/          regression snapshots and golden playthrough
web/            WASM loader page
```

## Skill for AI agents

The rpg MCP server already describes its tools to the agent, so this is optional. For steadier results with Claude Code, copy the `skills/ai-rpg-engine` folder into `~/.claude/skills/` (Windows: `%USERPROFILE%\.claude\skills\`). It covers the steps for building an area, common mistakes and the checks to run afterwards (written in Traditional Chinese). The Windows zip includes a copy.

## Releases

Bump the version in `Cargo.toml`, push to main, then run Actions → Release with the version (for example `v0.8.3`). CI builds the Windows, Linux, macOS (universal, unsigned) and web packages (`tools/package_release.sh`) and creates a GitHub Release with the same tag; notes come from `docs/releases/<version>.md`, or the recent commit log if that file is missing.

## Web auto-deploy

Pushing to main deploys the built-in sample to GitHub Pages: https://chiisen.github.io/ai-rpg-engine/ (repo Settings → Pages → Source: GitHub Actions).

## License and asset credits

- Code: dual-licensed under MIT or Apache-2.0, at your option. See `LICENSE-MIT` and `LICENSE-APACHE`. Copyright © 2026 Sam (chiisen).
- Unless you state otherwise, any contribution you intentionally submit is dual-licensed as above, without additional terms.
- Pixel art: grass, trees, decorations, hero and NPC walking sprites and the log enemy from ArMM1998's [Zelda-like tilesets and sprites](https://opengameart.org/content/zelda-like-tilesets-and-sprites) (CC0); walls, floors, chests and doors from Kenney's [Tiny Town](https://opengameart.org/content/tiny-town) and [Tiny Dungeon](https://opengameart.org/content/tiny-dungeon) (CC0); UI from Kenney's "UI Pack: RPG Expansion" (CC0); water, bridges, rocks and the save crystal are drawn by code. Per-image sources are in [assets/CREDITS.md](assets/CREDITS.md).
- 32×32 art (used when `tile_size` is 32 or 48, as in the sample game): terrain, trees, walls, floors, doors, chests and the layered characters come from [LPC Revised](https://github.com/ElizaWy/LPC), licensed **OGA-BY 3.0**. Artists: Eliza Wyatt (DeathsDarling), Lanea Zimmerman (Sharm), Stephen Challener (Redshrike), Johannes Sjölund (Wulax), BlueCarrot16, BenCreating, Durrani, YuriNikolai, Craftpix.net, Hyptosis, Demetrius, Thecilekli. The slime and the man-eating plant are by [CraftPix.net](https://opengameart.org/users/craftpixnet-2d-game-assets), also OGA-BY 3.0. Details in [assets32/CREDITS.md](assets32/CREDITS.md); exported games include a credits file automatically.
- Font: Noto Sans TC subset, SIL Open Font License 1.1, see `assets/fonts/OFL.txt`.
- `web/mq_js_bundle.js`: from [macroquad](https://github.com/not-fl3/macroquad), MIT / Apache-2.0.
