//! MCP 工具：init_project、get_summary、read_entry、find_references、apply_changes、validate、simulate、export_game、get_schema、launch_preview。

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
    /// windows（預設，執行檔 + game.json）或 web（瀏覽器版，含 serve.bat）。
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
            "description": "讀單一條目的完整 JSON：project、map、dialogue、quest、item、enemy、encounter。",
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
            "description": "一鍵匯出可以直接發給別人玩的資料夾：windows（rpg-player.exe + game.json）或 web（瀏覽器版）。只打包遊戲用到的圖片，專案自己的圖片會放進 game.json。回傳寫了哪些檔，以及 images_missing（找不到圖、會顯示成佔位方塊的名稱）。",
            "inputSchema": schema::<ExportArgs>(),
        }),
        json!({
            "name": "get_schema",
            "description": "取得某種條目（project、map、dialogue、quest、item、enemy、encounter）的 JSON Schema，寫錯欄位時用來查。",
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
    p.save_dir(&dir)
        .map_err(|e| json!({"ok": false, "error": format!("寫入失敗：{e}")}))?;
    Ok(json!({"ok": true, "changed": changed, "warnings": r.warnings}))
}

fn read_entry(p: &Project, kind: Kind, id: Option<&str>) -> Result<Value, Value> {
    let need_id = || id.ok_or_else(|| json!({"error": "需要 id"}));
    let not_found = |id: &str| json!({"error": format!("{} {id} 不存在", kind.as_str())});
    let v = match kind {
        Kind::Project => serde_json::to_value(&p.config),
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
        Kind::Encounter => {
            let id = need_id()?;
            serde_json::to_value(p.encounters.get(id).ok_or_else(|| not_found(id))?)
        }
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
    let target = a.target.as_deref().unwrap_or("windows");
    if target != "windows" && target != "web" {
        return Err(json!({"error": format!("target 只能是 windows 或 web，收到 {target}")}));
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
    if target == "web" {
        cmd.arg("--web");
    }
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
