//! 不用檔案系統的工具（issue #77）：直接改記憶體裡的專案。rpg-mcp 用它們回答 get_summary、read_entry；
//! 網頁版的「MCP 工具台」用 [`call`] 在瀏覽器裡跑同一套工具，改的是遊樂場的專案。

use rpg_schema::model::{Block, LegendEntry, Talk};
use rpg_schema::project::schema_for_kind;
use rpg_schema::{validate, Change, Kind, Project};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
struct ReadArgs {
    kind: Kind,
    #[serde(default)]
    id: Option<String>,
}

#[derive(Deserialize)]
struct ApplyArgs {
    changes: Vec<Change>,
    #[serde(default)]
    dry_run: bool,
}

#[derive(Deserialize)]
struct GenArgs {
    id: String,
    kind: String,
    #[serde(default)]
    width: Option<usize>,
    #[serde(default)]
    height: Option<usize>,
    #[serde(default)]
    seed: Option<u64>,
    #[serde(default)]
    exits: Vec<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    dry_run: Option<bool>,
}

#[derive(Deserialize)]
struct SimArgs {
    #[serde(default)]
    goal: Option<String>,
    #[serde(default)]
    max_steps: Option<u32>,
    #[serde(default)]
    seed: Option<u64>,
}

#[derive(Deserialize)]
struct PluginRunArgs {
    call: String,
    #[serde(default)]
    args: serde_json::Map<String, Value>,
    #[serde(default)]
    game: serde_json::Map<String, Value>,
}

fn parse<T: for<'de> Deserialize<'de>>(args: Value) -> Result<T, Value> {
    serde_json::from_value(args).map_err(|e| json!({"error": format!("參數錯誤：{e}")}))
}

