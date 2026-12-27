//! MCP 工具：init_project、get_summary、read_entry、find_references、apply_changes、rename_id、list_assets、bake_image、
//! undo、list_history、render_preview、generate_map、balance_report、replay_report、fuzz、coverage、validate、simulate、export_game、get_schema、launch_preview。

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

use rpg_schema::model::{Block, LegendEntry, Talk};
use rpg_schema::project::schema_for_kind;
use rpg_schema::{template_project, validate, Change, Kind, Project};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Default)]
pub struct State {
    preview: Option<Child>,
    /// 錄下工具呼叫（issue #76，--record）。
    pub recorder: Option<crate::record::Recorder>,
}

// ───────────────────────── 參數 ─────────────────────────

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ProjectArg {
    /// 專案根目錄（底下有 game_data/）。也可以直接給 game_data 目錄。
    project_dir: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct PluginRunArgs {
    /// 專案根目錄（底下有 game_data/）。也可以直接給 game_data 目錄。
    project_dir: String,
    /// 「外掛.函式」，例如 guide.reward。
    call: String,
    /// 傳給腳本的 args。
    #[serde(default)]
    args: serde_json::Map<String, Value>,
    /// 改掉 game 狀態的部分欄位（例如 {"gold": 500, "level": 5}）；沒寫的用新遊戲開始時的狀態。
    #[serde(default)]
    game: serde_json::Map<String, Value>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct InitArgs {
    /// 專案根目錄；會在底下建立 game_data/。
    project_dir: String,
    /// 遊戲標題（選填）。
    #[serde(default)]
    title: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RefArgs {
    project_dir: String,
    /// 要查的 ID：道具、NPC、對話、任務、地圖、怪物、遇敵、出生點、旗標都可以。
    id: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SimArgs {
    project_dir: String,
    /// 目標：all_quests（預設，完成所有任務）、quest:任務ID、item:道具ID、map:地圖ID。
    #[serde(default)]
    goal: Option<String>,
    /// 最多按幾次鍵，預設 6000。
    #[serde(default)]
    max_steps: Option<u32>,
    /// 亂數種子，預設 1；換種子可以測不同的遇敵運氣。
    #[serde(default)]
    seed: Option<u64>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ExportArgs {
    project_dir: String,
    /// windows、linux、macos（預設是 rpg-mcp 所在的平台，執行檔 + game.json）或 web（瀏覽器版，含 serve.bat）。
    /// 和 rpg-mcp 所在電腦不同的平台要有 players/<平台>/ 播放器。
    #[serde(default)]
    target: Option<String>,
    /// 輸出資料夾，預設是專案根目錄下的 export/windows 或 export/web。
    #[serde(default)]
    out_dir: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ReadArgs {
    project_dir: String,
    kind: Kind,
    /// 條目 ID（kind=project 時不用給）。
    #[serde(default)]
    id: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ApplyArgs {
    project_dir: String,
    /// 變更清單。順序不重要，驗證針對合併後的結果。
    changes: Vec<Change>,
    /// true 時只驗證不寫入。
    #[serde(default)]
    dry_run: bool,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RenameArgs {
    project_dir: String,
    /// 舊 ID：道具、NPC、對話、任務、地圖、怪物、遇敵、出生點、旗標、圖片、音樂名稱都可以。
    old_id: String,
    /// 新 ID（小寫英文、數字、底線，英文開頭）。
    new_id: String,
    /// true 時只列出會改哪些地方，不寫入。
    #[serde(default)]
    dry_run: bool,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct AssetArgs {
    project_dir: String,
    /// sprites、tiles、sounds、music 或 all（預設）。
    #[serde(default)]
    kind: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct PreviewArgs {
    project_dir: String,
    /// 地圖 ID（和 effect 二選一）。
    #[serde(default)]
    map: Option<String>,
    /// 特效名稱（project.json 的 effects）：畫成幾張畫格給你檢查（issue #66）。
    #[serde(default)]
    effect: Option<String>,
    /// 特效要畫幾格，1～12，預設 6。
    #[serde(default)]
    frames: Option<u32>,
    /// 畫格線，預設 true。
    #[serde(default)]
    grid: Option<bool>,
    /// 標出出生點、遇敵區和看不見的劇情觸發點，預設 true。
    #[serde(default)]
    markers: Option<bool>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct GenArgs {
    project_dir: String,
    /// 新地圖 ID（不可和現有地圖重複）。
    id: String,
    /// village（村莊：外牆、廣場、水池）、forest（森林：樹叢、草叢、小路）、cave（洞窟：岩壁）。
    kind: String,
    /// 寬 8～64，預設 20。
    #[serde(default)]
    width: Option<usize>,
    /// 高 6～48，預設 12。
    #[serde(default)]
    height: Option<usize>,
    /// 亂數種子，預設 1；同樣的種子產生同樣的地圖。
    #[serde(default)]
    seed: Option<u64>,
    /// 出口方向：north、south、east、west。每個出口在邊的正中央，旁邊有 from_<方向> 出生點。
    #[serde(default)]
    exits: Vec<String>,
    /// 顯示名稱（選填）。
    #[serde(default)]
    name: Option<String>,
    /// 預設 true：只回傳草稿和預覽圖，不寫入。確定後再用 dry_run=false 寫入。
    #[serde(default)]
    dry_run: Option<bool>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct BalanceArgs {
    project_dir: String,
    /// 要列出的等級，預設 [1, 3, 5, 10]。
    #[serde(default)]
    levels: Vec<u32>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ReplayArgs {
    /// F12 除錯快照檔（debug_report_*.json）的路徑。
    report_path: String,
    /// 只重播前幾個輸入（逐步檢查用）；不給就全部重播。
    #[serde(default)]
    stop_at: Option<usize>,
    /// 回傳最後幾步的紀錄，預設 30。
    #[serde(default)]
    last_steps: Option<usize>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct DiagnoseArgs {
    project_dir: String,
    /// 資料問題有建議修法時自動套用（修前備份，可 undo），預設 true。
    #[serde(default)]
    auto_fix: Option<bool>,
    /// 亂按測試與覆蓋率的總時間上限（秒），預設 20。
    #[serde(default)]
    seconds: Option<f64>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct FuzzArgs {
    project_dir: String,
    /// 跑幾組亂數種子，預設 20。
    #[serde(default)]
    seeds: Option<u32>,
    /// 每組按幾步，預設 5000。
    #[serde(default)]
    steps: Option<usize>,
    /// 時間上限（秒），預設 30。
    #[serde(default)]
    seconds: Option<f64>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct BakeArgs {
    project_dir: String,
    /// project.json 的 monsters 或 tile_gen 裡的名稱。
    name: String,
    /// 已經有同名 PNG 時覆蓋，預設 false。
    #[serde(default)]
    overwrite: bool,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct UndoArgs {
    project_dir: String,
    /// 退回幾步，預設 1。
    #[serde(default)]
    steps: Option<usize>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SchemaArgs {
    kind: Kind,
}

fn schema<T: JsonSchema>() -> Value {
    let mut v = serde_json::to_value(schemars::schema_for!(T)).unwrap_or(json!({}));
    if let Value::Object(o) = &mut v {
        o.remove("$schema");
        o.remove("title");
    }
    v
}

pub fn list() -> Vec<Value> {
    vec![
        json!({
            "name": "init_project",
            "description": "建立可直接玩的範例專案（村長給任務、森林打史萊姆、回來領獎勵），已通過驗證。目錄已有專案時不覆蓋。",
            "inputSchema": schema::<InitArgs>(),
        }),
        json!({
            "name": "get_summary",
            "description": "回傳專案精簡索引：每張地圖的大小、legend 字母對應的積木、出生點、所有 ID 清單、任務目標、驗證錯誤與警告數。改東西前先看這個，不要讀整份檔案。",
            "inputSchema": schema::<ProjectArg>(),
        }),
        json!({
            "name": "read_entry",
            "description": "讀單一條目的完整 JSON：project、map、dialogue、quest、item、enemy、encounter、skill。",
            "inputSchema": schema::<ReadArgs>(),
        }),
        json!({
            "name": "find_references",
            "description": "反向引用：列出某個 ID 在專案裡被哪些地方用到（地圖積木、任務、對話、條件、指令等），改名或刪除前先查。回傳 defined_as（這個 ID 定義成什麼）和 references（引用位置路徑）。",
            "inputSchema": schema::<RefArgs>(),
        }),
        json!({
            "name": "apply_changes",
            "description": "批次新增／修改／刪除。先合併所有變更再整體驗證，有錯就全部不寫並回傳錯誤（含位置與修正提示）；成功只回傳改了什麼和警告。\
        範例：{\"op\":\"upsert\",\"kind\":\"map\",\"data\":{\"id\":\"cave_01\",\"grid\":[\"#v#\",\"#D#\"],\"legend\":{\"#\":\"rock\",\"v\":{\"spawn\":\"default\",\"tile\":\"floor_stone\"},\"D\":{\"door\":\"forest_01\",\"spawn\":\"from_village\",\"tile\":\"floor_stone\"}}}}；\
        {\"op\":\"upsert\",\"kind\":\"dialogue\",\"id\":\"dlg_hi\",\"data\":{\"speaker\":\"村民\",\"lines\":[\"你好！\"]}}；\
        {\"op\":\"upsert\",\"kind\":\"item\",\"data\":{\"cols\":[\"id\",\"name\",\"kind\",\"heal\"],\"rows\":[[\"herb\",\"藥草\",\"consumable\",20]]}}；\
        {\"op\":\"delete\",\"kind\":\"dialogue\",\"id\":\"dlg_old\"}。",
            "inputSchema": schema::<ApplyArgs>(),
        }),
        json!({
            "name": "rename_id",
            "description": "把一個 ID 連同所有引用一起改名（地圖會連檔名一起改，專案 assets 裡的同名 PNG 也會改名）。改完會驗證，有錯就不寫入。可用 undo 復原。",
            "inputSchema": schema::<RenameArgs>(),
        }),
        json!({
            "name": "list_assets",
            "description": "列出可以用的圖片、音效和音樂：名稱、類別、來源（built_in 內建、project 專案 PNG、character 參數角色、generated 程式產生、project_file 專案 assets/audio 的 ogg／wav 音檔）、是否已使用、角色圖是否有四方向；另外列出專案用到卻找不到的圖片。音檔類別：music（地圖 music 用到）、ambient（地圖 ambient 環境音）、audio（其他，可當 sound 指令的音效）。寫 sprite、圖塊或音樂名稱前先查這裡。",
            "inputSchema": schema::<AssetArgs>(),
        }),
        json!({
            "name": "bake_image",
            "description": "把 project.json 的 monsters 或 tile_gen 用參數產生的圖存成專案 PNG（怪物放 assets/sprites，圖塊放 assets/tiles），之後可以手改；同名 PNG 會優先於參數。回傳存檔位置和圖片。",
            "inputSchema": schema::<BakeArgs>(),
        }),
        json!({
            "name": "list_plugins",
            "description": "列出專案的擴充腳本（plugins/*.rhai，Rhai 語言）：每個外掛提供的自訂指令與條件（info() 寫的說明與參數），以及腳本錯誤。事件用 {\"cmd\": \"plugin\", \"run\": \"外掛.函式\", \"args\": {...}}，條件用 {\"plugin\": {\"run\": ..., \"args\": ...}}（Rhai 裡 call 是保留字，所以欄位叫 run）。新增或修改外掛用 apply_changes 的 kind plugin（data 是原始碼字串）。",
            "inputSchema": schema::<ProjectArg>(),
        }),
        json!({
            "name": "run_plugin",
            "description": "試跑一個外掛函式（不改存檔、不寫檔）：用新遊戲開始時的狀態（可用 game 改部分欄位）呼叫 call，回傳腳本的結果（指令陣列或 true／false）與它看到的 game。寫完外掛先用這個確認。",
            "inputSchema": schema::<PluginRunArgs>(),
        }),
        json!({
            "name": "undo",
            "description": "退回最近一次（或 steps 次）apply_changes／rename_id 的寫入。只保留最近 20 次。",
            "inputSchema": schema::<UndoArgs>(),
        }),
        json!({
            "name": "list_history",
            "description": "列出最近的寫入紀錄（新的在前），undo 會依這個順序退回。",
            "inputSchema": schema::<ProjectArg>(),
        }),
        json!({
            "name": "render_preview",
            "description": "把一張地圖畫成 PNG 圖片回傳（不用開視窗），含座標、格線、出生點與遇敵區標記；也會存一份到專案根目錄 export/preview/<地圖>.png。改完地圖後用它檢查排版。給 effect（project.json 的 effects 名稱）就改成把技能特效畫成幾張畫格，檢查顏色、範圍、動法。",
            "inputSchema": schema::<PreviewArgs>(),
        }),
        json!({
            "name": "generate_map",
            "description": "依種類（village、forest、cave）產生一張保證可通行的草稿地圖：所有出口和出生點都互相走得到。預設 dry_run，回傳 grid、legend 和預覽圖；確定後用 dry_run=false 寫入，再用 apply_changes 加上 NPC、門、鄰接等。",
            "inputSchema": schema::<GenArgs>(),
        }),
        json!({
            "name": "balance_report",
            "description": "數值平衡檢查：用和戰鬥相同的傷害公式，模擬各等級（沒裝備、最佳裝備）打每隻怪的勝率、回合數、損血；算出每隻怪與每張地圖的建議等級、練到那個等級大約要打幾場，並警告一擊必殺、打不動、戰鬥太久、打不贏、沒經驗值。調整怪物或裝備數值後用它檢查。",
            "inputSchema": schema::<BalanceArgs>(),
        }),
        json!({
            "name": "replay_report",
            "description": "讀取玩家在遊戲中按 F12 產生的除錯快照：回傳當下狀態（地圖、座標、旗標、背包、任務、目前畫面在記憶體裡的內容、記錄檔最後幾行），並從快照起點重播最近的輸入，確認能重現。可用 stop_at 重播到某一步，看那一步的狀態。",
            "inputSchema": schema::<ReplayArgs>(),
        }),
        json!({
            "name": "fuzz",
            "description": "亂按測試：用多組亂數種子各隨機按幾千步，抓程式當機與不變量違反（例如 HP 超過上限、站在牆裡、任務倒退）。發現問題會自動縮小成最短重現步驟，存成快照到專案根目錄 export/fuzz/，可用 replay_report 查看。",
            "inputSchema": schema::<FuzzArgs>(),
        }),
        json!({
            "name": "coverage",
            "description": "覆蓋率：主線自動試玩（多種子，完成後繼續亂走）加亂按測試，統計地圖、可走的格子、對話、寶箱與一次性事件、怪物、商店有多少被碰過，列出從沒碰到的。沒碰到的通常代表走不到、條件永遠不成立，值得檢查。",
            "inputSchema": schema::<FuzzArgs>(),
        }),
        json!({
            "name": "diagnose",
            "description": "一次跑完所有檢查：驗證、語意檢查（軟鎖、旗標永遠不成立、沒用到的對話、買不起）、三個種子的自動試玩、亂按測試、覆蓋率、數值平衡。有建議修法的資料問題會自動套用（修前備份，可 undo，auto_fix=false 關掉）。回傳 ok、problems（每條附階段與說明）、fixed（自動修了什麼）與 next_steps。改完一批內容後用它做總檢查。",
            "inputSchema": schema::<DiagnoseArgs>(),
        }),
        json!({
            "name": "validate",
            "description": "驗證整個專案，回傳錯誤與警告。",
            "inputSchema": schema::<ProjectArg>(),
        }),
        json!({
            "name": "simulate",
            "description": "AI 自動試玩：從新遊戲開始無頭玩到目標（預設完成所有任務），會接任務、開寶箱、裝備、刷怪、補血、買需要的道具、走過門與相鄰地圖。回傳是否破關、按鍵數、等級、戰績、重要事件時間軸；沒破關時 stuck 會列出還關著的關卡、鎖住的門、走不到的寶箱、沒完成的任務與沒去過的地圖。改完關卡後用它確認玩家能破關。",
            "inputSchema": schema::<SimArgs>(),
        }),
        json!({
            "name": "export_game",
            "description": "一鍵匯出可以直接發給別人玩的資料夾：windows（rpg-player.exe + game.json）、linux、macos 或 web（瀏覽器版）。只打包遊戲用到的圖片，專案自己的圖片會放進 game.json。回傳寫了哪些檔，以及 images_missing（找不到圖、會顯示成佔位方塊的名稱）。",
            "inputSchema": schema::<ExportArgs>(),
        }),
        json!({
            "name": "get_schema",
            "description": "取得某種條目（project、map、dialogue、quest、item、enemy、encounter、skill）的 JSON Schema，寫錯欄位時用來查。",
            "inputSchema": schema::<SchemaArgs>(),
        }),
        json!({
            "name": "launch_preview",
            "description": "在背景開啟 rpg-player 視窗試玩；已開啟就不重複開。之後 apply_changes 寫入的變更會自動熱重載。",
            "inputSchema": schema::<ProjectArg>(),
        }),
    ]
}

fn parse<T: for<'de> Deserialize<'de>>(args: Value) -> Result<T, Value> {
    serde_json::from_value(args).map_err(|e| json!({"error": format!("參數錯誤：{e}")}))
}

/// 回傳值裡帶這個鍵時，main 會把它轉成 MCP 的 image 內容（base64 PNG）。
pub const IMAGE_KEY: &str = "_image_png_base64";

pub fn call(state: &mut State, name: &str, args: Value) -> Result<Value, Value> {
    match name {
        "init_project" => {
            let a: InitArgs = parse(args)?;
            init_project(&a)
        }
        "get_summary" => {
            let a: ProjectArg = parse(args)?;
            let (_, p) = load(&a.project_dir)?;
            Ok(summary(&p))
        }
        "read_entry" => {
            let a: ReadArgs = parse(args)?;
            let (_, p) = load(&a.project_dir)?;
            read_entry(&p, a.kind, a.id.as_deref())
        }
        "find_references" => {
            let a: RefArgs = parse(args)?;
            let (_, p) = load(&a.project_dir)?;
            let refs = rpg_schema::find_references(&p, &a.id);
            let defined = rpg_schema::refs::defined_as(&p, &a.id);
            let note = if refs.is_empty() && defined.is_empty() {
                Some("專案裡找不到這個 ID")
            } else if refs.is_empty() {
                Some("沒有任何地方引用它，可以安全刪除")
            } else {
                None
            };
            Ok(
                json!({"id": a.id, "defined_as": defined, "count": refs.len(), "references": refs, "note": note}),
            )
        }
        "apply_changes" => {
            let a: ApplyArgs = parse(args)?;
            apply_changes(&a)
        }
        "rename_id" => {
            let a: RenameArgs = parse(args)?;
            rename(&a)
        }
        "list_assets" => {
            let a: AssetArgs = parse(args)?;
            let (dir, p) = load(&a.project_dir)?;
            let kind = a.kind.as_deref().unwrap_or("all");
            if ![
                "all", "sprites", "tiles", "sounds", "music", "sprite", "tile", "sound", "audio",
                "ambient",
            ]
            .contains(&kind)
            {
                return Err(
                    json!({"error": "kind 只能是 sprites、tiles、sounds、music、audio、ambient 或 all"}),
                );
            }
            let l = rpg_schema::assets::list_assets(&p, dir.parent(), kind);
            Ok(serde_json::to_value(l).unwrap_or_default())
        }
        "list_plugins" => {
            let a: ProjectArg = parse(args)?;
            let (_, p) = load(&a.project_dir)?;
            let pl = rpg_schema::plugins::Plugins::build(&p.plugins);
            Ok(json!({"plugins": pl.catalog()}))
        }
        "run_plugin" => {
            let a: PluginRunArgs = parse(args)?;
            let (_, p) = load(&a.project_dir)?;
            let e = rpg_core::Engine::new(rpg_schema::compile(&p), 1);
            let mut game = e.script_state();
            if let Some(g) = game.as_object_mut() {
                for (k, v) in a.game {
                    g.insert(k, v);
                }
            }
            match e.game.plugins.try_call(&a.call, &game, &a.args) {
                Ok(result) => Ok(json!({"result": result, "game": game})),
                Err(err) => Err(json!({"error": err})),
            }
        }
        "bake_image" => {
            let a: BakeArgs = parse(args)?;
            let (dir, p) = load(&a.project_dir)?;
            let c = &p.config;
            let sub = if c.monsters.contains_key(&a.name) {
                "sprites"
            } else if c.tile_gen.contains_key(&a.name) {
                "tiles"
            } else {
                return Err(json!({"error": format!("monsters 和 tile_gen 裡都沒有 {}", a.name)}));
            };
            let rgba = rpg_schema::spritegen::generated_rgba(&c.monsters, &c.tile_gen, &a.name)
                .unwrap_or_default();
            let s = rpg_schema::spritegen::SIZE;
            let img = image::RgbaImage::from_raw(s, s, rgba)
                .ok_or_else(|| json!({"error": "產生圖片失敗"}))?;
            let mut png = Vec::new();
            image::DynamicImage::ImageRgba8(img)
                .write_to(
                    &mut std::io::Cursor::new(&mut png),
                    image::ImageOutputFormat::Png,
                )
                .map_err(|e| json!({"error": format!("PNG 編碼失敗：{e}")}))?;
            let root = dir
                .parent()
                .ok_or_else(|| json!({"error": "找不到專案根目錄"}))?;
            let out = root.join("assets").join(sub);
            let path = out.join(format!("{}.png", a.name));
            if path.exists() && !a.overwrite {
                return Err(
                    json!({"error": format!("{} 已經存在；要覆蓋請加 overwrite: true", path.display())}),
                );
            }
            std::fs::create_dir_all(&out)
                .and_then(|_| std::fs::write(&path, &png))
                .map_err(|e| json!({"error": format!("寫入失敗：{e}")}))?;
            Ok(json!({
                "saved": path.display().to_string(),
                "note": "PNG 會優先於參數；想回到參數產生就刪掉這個 PNG",
                IMAGE_KEY: rpg_schema::b64::encode(&png),
            }))
        }
        "undo" => {
            let a: UndoArgs = parse(args)?;
            let dir = game_data_dir(&a.project_dir);
            let undone = crate::history::undo(&dir, a.steps.unwrap_or(1))
                .map_err(|e| json!({"error": e}))?;
            let remaining = crate::history::list(&dir).len();
            Ok(json!({"ok": true, "undone": undone, "remaining": remaining}))
        }
        "list_history" => {
            let a: ProjectArg = parse(args)?;
            let dir = game_data_dir(&a.project_dir);
            Ok(json!({"history": crate::history::list(&dir), "keep": crate::history::KEEP}))
        }
        "render_preview" => {
            let a: PreviewArgs = parse(args)?;
            let (dir, p) = load(&a.project_dir)?;
            if let Some(name) = &a.effect {
                let Some(spec) = p.config.effects.get(name) else {
                    return Err(
                        json!({"error": format!("project.json 的 effects 裡沒有 {name}"),
                        "effects": p.config.effects.keys().collect::<Vec<_>>()}),
                    );
                };
                let (png, notes) = crate::preview::render_effect(spec, a.frames.unwrap_or(6))
                    .map_err(|e| json!({"error": e}))?;
                return Ok(json!({
                    "effect": name,
                    "notes": notes,
                    IMAGE_KEY: rpg_schema::b64::encode(&png),
                }));
            }
            let Some(map) = a.map.clone() else {
                return Err(json!({"error": "要給 map（地圖 ID）或 effect（特效名稱）"}));
            };
            let opt = crate::preview::Options {
                grid: a.grid.unwrap_or(true),
                markers: a.markers.unwrap_or(true),
            };
            let (png, notes) = crate::preview::render_map(&p, dir.parent(), &map, &opt)
                .map_err(|e| json!({"error": e}))?;
            let mut saved = None;
            if let Some(root) = dir.parent() {
                let out = root.join("export").join("preview");
                let path = out.join(format!("{map}.png"));
                if std::fs::create_dir_all(&out)
                    .and_then(|_| std::fs::write(&path, &png))
                    .is_ok()
                {
                    saved = Some(path.display().to_string());
                }
            }
            Ok(json!({
                "map": map,
                "notes": notes,
                "saved": saved,
                IMAGE_KEY: rpg_schema::b64::encode(&png),
            }))
        }
        "generate_map" => {
            let a: GenArgs = parse(args)?;
            generate_map(&a)
        }
        "balance_report" => {
            let a: BalanceArgs = parse(args)?;
            let (_, p) = load(&a.project_dir)?;
            let r = rpg_core::balance::report(&rpg_schema::compile(&p), &a.levels);
            Ok(serde_json::to_value(r).unwrap_or_default())
        }
        "replay_report" => {
            let a: ReplayArgs = parse(args)?;
            let text = std::fs::read_to_string(&a.report_path)
                .map_err(|e| json!({"error": format!("讀不到 {}：{e}", a.report_path)}))?;
            let r: rpg_core::debug::DebugReport = serde_json::from_str(&text)
                .map_err(|e| json!({"error": format!("快照格式錯誤：{e}")}))?;
            let replay = rpg_core::debug::replay(&r, a.stop_at).map(|mut res| {
                let keep = a.last_steps.unwrap_or(30);
                let skip = res.steps.len().saturating_sub(keep);
                res.steps.drain(..skip);
                res
            });
            Ok(json!({
                "title": r.title,
                "engine_version": r.engine_version,
                "mode": r.mode,
                "mode_detail": r.mode_detail,
                "current_state": r.current_state,
                "toasts": r.toasts,
                "log_tail": r.log_tail,
                "inputs": r.inputs.len(),
                "replay": match replay {
                    Ok(res) => serde_json::to_value(res).unwrap_or_default(),
                    Err(e) => json!({"error": e}),
                },
            }))
        }
        "fuzz" => {
            let a: FuzzArgs = parse(args)?;
            let (dir, p) = load(&a.project_dir)?;
            let r = validate(&p);
            if !r.ok() {
                return Err(json!({"error": "專案有錯誤，先修好再測", "errors": r.errors}));
            }
            let opts = rpg_core::fuzz::FuzzOptions {
                seeds: a.seeds.unwrap_or(20).clamp(1, 1000),
                steps: a.steps.unwrap_or(5000).clamp(10, 200_000),
                seconds: Some(a.seconds.unwrap_or(30.0).clamp(1.0, 600.0)),
                ..Default::default()
            };
            let game = rpg_schema::compile(&p);
            let s = rpg_core::fuzz::fuzz(&game, &opts);
            let mut reports = Vec::new();
            if let Some(root) = dir.parent() {
                let out = root.join("export").join("fuzz");
                for f in &s.findings {
                    let rep = rpg_core::fuzz::finding_report(
                        &game,
                        rpg_schema::bundle(&p),
                        f,
                        env!("CARGO_PKG_VERSION"),
                    );
                    let path = out.join(format!("fuzz_report_{}_{}.json", f.code, f.seed));
                    if std::fs::create_dir_all(&out).is_ok()
                        && std::fs::write(
                            &path,
                            serde_json::to_string_pretty(&rep).unwrap_or_default(),
                        )
                        .is_ok()
                    {
                        reports.push(path.display().to_string());
                    }
                }
            }
            let mut v = serde_json::to_value(&s).unwrap_or_default();
            if let Value::Object(o) = &mut v {
                o.insert("reports".into(), json!(reports));
                o.insert("ok".into(), json!(s.findings.is_empty()));
            }
            Ok(v)
        }
        "coverage" => {
            let a: FuzzArgs = parse(args)?;
            let (_, p) = load(&a.project_dir)?;
            let r = validate(&p);
            if !r.ok() {
                return Err(json!({"error": "專案有錯誤，先修好再測", "errors": r.errors}));
            }
            let opts = rpg_core::fuzz::FuzzOptions {
                seeds: a.seeds.unwrap_or(20).clamp(1, 1000),
                steps: a.steps.unwrap_or(3000).clamp(10, 200_000),
                seconds: Some(a.seconds.unwrap_or(30.0).clamp(1.0, 600.0)),
                ..Default::default()
            };
            let rep = rpg_core::coverage::coverage(&rpg_schema::compile(&p), 3, &opts);
            Ok(serde_json::to_value(rep).unwrap_or_default())
        }
        "diagnose" => {
            let a: DiagnoseArgs = parse(args)?;
            diagnose(&a)
        }
        "validate" => {
            let a: ProjectArg = parse(args)?;
            let (_, p) = load(&a.project_dir)?;
            let r = validate(&p);
            Ok(json!({"ok": r.ok(), "errors": r.errors, "warnings": r.warnings}))
        }
        "simulate" => {
            let a: SimArgs = parse(args)?;
            let (_, p) = load(&a.project_dir)?;
            let r = validate(&p);
            if !r.ok() {
                return Err(json!({"error": "專案有錯誤，先修好再試玩", "errors": r.errors}));
            }
            let goal = rpg_core::sim::Goal::parse(a.goal.as_deref().unwrap_or(""))
                .map_err(|e| json!({"error": e}))?;
            let opts = rpg_core::sim::SimOptions {
                goal,
                max_steps: a.max_steps.unwrap_or(6000).clamp(1, 100_000),
                seed: a.seed.unwrap_or(1),
            };
            let report = rpg_core::sim::simulate(rpg_schema::compile(&p), &opts);
            Ok(serde_json::to_value(report).unwrap_or_default())
        }
        "export_game" => {
            let a: ExportArgs = parse(args)?;
            export_game(&a)
        }
        "get_schema" => {
            let a: SchemaArgs = parse(args)?;
            Ok(schema_for_kind(a.kind))
        }
        "launch_preview" => {
            let a: ProjectArg = parse(args)?;
            launch(state, &a.project_dir)
        }
        _ => Err(json!({"error": format!("沒有這個工具：{name}")})),
    }
}

// ───────────────────────── 實作 ─────────────────────────

/// project_dir 自己有 project.json 就是 game_data；否則用 project_dir/game_data。
fn game_data_dir(project_dir: &str) -> PathBuf {
    let p = PathBuf::from(project_dir);
    if p.join("project.json").is_file() {
        p
    } else {
        p.join("game_data")
    }
}

fn load(project_dir: &str) -> Result<(PathBuf, Project), Value> {
    let dir = game_data_dir(project_dir);
    if !dir.join("project.json").is_file() {
        return Err(json!({
            "error": format!("{} 裡找不到 project.json", dir.display()),
            "hint": "先用 init_project 建立專案",
        }));
    }
    Project::load_dir(&dir).map(|p| (dir, p)).map_err(|errors| {
        json!({
            "error": "專案檔案無法解析",
            "errors": errors,
            "hint": "用 apply_changes 以 upsert 覆蓋有問題的條目，或直接修正檔案",
        })
    })
}

fn init_project(a: &InitArgs) -> Result<Value, Value> {
    let dir = PathBuf::from(&a.project_dir).join("game_data");
    if dir.join("project.json").exists() {
        return Err(json!({"error": format!("{} 已經有專案，不覆蓋", dir.display())}));
    }
    let p = template_project(a.title.as_deref());
    p.save_dir(&dir)
        .map_err(|e| json!({"error": format!("寫入失敗：{e}")}))?;
    let mut s = summary(&p);
    if let Value::Object(o) = &mut s {
        o.insert("created".into(), json!(dir.display().to_string()));
    }
    Ok(s)
}

fn apply_changes(a: &ApplyArgs) -> Result<Value, Value> {
    let (dir, mut p) = load(&a.project_dir)?;
    let changed = p
        .apply(&a.changes)
        .map_err(|errors| json!({"ok": false, "errors": errors}))?;
    let r = validate(&p);
    if !r.ok() {
        return Err(json!({"ok": false, "errors": r.errors, "warnings": r.warnings}));
    }
    if a.dry_run {
        return Ok(
            json!({"ok": true, "dry_run": true, "changed": changed, "warnings": r.warnings}),
        );
    }
    let summary = format!("apply_changes：{}", changed.join("、"));
    save_with_history(&dir, &p, &summary)?;
    Ok(json!({"ok": true, "changed": changed, "warnings": r.warnings}))
}

fn diagnose(a: &DiagnoseArgs) -> Result<Value, Value> {
    let (dir, mut p) = load(&a.project_dir)?;
    let mut problems: Vec<Value> = Vec::new();
    let mut fixed: Vec<Value> = Vec::new();
    let mut next: Vec<String> = Vec::new();
    let prob = |stage: &str, code: &str, message: String| json!({"stage": stage, "code": code, "message": message});

    // 1. 驗證：有錯誤就停在這裡，其他檢查都需要能編譯的專案
    let r = validate(&p);
    if !r.ok() {
        return Ok(json!({
            "ok": false,
            "stopped_at": "validate",
            "errors": r.errors,
            "next_steps": ["先修好 errors（每條都有 path 與 hint），再跑一次 diagnose"],
        }));
    }

    // 2. 語意檢查：有建議修法的自動套用（一條一條試，套完仍要通過驗證）
    let mut history_id = None;
    let auto = a.auto_fix.unwrap_or(true);
    for w in &r.warnings {
        let applied = auto
            && w.fix.as_ref().is_some_and(|fix| {
                let Ok(changes) = serde_json::from_value::<Vec<Change>>((**fix).clone()) else {
                    return false;
                };
                let mut trial = p.clone();
                if trial.apply(&changes).is_ok() && validate(&trial).ok() {
                    p = trial;
                    true
                } else {
                    false
                }
            });
        if applied {
            fixed.push(
                json!({"code": w.code, "path": w.path, "message": w.message, "changes": w.fix}),
            );
        } else {
            let mut v = prob("lint", &w.code, w.message.clone());
            v["path"] = json!(w.path);
            if let Some(h) = &w.hint {
                v["hint"] = json!(h);
            }
            if let Some(f) = &w.fix {
                v["suggested_changes"] = json!(f);
            }
            problems.push(v);
        }
    }
    if !fixed.is_empty() {
        let summary = format!(
            "diagnose 自動修正：{}",
            fixed
                .iter()
                .filter_map(|f| f["path"].as_str())
                .collect::<Vec<_>>()
                .join("、")
        );
        history_id = save_with_history(&dir, &p, &summary)?;
        next.push("自動修正已寫入；不想要的話用 undo 退回".into());
    }

    // 3. 自動試玩（三個種子）
    let game = rpg_schema::compile(&p);
    let mut sims = Vec::new();
    for seed in 1..=3u64 {
        let opts = rpg_core::sim::SimOptions {
            seed,
            ..Default::default()
        };
        let rep = rpg_core::sim::simulate(game.clone(), &opts);
        if !rep.goal_reached {
            problems.push(prob(
                "simulate",
                "not_finishable",
                format!("種子 {seed} 的自動試玩沒有破關：{}", rep.stuck.join("；")),
            ));
        }
        for v in &rep.violations {
            problems.push(prob("simulate", "invariant", format!("種子 {seed}：{v}")));
        }
        sims.push(json!({"seed": seed, "goal_reached": rep.goal_reached, "presses": rep.presses, "level": rep.level}));
    }

    // 4. 亂按測試與覆蓋率（平分時間）
    let secs = a.seconds.unwrap_or(20.0).clamp(2.0, 600.0);
    let fopts = rpg_core::fuzz::FuzzOptions {
        seeds: 20,
        steps: 5000,
        seconds: Some(secs / 2.0),
        ..Default::default()
    };
    let fz = rpg_core::fuzz::fuzz(&game, &fopts);
    let mut reports = Vec::new();
    for f in &fz.findings {
        problems.push(prob(
            "fuzz",
            &f.code,
            format!(
                "{}（種子 {}，縮小後 {} 步可重現）",
                f.message, f.seed, f.minimized_steps
            ),
        ));
        if let Some(root) = dir.parent() {
            let out = root.join("export").join("fuzz");
            let rep = rpg_core::fuzz::finding_report(
                &game,
                rpg_schema::bundle(&p),
                f,
                env!("CARGO_PKG_VERSION"),
            );
            let path = out.join(format!("fuzz_report_{}_{}.json", f.code, f.seed));
            if std::fs::create_dir_all(&out).is_ok()
                && std::fs::write(
                    &path,
                    serde_json::to_string_pretty(&rep).unwrap_or_default(),
                )
                .is_ok()
            {
                reports.push(path.display().to_string());
            }
        }
    }
    if !reports.is_empty() {
        next.push("亂按測試發現的問題存成快照了，用 replay_report 查看；修好後把快照放進 tests/regressions".into());
    }
    let copts = rpg_core::fuzz::FuzzOptions {
        seeds: 10,
        steps: 3000,
        seconds: Some(secs / 2.0),
        ..Default::default()
    };
    let cov = rpg_core::coverage::coverage(&game, 3, &copts);
    for (name, part) in [
        ("dialogues", &cov.dialogues),
        ("one_time_objects", &cov.one_time_objects),
        ("enemies", &cov.enemies),
        ("shops", &cov.shops),
        ("maps", &cov.maps),
    ] {
        if !part.missing.is_empty() {
            problems.push(prob(
                "coverage",
                "never_reached",
                format!(
                    "{name} 有 {} 個從沒被碰到：{}",
                    part.missing.len(),
                    part.missing.join("、")
                ),
            ));
        }
    }

    // 5. 數值平衡
    let bal = rpg_core::balance::report(&game, &[]);
    for w in &bal.warnings {
        problems.push(prob(
            "balance",
            w.code,
            format!("{}：{}", w.enemy, w.message),
        ));
    }

    if problems.is_empty() {
        next.push("全部通過，可以用 launch_preview 實際玩看看".into());
    } else {
        next.push("依 problems 逐條處理；有 suggested_changes 的可以直接給 apply_changes".into());
    }
    Ok(json!({
        "ok": problems.is_empty(),
        "problems": problems,
        "fixed": fixed,
        "history_id": history_id,
        "simulate": sims,
        "fuzz": {"presses": fz.presses, "seconds": fz.seconds, "reports": reports},
        "coverage": {
            "tiles_percent": cov.tiles.percent,
            "dialogues_percent": cov.dialogues.percent,
            "one_time_objects_percent": cov.one_time_objects.percent,
        },
        "next_steps": next,
    }))
}

/// 有變動才備份並寫入；回傳紀錄編號（沒變動就是 None）。
fn save_with_history(
    dir: &std::path::Path,
    p: &Project,
    summary: &str,
) -> Result<Option<String>, Value> {
    let old = rpg_schema::project::read_dir_files(dir).unwrap_or_default();
    if p.to_files() == old {
        return Ok(None);
    }
    let id = crate::history::snapshot(dir, summary, vec![])
        .map_err(|e| json!({"ok": false, "error": format!("備份失敗，沒有寫入：{e}")}))?;
    p.save_dir(dir)
        .map_err(|e| json!({"ok": false, "error": format!("寫入失敗：{e}")}))?;
    Ok(Some(id))
}

fn generate_map(a: &GenArgs) -> Result<Value, Value> {
    use rpg_schema::mapgen::{generate, GenOptions, MapKind, Side};
    let (dir, mut p) = load(&a.project_dir)?;
    if !rpg_schema::issue::valid_id(&a.id) {
        return Err(json!({"error": format!("地圖 ID「{}」格式不合法", a.id)}));
    }
    if p.maps.contains_key(&a.id) {
        return Err(
            json!({"error": format!("地圖 {} 已經存在", a.id), "hint": "換一個 ID，或先用 apply_changes 刪除舊地圖"}),
        );
    }
    let exits = a
        .exits
        .iter()
        .map(|s| Side::parse(s))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| json!({"error": e}))?;
    let o = GenOptions {
        id: a.id.clone(),
        name: a.name.clone(),
        kind: MapKind::parse(&a.kind).map_err(|e| json!({"error": e}))?,
        width: a.width.unwrap_or(20),
        height: a.height.unwrap_or(12),
        seed: a.seed.unwrap_or(1),
        exits,
    };
    let g = generate(&o).map_err(|e| json!({"error": e}))?;
    p.maps.insert(a.id.clone(), g.map.clone());
    let r = validate(&p);
    if !r.ok() {
        return Err(json!({"error": "產生的地圖沒通過驗證", "errors": r.errors}));
    }
    let dry = a.dry_run.unwrap_or(true);
    let opt = crate::preview::Options {
        grid: true,
        markers: true,
    };
    let png = crate::preview::render_map(&p, dir.parent(), &a.id, &opt)
        .ok()
        .map(|(b, _)| b);
    if !dry {
        save_with_history(&dir, &p, &format!("generate_map：{}（{}）", a.id, a.kind))?;
    }
    let mut out = json!({
        "ok": true,
        "dry_run": dry,
        "seed": g.seed,
        "exits": g.exits.iter().map(|(s, x, y)| json!({"side": s, "x": x, "y": y})).collect::<Vec<_>>(),
        "map": g.map,
        "next": if dry { "滿意的話用同樣參數加 dry_run=false 寫入；不滿意就換 seed" } else { "已寫入。接著用 apply_changes 加 NPC、門或 neighbors，把出口接到其他地圖" },
    });
    if let (Some(png), Value::Object(o)) = (png, &mut out) {
        o.insert(IMAGE_KEY.into(), json!(rpg_schema::b64::encode(&png)));
    }
    Ok(out)
}

fn rename(a: &RenameArgs) -> Result<Value, Value> {
    let (dir, p) = load(&a.project_dir)?;
    let (q, report) = rpg_schema::rename::rename_id(&p, &a.old_id, &a.new_id)
        .map_err(|e| json!({"ok": false, "error": e}))?;
    // 專案 assets 裡的同名圖片（含四方向）
    let mut moves: Vec<(String, String)> = Vec::new();
    if let Some(root) = dir.parent() {
        for sub in ["sprites", "tiles", "pictures"] {
            for suffix in ["", "_up", "_down", "_left", "_right"] {
                let old = format!("assets/{sub}/{}{suffix}.png", a.old_id);
                let new = format!("assets/{sub}/{}{suffix}.png", a.new_id);
                if root.join(&old).is_file() {
                    if root.join(&new).exists() {
                        return Err(
                            json!({"ok": false, "error": format!("{new} 已經存在，不覆蓋")}),
                        );
                    }
                    moves.push((old, new));
                }
            }
        }
    }
    let mut out = serde_json::to_value(&report).unwrap_or_default();
    if let Value::Object(o) = &mut out {
        o.insert("ok".into(), json!(true));
        o.insert("images_renamed".into(), json!(moves));
        if a.dry_run {
            o.insert("dry_run".into(), json!(true));
        }
    }
    if a.dry_run {
        return Ok(out);
    }
    let summary = format!("rename_id：{} → {}", a.old_id, a.new_id);
    let id = save_with_history(&dir, &q, &summary)?;
    if let (Some(root), false) = (dir.parent(), moves.is_empty()) {
        for (old, new) in &moves {
            std::fs::rename(root.join(old), root.join(new))
                .map_err(|e| json!({"ok": false, "error": format!("圖片改名失敗：{old}：{e}")}))?;
        }
        if let Some(id) = &id {
            crate::history::set_moved(&dir, id, moves).ok();
        }
    }
    Ok(out)
}

fn read_entry(p: &Project, kind: Kind, id: Option<&str>) -> Result<Value, Value> {
    let need_id = || id.ok_or_else(|| json!({"error": "需要 id"}));
    let not_found = |id: &str| json!({"error": format!("{} {id} 不存在", kind.as_str())});
    let v = match kind {
        Kind::Project => serde_json::to_value(&p.config),
        Kind::Ui => serde_json::to_value(&p.config.ui),
        Kind::Map => {
            let id = need_id()?;
            serde_json::to_value(p.maps.get(id).ok_or_else(|| not_found(id))?)
        }
        Kind::Dialogue => {
            let id = need_id()?;
            serde_json::to_value(p.dialogues.get(id).ok_or_else(|| not_found(id))?)
        }
        Kind::Quest => {
            let id = need_id()?;
            serde_json::to_value(p.quests.get(id).ok_or_else(|| not_found(id))?)
        }
        Kind::Item => {
            let id = need_id()?;
            serde_json::to_value(p.items.get(id).ok_or_else(|| not_found(id))?)
        }
        Kind::Enemy => {
            let id = need_id()?;
            serde_json::to_value(p.enemies.get(id).ok_or_else(|| not_found(id))?)
        }
        Kind::Locale => {
            let id = need_id()?;
            serde_json::to_value(p.locales.get(id).ok_or_else(|| not_found(id))?)
        }
        Kind::Encounter => {
            let id = need_id()?;
            serde_json::to_value(p.encounters.get(id).ok_or_else(|| not_found(id))?)
        }
        Kind::Skill => {
            let id = need_id()?;
            serde_json::to_value(p.skills.get(id).ok_or_else(|| not_found(id))?)
        }
        Kind::CommonEvent => match id {
            Some(id) => serde_json::to_value(
                p.config
                    .common_events
                    .get(id)
                    .ok_or_else(|| not_found(id))?,
            ),
            None => serde_json::to_value(&p.config.common_events),
        },
        Kind::Class => match id {
            Some(id) => {
                serde_json::to_value(p.config.classes.get(id).ok_or_else(|| not_found(id))?)
            }
            None => serde_json::to_value(&p.config.classes),
        },
        Kind::Plugin => match id {
            Some(id) => serde_json::to_value(p.plugins.get(id).ok_or_else(|| not_found(id))?),
            None => serde_json::to_value(p.plugins.keys().collect::<Vec<_>>()),
        },
    };
    v.map_err(|e| json!({"error": e.to_string()}))
}

fn describe_block(b: &Block) -> String {
    match b {
        Block::Npc(n) => {
            let talk = match &n.talk {
                Some(Talk::One(d)) => format!(" talk={d}"),
                Some(Talk::Cases(c)) => format!(
                    " talk=[{}]",
                    c.iter()
                        .map(|x| x.dialogue.as_str())
                        .collect::<Vec<_>>()
                        .join(",")
                ),
                None => String::new(),
            };
            format!("npc {}{talk}", n.npc)
        }
        Block::Chest(c) => format!("chest {}", c.chest),
        Block::Door(d) => format!("door → {}/{}", d.door, d.spawn),
        Block::EncounterZone(z) => {
            format!("encounter_zone {}", z.encounter_zone.to_vec().join(","))
        }
        Block::Gate(g) => format!("gate {}", g.gate),
        Block::Spawn(s) => format!("spawn {}", s.spawn),
        Block::Script(s) => format!("script（{} 個指令）", s.script.len()),
        Block::Shop(b) => format!("shop {}", b.shop.join("、")),
        Block::Inn(b) => format!("inn {} 金幣", b.inn),
        Block::Sign(b) => format!("sign 「{}」", b.sign.replace('\n', " ")),
        Block::SavePoint(_) => "save_point".to_string(),
        Block::Vehicle(v) => format!("vehicle {}（{}）", v.vehicle, v.on_tiles().join("、")),
        Block::Building(b) => {
            let (w, h) = b.size();
            format!("building {:?} {w}×{h}", b.building).to_lowercase()
        }
    }
}

pub fn summary(p: &Project) -> Value {
    let r = validate(p);
    let maps: Vec<Value> = p
        .maps
        .values()
        .map(|m| {
            let w = m.grid.first().map(|r| r.chars().count()).unwrap_or(0);
            let mut tiles = serde_json::Map::new();
            let mut blocks = serde_json::Map::new();
            for (k, e) in &m.legend {
                match e {
                    LegendEntry::Tile(t) => {
                        tiles.insert(k.clone(), json!(t));
                    }
                    LegendEntry::Block(b) => {
                        blocks.insert(k.clone(), json!(describe_block(b)));
                    }
                }
            }
            json!({
                "id": m.id,
                "name": m.name,
                "size": format!("{w}x{}", m.grid.len()),
                "neighbors": m.neighbors,
                "tiles": tiles,
                "blocks": blocks,
            })
        })
        .collect();
    let quests: Vec<Value> = p
        .quests
        .iter()
        .map(|(id, q)| {
            let obj: Vec<String> = q
                .objectives
                .iter()
                .map(|o| {
                    if let Some(e) = &o.defeat {
                        format!("defeat {e} ×{}", o.count)
                    } else if let Some(i) = &o.collect {
                        format!("collect {i} ×{}", o.count)
                    } else {
                        format!("talk {}", o.talk.as_deref().unwrap_or("?"))
                    }
                })
                .collect();
            json!({"id": id, "name": q.name, "giver": q.giver, "objectives": obj})
        })
        .collect();
    let raw = r
        .warnings
        .iter()
        .filter(|w| w.code == "raw_script_used")
        .count();
    json!({
        "title": p.config.title,
        "start": format!("{}/{}", p.config.start.map, p.config.start.spawn),
        "maps": maps,
        "dialogues": p.dialogues.keys().collect::<Vec<_>>(),
        "quests": quests,
        "items": p.items.values().map(|i| format!("{}（{}）", i.id, i.name)).collect::<Vec<_>>(),
        "enemies": p.enemies.values().map(|e| format!("{}（{} HP{}）", e.id, e.name, e.hp)).collect::<Vec<_>>(),
        "encounters": p.encounters.values().map(|e| format!("{} = {}", e.id, e.enemies.join("+"))).collect::<Vec<_>>(),
        "errors": r.errors.len(),
        "warnings": r.warnings.len(),
        "raw_script_used": raw > 0,
    })
}

/// 找 rpg-player：與 rpg-mcp 同目錄，否則用 PATH。
fn player_path() -> PathBuf {
    let exe_name = if cfg!(windows) {
        "rpg-player.exe"
    } else {
        "rpg-player"
    };
    if let Ok(me) = std::env::current_exe() {
        if let Some(d) = me.parent() {
            let p = d.join(exe_name);
            if p.is_file() {
                return p;
            }
        }
    }
    PathBuf::from(exe_name)
}

fn export_game(a: &ExportArgs) -> Result<Value, Value> {
    let (dir, _) = load(&a.project_dir)?;
    let host = if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    };
    let target = a.target.as_deref().unwrap_or(host);
    if !["windows", "linux", "macos", "web"].contains(&target) {
        return Err(
            json!({"error": format!("target 只能是 windows、linux、macos 或 web，收到 {target}")}),
        );
    }
    let out = match &a.out_dir {
        Some(o) => PathBuf::from(o),
        None => dir
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."))
            .join("export")
            .join(target),
    };
    let mut cmd = Command::new(player_path());
    cmd.arg("export").arg(&dir).arg(&out);
    cmd.arg("--target").arg(target);
    let output = cmd
        .stdin(Stdio::null())
        .output()
        .map_err(|e| json!({"error": format!("無法執行 rpg-player：{e}；rpg-player 要和 rpg-mcp 放在同一個資料夾")}))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let v: Value = serde_json::from_str(&stdout).unwrap_or_else(
        |_| json!({"error": String::from_utf8_lossy(&output.stderr).trim().to_string()}),
    );
    if output.status.success() {
        Ok(v)
    } else {
        Err(v)
    }
}

fn launch(state: &mut State, project_dir: &str) -> Result<Value, Value> {
    let (dir, _) = load(project_dir)?;
    if let Some(child) = &mut state.preview {
        if matches!(child.try_wait(), Ok(None)) {
            return Ok(
                json!({"ok": true, "already_running": true, "note": "視窗已開啟；變更會自動熱重載"}),
            );
        }
    }
    let player = player_path();
    let child = Command::new(&player)
        .arg(&dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| {
            json!({
                "error": format!("無法啟動 {}：{e}", player.display()),
                "hint": "把 rpg-player 放在 rpg-mcp 同一個資料夾，或加進 PATH",
            })
        })?;
    state.preview = Some(child);
    Ok(
        json!({"ok": true, "launched": player.display().to_string(), "game_data": dir.display().to_string()}),
    )
}
