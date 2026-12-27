//! 反向引用：找出專案裡哪些地方用到某個 ID。

use serde_json::{Map, Value};

use crate::project::Project;

/// 把專案攤成一棵 JSON 樹（表格資料轉成以 ID 為鍵的物件），方便搜尋。
fn tree(p: &Project) -> Value {
    let mut m = Map::new();
    let to = |v: &dyn erased::Ser| v.value();
    m.insert("project".into(), to(&p.config));
    m.insert("maps".into(), to(&p.maps));
    m.insert("dialogues".into(), to(&p.dialogues));
    m.insert("quests".into(), to(&p.quests));
    m.insert("items".into(), to(&p.items));
    m.insert("enemies".into(), to(&p.enemies));
    m.insert("encounters".into(), to(&p.encounters));
    m.insert("skills".into(), to(&p.skills));
    Value::Object(m)
}

mod erased {
    pub trait Ser {
        fn value(&self) -> serde_json::Value;
    }
    impl<T: serde::Serialize> Ser for T {
        fn value(&self) -> serde_json::Value {
            serde_json::to_value(self).unwrap_or(serde_json::Value::Null)
        }
    }
}

fn walk(v: &Value, path: &mut Vec<String>, id: &str, out: &mut Vec<String>) {
    match v {
        Value::String(s) if s == id => {
            // 條目自己的 id 欄位是定義，不算引用
            let is_definition = path.len() == 3 && path[2] == "id" && path[1] == id;
            if !is_definition {
                out.push(path.join("."));
            }
        }
        Value::Array(a) => {
            for (i, x) in a.iter().enumerate() {
                if let Some(last) = path.last_mut() {
                    let base = last.clone();
                    *last = format!("{base}[{i}]");
                    walk(x, path, id, out);
                    *path.last_mut().expect("剛設定過") = base;
                }
            }
        }
        Value::Object(o) => {
            for (k, x) in o {
                path.push(k.clone());
                walk(x, path, id, out);
                path.pop();
            }
        }
        _ => {}
    }
}

/// 回傳引用位置，例如 maps.village_01.legend.C.chest。
pub fn find_references(p: &Project, id: &str) -> Vec<String> {
    let t = tree(p);
    let mut out = Vec::new();
    walk(&t, &mut Vec::new(), id, &mut out);
    out
}

/// 這個 ID 定義在哪些種類裡（同一個 ID 可能同時是道具和對話）。
pub fn defined_as(p: &Project, id: &str) -> Vec<&'static str> {
    let mut v = Vec::new();
    if p.maps.contains_key(id) {
        v.push("map");
    }
    if p.dialogues.contains_key(id) {
        v.push("dialogue");
    }
    if p.quests.contains_key(id) {
        v.push("quest");
    }
    if p.items.contains_key(id) {
        v.push("item");
    }
    if p.enemies.contains_key(id) {
        v.push("enemy");
    }
    if p.encounters.contains_key(id) {
        v.push("encounter");
    }
    if p.skills.contains_key(id) {
        v.push("skill");
    }
    if p.config.companions.contains_key(id) {
        v.push("companion");
    }
    if p.config.common_events.contains_key(id) {
        v.push("common_event");
    }
    let npc_or_gate = p.maps.values().any(|m| {
        m.legend.values().any(|e| match e {
            crate::model::LegendEntry::Block(crate::model::Block::Npc(n)) => n.npc == id,
            crate::model::LegendEntry::Block(crate::model::Block::Gate(g)) => g.gate == id,
            _ => false,
        })
    });
    if npc_or_gate {
        v.push("npc_or_gate");
    }
    v
}

