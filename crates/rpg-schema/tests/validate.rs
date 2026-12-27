//! 驗證規則的測試：範例專案零錯誤，每個錯誤代碼至少一個案例。

use rpg_schema::model::*;
use rpg_schema::project::{Change, Kind, Op};
use rpg_schema::*;
use serde_json::json;

fn base() -> Project {
    template_project(None)
}

fn codes(p: &Project) -> Vec<String> {
    validate(p).errors.into_iter().map(|e| e.code).collect()
}

fn has(p: &Project, code: &str) -> bool {
    let r = validate(p);
    let ok = r.errors.iter().any(|e| e.code == code);
    if !ok {
        eprintln!("錯誤清單：{:#?}", r.errors);
    }
    ok
}

fn apply(p: &mut Project, changes: serde_json::Value) {
    let ch: Vec<Change> = serde_json::from_value(changes).unwrap();
    p.apply(&ch).unwrap();
}

#[test]
fn template_is_valid() {
    let r = validate(&base());
    assert!(r.errors.is_empty(), "範例專案有錯誤：{:#?}", r.errors);
    assert!(r.warnings.is_empty(), "範例專案有警告：{:#?}", r.warnings);
}

#[test]
fn template_roundtrips_through_files() {
    let p = base();
    let again = Project::parse_files(&p.to_files()).unwrap();
    assert_eq!(p, again);
    let b = bundle(&p);
    assert_eq!(unbundle(&b).unwrap(), p);
}

#[test]
fn grid_row_length() {
    let mut p = base();
    p.maps.get_mut("forest_01").unwrap().grid[2].push('.');
    assert!(has(&p, "grid_row_length"));
}

#[test]
fn grid_bad_char_and_legend_missing() {
    let mut p = base();
    let g = &mut p.maps.get_mut("forest_01").unwrap().grid;
    g[2] = g[2].replacen(',', " ", 1);
    assert!(has(&p, "grid_bad_char"));
    let mut p = base();
    let g = &mut p.maps.get_mut("forest_01").unwrap().grid;
    g[2] = g[2].replacen(',', "Q", 1);
    assert!(has(&p, "legend_missing"));
}

#[test]
fn unknown_tile() {
    let mut p = base();
    p.maps
        .get_mut("forest_01")
        .unwrap()
        .legend
        .insert("T".into(), LegendEntry::Tile("tre".into()));
    assert!(has(&p, "unknown_tile"));
    let r = validate(&p);
    assert!(r.errors[0].hint.as_deref().unwrap_or("").contains("tree"));
}

#[test]
fn single_instance_repeated() {
    let mut p = base();
    let g = &mut p.maps.get_mut("village_01").unwrap().grid;
    g[2] = g[2].replacen('.', "C", 1);
    assert!(has(&p, "single_instance_repeated"));
}

#[test]
fn unknown_reference_with_hint() {
    let mut p = base();
    apply(
        &mut p,
        json!([{"op": "upsert", "kind": "item", "data": {"id": "herb", "name": "藥草"}}]),
    );
    assert!(codes(&p).is_empty());
    if let Some(LegendEntry::Block(Block::Chest(c))) =
        p.maps.get_mut("village_01").unwrap().legend.get_mut("C")
    {
        c.chest = "sword_irn".into();
    }
    let r = validate(&p);
    let e = r
        .errors
        .iter()
        .find(|e| e.code == "unknown_reference")
        .unwrap();
    assert!(e.path.contains("legend.C"));
    assert!(e.hint.as_deref().unwrap().contains("sword_iron"));
}

#[test]
fn door_to_missing_spawn() {
    let mut p = base();
    if let Some(LegendEntry::Block(Block::Door(d))) =
        p.maps.get_mut("village_01").unwrap().legend.get_mut("D")
    {
        d.spawn = "nowhere".into();
    }
    assert!(has(&p, "unknown_reference"));
}

#[test]
fn spawn_not_walkable() {
    let mut p = base();
    if let Some(LegendEntry::Block(Block::Spawn(s))) =
        p.maps.get_mut("village_01").unwrap().legend.get_mut("@")
    {
        s.tile = Some("water".into());
    }
    assert!(has(&p, "spawn_not_walkable"));
}