/// 在記憶體裡跑一個工具。回傳（結果, 專案有沒有改）；project_dir 這類檔案參數會被忽略。
pub fn call(p: &mut Project, name: &str, mut args: Value) -> Result<(Value, bool), Value> {
    if let Value::Object(o) = &mut args {
        o.remove("project_dir");
    } else if args.is_null() {
        args = json!({});
    }
    let read = |v: Value| Ok((v, false));
    match name {
        "get_summary" => read(summary(p)),
        "read_entry" => {
            let a: ReadArgs = parse(args)?;
            read(read_entry(p, a.kind, a.id.as_deref())?)
        }
        "find_references" => {
            let id = args
                .get("id")
                .and_then(Value::as_str)
                .ok_or_else(|| json!({"error": "需要 id"}))?
                .to_string();
            let refs = rpg_schema::find_references(p, &id);
            let defined = rpg_schema::refs::defined_as(p, &id);
            read(json!({"id": id, "defined_as": defined, "count": refs.len(), "references": refs}))
        }
        "apply_changes" => {
            let a: ApplyArgs = parse(args)?;
            let mut q = p.clone();
            let changed = q
                .apply(&a.changes)
                .map_err(|errors| json!({"ok": false, "errors": errors}))?;
            let r = validate(&q);
            if !r.ok() {
                return Err(json!({"ok": false, "errors": r.errors, "warnings": r.warnings}));
            }
            if a.dry_run {
                return read(
                    json!({"ok": true, "dry_run": true, "changed": changed, "warnings": r.warnings}),
                );
            }
            *p = q;
            Ok((
                json!({"ok": true, "changed": changed, "warnings": r.warnings}),
                true,
            ))
        }
        "validate" => {
            let r = validate(p);
            read(json!({"ok": r.ok(), "errors": r.errors, "warnings": r.warnings}))
        }
        "generate_map" => {
            use rpg_schema::mapgen::{generate, GenOptions, MapKind, Side};
            let a: GenArgs = parse(args)?;
            if !rpg_schema::issue::valid_id(&a.id) {
                return Err(json!({"error": format!("地圖 ID「{}」格式不合法", a.id)}));
            }
            if p.maps.contains_key(&a.id) {
                return Err(json!({"error": format!("地圖 {} 已經存在", a.id)}));
            }
            let exits = a
                .exits
                .iter()
                .map(|s| Side::parse(s))
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| json!({"error": e}))?;
            let g = generate(&GenOptions {
                id: a.id.clone(),
                name: a.name.clone(),
                kind: MapKind::parse(&a.kind).map_err(|e| json!({"error": e}))?,
                width: a.width.unwrap_or(20),
                height: a.height.unwrap_or(12),
                seed: a.seed.unwrap_or(1),
                exits,
            })
            .map_err(|e| json!({"error": e}))?;
            let dry = a.dry_run.unwrap_or(true);
            let out = json!({
                "ok": true,
                "dry_run": dry,
                "seed": g.seed,
                "exits": g.exits.iter().map(|(s, x, y)| json!({"side": s, "x": x, "y": y})).collect::<Vec<_>>(),
                "map": g.map,
                "next": if dry { "滿意的話用同樣參數加 dry_run: false 加進專案；不滿意就換 seed" } else { "已加進專案。接著用 apply_changes 放門、NPC，把出口接到其他地圖" },
            });
            if dry {
                return read(out);
            }
            p.maps.insert(a.id.clone(), g.map);
            Ok((out, true))
        }
        "simulate" => {
            let r = validate(p);
            if !r.ok() {
                return Err(json!({"error": "專案有錯誤，先修好再試玩", "errors": r.errors}));
            }
            let a: SimArgs = parse(args)?;
            let goal = rpg_core::sim::Goal::parse(a.goal.as_deref().unwrap_or(""))
                .map_err(|e| json!({"error": e}))?;
            let opts = rpg_core::sim::SimOptions {
                goal,
                max_steps: a.max_steps.unwrap_or(6000).clamp(1, 20_000),
                seed: a.seed.unwrap_or(1),
            };
            let report = rpg_core::sim::simulate(rpg_schema::compile(p), &opts);
            read(serde_json::to_value(report).unwrap_or_default())
        }
        "balance_report" => {
            let levels: Vec<u32> = args
                .get("levels")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let r = rpg_core::balance::report(&rpg_schema::compile(p), &levels);
            read(serde_json::to_value(r).unwrap_or_default())
        }
        "list_plugins" => {
            let pl = rpg_schema::plugins::Plugins::build(&p.plugins);
            read(json!({"plugins": pl.catalog()}))
        }
        "run_plugin" => {
            let a: PluginRunArgs = parse(args)?;
            let e = rpg_core::Engine::new(rpg_schema::compile(p), 1);
            let mut game = e.script_state();
            if let Some(g) = game.as_object_mut() {
                g.extend(a.game);
            }
            match e.game.plugins.try_call(&a.call, &game, &a.args) {
                Ok(result) => read(json!({"result": result, "game": game})),
                Err(err) => Err(json!({"error": err})),
            }
        }
        "get_schema" => {
            let a: ReadArgs = parse(args)?;
            read(schema_for_kind(a.kind))
        }
        _ => Err(
            json!({"error": format!("瀏覽器版沒有這個工具：{name}（需要讀寫檔案的工具要用本機的 rpg-mcp）")}),
        ),
    }
}

pub fn read_entry(p: &Project, kind: Kind, id: Option<&str>) -> Result<Value, Value> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tools_run_on_a_project_in_memory() {
        let mut p = rpg_schema::template_project(None);
        let (v, changed) = call(&mut p, "get_summary", json!({"project_dir": "忽略"})).unwrap();
        assert!(!changed);
        assert!(v["maps"].as_array().is_some_and(|m| !m.is_empty()));
        let changes = json!({"changes": [{"op": "upsert", "kind": "item", "id": "apple",
            "data": {"id": "apple", "name": "蘋果", "price": 5, "heal": 10}}]});
        let (_, changed) = call(&mut p, "apply_changes", changes).unwrap();
        assert!(changed && p.items.contains_key("apple"));
        // 驗證沒過就不改
        let bad =
            json!({"changes": [{"op": "upsert", "kind": "map", "id": "x", "data": {"id": "x"}}]});
        assert!(call(&mut p, "apply_changes", bad).is_err());
        assert!(!p.maps.contains_key("x"));
        let gen = json!({"id": "cave_x", "kind": "cave", "dry_run": false});
        let (_, changed) = call(&mut p, "generate_map", gen).unwrap();
        assert!(changed && p.maps.contains_key("cave_x"));
        assert!(call(&mut p, "export_game", json!({})).is_err());
    }
}