/// 遊戲會用到的所有圖片名稱（圖塊、角色、積木預設圖、怪物、道具、頭像）。
pub fn used_images(p: &Project) -> std::collections::BTreeSet<String> {
    use crate::model::{Block, LegendEntry};
    let mut out = std::collections::BTreeSet::new();
    let tile_sprite = |name: &str| -> String {
        p.config
            .tiles
            .get(name)
            .and_then(|t| t.sprite.clone())
            .unwrap_or_else(|| name.to_string())
    };
    for m in p.maps.values() {
        out.insert(tile_sprite(m.floor()));
        for e in m.legend.values() {
            match e {
                LegendEntry::Tile(t) => {
                    out.insert(tile_sprite(t));
                }
                LegendEntry::Block(b) => {
                    if let Some(t) = b.tile() {
                        out.insert(tile_sprite(t));
                    }
                    let (sprite, default): (Option<&String>, Vec<String>) = match b {
                        Block::Npc(n) => (n.sprite.as_ref(), vec![format!("npc_{}", n.npc)]),
                        Block::Chest(_) => (None, vec!["chest_closed".into(), "chest_open".into()]),
                        Block::Door(d) => (d.sprite.as_ref(), vec!["door".into()]),
                        Block::Gate(g) => (g.sprite.as_ref(), vec!["gate_closed".into()]),
                        Block::Script(s) => (s.sprite.as_ref(), vec![]),
                        Block::Shop(s) => (s.sprite.as_ref(), vec!["npc_merchant".into()]),
                        Block::Inn(s) => (s.sprite.as_ref(), vec!["npc_innkeeper".into()]),
                        Block::Sign(s) => (s.sprite.as_ref(), vec!["sign".into()]),
                        Block::SavePoint(s) => (s.sprite.as_ref(), vec!["save_crystal".into()]),
                        Block::Vehicle(v) => (v.sprite.as_ref(), vec!["boat".into()]),
                        _ => (None, vec![]),
                    };
                    match sprite {
                        Some(s) => {
                            out.insert(s.clone());
                        }
                        None => out.extend(default),
                    }
                }
            }
        }
    }
    if let Some(bg) = p
        .config
        .title_screen
        .as_ref()
        .and_then(|t| t.background.clone())
    {
        out.insert(bg);
    }
    let hero = &p.config.player.sprite;
    out.insert(hero.clone());
    for d in ["up", "down", "left", "right"] {
        out.insert(format!("{hero}_{d}"));
    }
    for e in p.enemies.values() {
        if let Some(s) = &e.sprite {
            out.insert(s.clone());
        }
    }
    for i in p.items.values() {
        if let Some(s) = &i.sprite {
            out.insert(s.clone());
        }
    }
    for d in p.dialogues.values() {
        let lines = d.lines.iter().flat_map(|l| [l.portrait(), l.bust()]);
        for s in [d.portrait.as_deref(), d.bust.as_deref()]
            .into_iter()
            .chain(lines)
            .flatten()
        {
            if s != "none" {
                out.insert(s.to_string());
            }
        }
    }
    // show_picture 用到的圖（指令散在對話、地圖、共用事件、遇敵、任務裡，用 JSON 找）
    fn pictures(v: &serde_json::Value, out: &mut std::collections::BTreeSet<String>) {
        match v {
            serde_json::Value::Object(o) => {
                if o.get("cmd").and_then(|c| c.as_str()) == Some("show_picture") {
                    if let Some(img) = o.get("image").and_then(|i| i.as_str()) {
                        out.insert(img.to_string());
                    }
                }
                o.values().for_each(|x| pictures(x, out));
            }
            serde_json::Value::Array(a) => a.iter().for_each(|x| pictures(x, out)),
            _ => {}
        }
    }
    for v in [
        serde_json::to_value(&p.dialogues),
        serde_json::to_value(&p.maps),
        serde_json::to_value(&p.config),
        serde_json::to_value(&p.encounters),
        serde_json::to_value(&p.quests),
    ]
    .into_iter()
    .flatten()
    {
        pictures(&v, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::template_project;

    #[test]
    fn finds_item_and_dialogue_refs() {
        let p = template_project(None);
        let r = find_references(&p, "sword_iron");
        assert!(
            r.iter().any(|x| x == "maps.village_01.legend.C.chest"),
            "{r:?}"
        );
        assert!(r.iter().any(|x| x.contains("open_when.has_item")), "{r:?}");
        assert!(
            !r.iter().any(|x| x == "items.sword_iron.id"),
            "定義不算引用"
        );
        let r = find_references(&p, "dlg_q_slime_offer");
        assert_eq!(r, vec!["quests.q_slime.offer".to_string()]);
        let r = find_references(&p, "potion_hp");
        assert!(
            r.iter()
                .any(|x| x.starts_with("quests.q_slime.on_accept[0]")),
            "{r:?}"
        );
        assert_eq!(defined_as(&p, "elder"), vec!["npc_or_gate"]);
        let imgs = used_images(&p);
        for n in [
            "grass",
            "water",
            "npc_elder",
            "npc_merchant",
            "save_crystal",
            "hero_up",
            "enemy_slime",
        ] {
            assert!(imgs.contains(n), "{n} 不在 {imgs:?}");
        }
    }
}