#[test]
fn duplicate_npc() {
    let mut p = base();
    let m = p.maps.get_mut("forest_01").unwrap();
    m.legend.insert(
        "E".into(),
        LegendEntry::Block(Block::Npc(NpcBlock {
            npc: "elder".into(),
            name: None,
            sprite: None,
            talk: None,
            solid: true,
            tile: None,
            hidden_when: Default::default(),
            movement: None,
        })),
    );
    m.grid[6] = m.grid[6].replacen('.', "E", 1);
    assert!(has(&p, "duplicate_id"));
}

#[test]
fn quest_offer_has_choices() {
    let mut p = base();
    p.dialogues
        .get_mut("dlg_q_slime_offer")
        .unwrap()
        .choices
        .push(Choice {
            label: "好".into(),
            next: None,
            actions: vec![],
            when: Condition::default(),
        });
    assert!(has(&p, "quest_offer_has_choices"));
}

#[test]
fn start_missing() {
    let mut p = base();
    p.config.start.map = "nope".into();
    assert!(has(&p, "start_missing"));
}

#[test]
fn invalid_id() {
    let mut p = base();
    apply(
        &mut p,
        json!([{"op": "upsert", "kind": "item", "data": {"id": "Bad-Id", "name": "x"}}]),
    );
    assert!(has(&p, "invalid_id"));
}

#[test]
fn table_shape_and_parse_error() {
    let mut p = base();
    let ch: Vec<Change> = serde_json::from_value(json!([
        {"op": "upsert", "kind": "item", "data": {"cols": ["id", "nmae"], "rows": [["a", "x"]]}}
    ]))
    .unwrap();
    let e = p.apply(&ch).unwrap_err();
    assert_eq!(e[0].code, "table_shape");
    let ch: Vec<Change> = serde_json::from_value(json!([
        {"op": "upsert", "kind": "map", "id": "m", "data": {"grid": ["."], "legend": {".": {"chest": "a", "door": "b"}}}}
    ]))
    .unwrap();
    let e = p.apply(&ch).unwrap_err();
    assert_eq!(e[0].code, "parse_error");
    assert!(
        e[0].message.contains("剛好有一個積木鍵"),
        "{}",
        e[0].message
    );
}

#[test]
fn dialogue_cycle_is_only_warning() {
    let mut p = base();
    apply(
        &mut p,
        json!([{"op": "upsert", "kind": "dialogue", "id": "dlg_loop",
            "data": {"lines": ["再說一次？"], "choices": [{"label": "再一次", "next": "dlg_loop"}, {"label": "不用"}]}},
            {"op": "upsert", "kind": "dialogue", "id": "dlg_elder_idle",
            "data": {"lines": ["嗨"], "choices": [{"label": "聊聊", "next": "dlg_loop"}]}}]),
    );
    let r = validate(&p);
    assert!(r.errors.is_empty(), "{:#?}", r.errors);
    assert!(r.warnings.iter().any(|w| w.code == "dialogue_cycle"));
}

#[test]
fn batch_order_does_not_matter() {
    // 先寫引用者、後寫被引用者，在同一批裡應該通過。
    let mut p = base();
    apply(
        &mut p,
        json!([
            {"op": "upsert", "kind": "map", "data": {"id": "cave_01", "grid": ["#v#", "#D#"],
              "legend": {"#": "rock", "v": {"spawn": "default", "tile": "floor_stone"},
                         "D": {"door": "forest_01", "spawn": "from_village", "tile": "floor_stone"}}}},
            {"op": "upsert", "kind": "item", "data": {"cols": ["id", "name", "kind"], "rows": [["key_cave", "洞窟鑰匙", "key"]]}}
        ]),
    );
    let r = validate(&p);
    assert!(r.errors.is_empty(), "{:#?}", r.errors);
    assert!(r.warnings.iter().any(|w| w.code == "map_unreachable"));
}

#[test]
fn objective_and_condition_shape() {
    let mut p = base();
    p.quests.get_mut("q_slime").unwrap().objectives[0].collect = Some("potion_hp".into());
    assert!(has(&p, "objective_shape"));
    let mut p = base();
    p.quests.get_mut("q_slime").unwrap().requires = Condition {
        quest: Some("q_slime".into()),
        ..Default::default()
    };
    assert!(has(&p, "condition_shape"));
}

#[test]
fn schema_for_every_kind() {
    for k in [
        Kind::Project,
        Kind::Map,
        Kind::Dialogue,
        Kind::Quest,
        Kind::Item,
        Kind::Enemy,
        Kind::Encounter,
    ] {
        let s = rpg_schema::project::schema_for_kind(k);
        assert!(s.is_object());
    }
    let _ = Op::Delete;
}

#[test]
fn compile_template() {
    let g = compile(&base());
    let v = &g.maps["village_01"];
    assert_eq!(v.width, 14);
    assert_eq!(v.spawns["default"], (7, 5));
    assert!(v.instances.iter().any(|i| i.id == "elder"));
    assert!(v.instances.iter().any(|i| i.id == "village_01.C"));
    let f = &g.maps["forest_01"];
    assert_eq!(f.zones.len(), 1);
    assert!(f.zone_at.iter().filter(|z| z.is_some()).count() > 20);
}

#[test]
fn neighbors_checked() {
    let mut p = base();
    p.maps.get_mut("village_01").unwrap().neighbors = Some(Neighbors {
        east: Some("nowhere".into()),
        ..Default::default()
    });
    assert!(has(&p, "unknown_reference"));
    let mut p = base();
    p.maps.get_mut("meadow_01").unwrap().neighbors = None;
    let r = validate(&p);
    assert!(r.errors.is_empty(), "{:#?}", r.errors);
    assert!(r.warnings.iter().any(|w| w.code == "neighbor_one_way"));
}

#[test]
fn new_blocks_checked() {
    let mut p = base();
    if let Some(LegendEntry::Block(Block::Shop(s))) =
        p.maps.get_mut("meadow_01").unwrap().legend.get_mut("M")
    {
        s.shop.push("magic_wand".into());
    }
    assert!(has(&p, "unknown_reference"));
    let mut p = base();
    if let Some(LegendEntry::Block(Block::Sign(s))) =
        p.maps.get_mut("meadow_01").unwrap().legend.get_mut("s")
    {
        s.sign = " ".into();
    }
    assert!(has(&p, "invalid_value"));
    let mut p = base();
    if let Some(LegendEntry::Block(Block::Inn(s))) =
        p.maps.get_mut("meadow_01").unwrap().legend.get_mut("I")
    {
        s.inn = -1;
    }
    assert!(has(&p, "invalid_value"));
}

#[test]
fn skills_and_party_references() {
    use rpg_schema::model::{SkillKind, SkillLearn, Step};
    // 範例本身沒問題
    assert!(!has(&base(), "unknown_reference"));
    // 學了不存在的技能
    let mut p = base();
    p.config.player.skills.push(SkillLearn {
        skill: "nope".into(),
        level: 1,
    });
    assert!(has(&p, "unknown_reference"));
    // 回復技能沒寫回復量
    let mut p = base();
    let s = p.skills.get_mut("heal").unwrap();
    s.kind = SkillKind::Heal;
    s.heal = 0;
    assert!(has(&p, "invalid_value"));
    // 加入不存在的夥伴
    let mut p = base();
    p.encounters
        .get_mut("enc_forest_slime")
        .unwrap()
        .on_win
        .push(Step::JoinParty {
            member: "ghost".into(),
        });
    assert!(has(&p, "unknown_reference"));
}

#[test]
fn ui_config_kind_and_validation() {
    let mut p = base();
    apply(
        &mut p,
        json!([{"op": "upsert", "kind": "ui", "data": {
            "colors": {"accent": "#7ad7ff", "panel": "#3a2416cc"},
            "dialogue": {"position": "top", "font_size": 19},
            "hud": {"position": "bottom", "hints": false}
        }}]),
    );
    assert_eq!(p.config.ui.colors.accent.as_deref(), Some("#7ad7ff"));
    assert!(validate(&p).ok(), "{:#?}", validate(&p).errors);
    // 存檔再讀回來一樣
    let again = Project::parse_files(&p.to_files()).unwrap();
    assert_eq!(again.config.ui, p.config.ui);
    // 錯的顏色與超出範圍的數值
    p.config.ui.colors.text = Some("red".into());
    p.config.ui.font_scale = Some(3.0);
    assert_eq!(
        codes(&p).iter().filter(|c| *c == "invalid_value").count(),
        2,
        "{:?}",
        codes(&p)
    );
    // 刪除 ui 回到預設
    apply(&mut p, json!([{"op": "delete", "kind": "ui"}]));
    assert!(p.config.ui.is_default());
    assert_eq!(
        parse_color("#ff000080"),
        Some([1.0, 0.0, 0.0, 128.0 / 255.0])
    );
}
