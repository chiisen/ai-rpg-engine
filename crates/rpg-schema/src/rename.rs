//! 改名：把一個 ID 連同所有引用一起換成新名稱。
//!
//! 做法是把專案攤成 JSON 樹，換掉「值剛好等於舊 ID」的字串，再改掉以 ID 為鍵的條目，
//! 最後轉回 [`Project`]。顯示用的文字欄位（名稱、台詞）與列舉欄位不會被換。

use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::issue::valid_id;
use crate::project::Project;
use crate::refs::{defined_as, find_references};
use crate::synth::SOUND_EVENTS;
use crate::validate;

/// 這些欄位放的是給玩家看的文字或固定的列舉值，就算剛好等於 ID 也不換。
const SKIP_KEYS: &[&str] = &[
    "name",
    "title",
    "text",
    "label",
    "speaker",
    "description",
    "blocked_text",
    "lines",
    "message",
    "cmd",
    "state",
    "kind",
    "trigger",
    "skin",
    "hair",
    "hair_color",
    "outfit",
    "outfit_color",
    "accessory",
    "wave",
    "scale",
];

/// 改名結果。
#[derive(Debug, Clone, serde::Serialize)]
pub struct RenameReport {
    pub old_id: String,
    pub new_id: String,
    /// 舊 ID 定義在哪些種類（地圖、道具…）；空的代表它只是被引用的名稱，例如旗標或圖片。
    pub defined_as: Vec<&'static str>,
    /// 改掉的引用位置（改名前的路徑）。
    pub references: Vec<String>,
    /// 改名的條目鍵，例如 items.potion、project.characters.npc_hermit。
    pub renamed_keys: Vec<String>,
    /// 需要人或 AI 留意的地方。
    pub notes: Vec<String>,
}

/// 把 `old_id` 改成 `new_id`，回傳改好的專案（原專案不變）。
pub fn rename_id(
    p: &Project,
    old_id: &str,
    new_id: &str,
) -> Result<(Project, RenameReport), String> {
    if old_id == new_id {
        return Err("新舊 ID 相同".into());
    }
    if !valid_id(new_id) {
        return Err(format!(
            "新 ID「{new_id}」格式不合法：只能用小寫英文、數字和底線，且以英文開頭"
        ));
    }
    let defined = defined_as(p, old_id);
    let references = find_references(p, old_id);
    if defined.is_empty() && references.is_empty() {
        return Err(format!("專案裡找不到「{old_id}」"));
    }
    let real_kinds: Vec<_> = defined.iter().filter(|k| **k != "npc_or_gate").collect();
    if real_kinds.len() > 1 {
        return Err(format!(
            "「{old_id}」同時是 {}，引用分不出是哪一種，無法安全地自動改名",
            real_kinds
                .iter()
                .map(|k| **k)
                .collect::<Vec<_>>()
                .join("、")
        ));
    }
    if !defined_as(p, new_id).is_empty() || !find_references(p, new_id).is_empty() {
        return Err(format!("「{new_id}」已經在專案裡使用，請換一個名稱"));
    }
    if SOUND_EVENTS.contains(&old_id) && p.config.sounds.contains_key(old_id) {
        return Err(format!(
            "「{old_id}」是內建音效事件名稱，改名會讓自訂音效失效"
        ));
    }

    let mut tree = to_tree(p);
    let mut renamed_keys = Vec::new();
    replace_values(&mut tree, old_id, new_id, None);
    for col in [
        "maps",
        "dialogues",
        "quests",
        "items",
        "enemies",
        "encounters",
        "skills",
    ] {
        if tree
            .get_mut(col)
            .is_some_and(|v| rename_key(v, old_id, new_id))
        {
            renamed_keys.push(format!("{col}.{old_id}"));
        }
    }
    for col in [
        "tiles",
        "characters",
        "music",
        "sounds",
        "companions",
        "common_events",
    ] {
        let slot = tree.get_mut("project").and_then(|v| v.get_mut(col));
        if slot.is_some_and(|v| rename_key(v, old_id, new_id)) {
            renamed_keys.push(format!("project.{col}.{old_id}"));
        }
    }
    let out = from_tree(tree)?;

    let mut notes = Vec::new();
    if defined.contains(&"npc_or_gate") {
        let uses_default_sprite = p.maps.values().any(|m| {
            m.legend.values().any(|e| {
                matches!(e, crate::model::LegendEntry::Block(crate::model::Block::Npc(n))
                    if n.npc == old_id && n.sprite.is_none())
            })
        });
        if uses_default_sprite {
            notes.push(format!(
                "NPC 沒有指定 sprite，預設圖片會從 npc_{old_id} 變成 npc_{new_id}"
            ));
        }
    }
    let before = validate(p).ok();
    let after = validate(&out);
    if before && !after.ok() {
        return Err(format!(
            "改名後驗證失敗，沒有寫入：{}",
            after
                .errors
                .iter()
                .map(|e| e.message.clone())
                .collect::<Vec<_>>()
                .join("；")
        ));
    }
    Ok((
        out,
        RenameReport {
            old_id: old_id.into(),
            new_id: new_id.into(),
            defined_as: defined,
            references,
            renamed_keys,
            notes,
        },
    ))
}

fn to_value<T: serde::Serialize>(v: &T) -> Value {
    serde_json::to_value(v).unwrap_or(Value::Null)
}

fn to_tree(p: &Project) -> Value {
    let mut m = Map::new();
    m.insert("project".into(), to_value(&p.config));
    m.insert("maps".into(), to_value(&p.maps));
    m.insert("dialogues".into(), to_value(&p.dialogues));
    m.insert("quests".into(), to_value(&p.quests));
    m.insert("items".into(), to_value(&p.items));
    m.insert("enemies".into(), to_value(&p.enemies));
    m.insert("encounters".into(), to_value(&p.encounters));
    m.insert("skills".into(), to_value(&p.skills));
    m.insert("locales".into(), to_value(&p.locales));
    m.insert("plugins".into(), to_value(&p.plugins));
    Value::Object(m)
}

fn take<T: DeserializeOwned>(tree: &mut Value, key: &str) -> Result<T, String> {
    serde_json::from_value(tree[key].take()).map_err(|e| format!("改名後 {key} 無法轉回：{e}"))
}

fn from_tree(mut tree: Value) -> Result<Project, String> {
    Ok(Project {
        config: take(&mut tree, "project")?,
        maps: take(&mut tree, "maps")?,
        dialogues: take(&mut tree, "dialogues")?,
        quests: take(&mut tree, "quests")?,
        items: take(&mut tree, "items")?,
        enemies: take(&mut tree, "enemies")?,
        encounters: take(&mut tree, "encounters")?,
        skills: take(&mut tree, "skills")?,
        locales: take(&mut tree, "locales")?,
        plugins: take(&mut tree, "plugins")?,
    })
}

fn replace_values(v: &mut Value, old: &str, new: &str, key: Option<&str>) {
    let skip = key.is_some_and(|k| SKIP_KEYS.contains(&k));
    match v {
        Value::String(s) if s == old && !skip => *s = new.to_string(),
        Value::Array(a) => {
            for x in a {
                replace_values(x, old, new, key);
            }
        }
        Value::Object(o) => {
            for (k, x) in o.iter_mut() {
                replace_values(x, old, new, Some(k));
            }
        }
        _ => {}
    }
}

fn rename_key(v: &mut Value, old: &str, new: &str) -> bool {
    let Value::Object(o) = v else {
        return false;
    };
    match o.remove(old) {
        Some(x) => {
            o.insert(new.to_string(), x);
            true
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::template_project;

    #[test]
    fn renames_item_everywhere() {
        let p = template_project(None);
        let before = find_references(&p, "sword_iron").len();
        let (q, r) = rename_id(&p, "sword_iron", "sword_bronze").unwrap();
        assert!(q.items.contains_key("sword_bronze"));
        assert!(!q.items.contains_key("sword_iron"));
        assert_eq!(q.items["sword_bronze"].id, "sword_bronze");
        assert!(find_references(&q, "sword_iron").is_empty());
        assert_eq!(find_references(&q, "sword_bronze").len(), before);
        assert_eq!(r.references.len(), before);
        assert!(validate(&q).ok());
    }

    #[test]
    fn renames_map_and_dialogue() {
        let p = template_project(None);
        let (q, _) = rename_id(&p, "forest_01", "dark_forest").unwrap();
        assert!(q.maps.contains_key("dark_forest"));
        assert_eq!(q.maps["dark_forest"].id, "dark_forest");
        assert!(q.to_files().contains_key("maps/dark_forest.json"));
        assert!(validate(&q).ok());
        let (q, _) = rename_id(&p, "dlg_elder_idle", "dlg_elder_hello").unwrap();
        assert!(q.dialogues.contains_key("dlg_elder_hello"));
        assert!(validate(&q).ok());
    }

    #[test]
    fn renames_flag_and_npc() {
        let p = template_project(None);
        let (q, r) = rename_id(&p, "elder", "chief").unwrap();
        assert!(r.notes.is_empty(), "村長有指定 sprite：{:?}", r.notes);
        assert!(find_references(&q, "elder").is_empty());
        assert!(validate(&q).ok());
    }

    #[test]
    fn rejects_conflicts_and_bad_ids() {
        let p = template_project(None);
        assert!(rename_id(&p, "sword_iron", "potion_hp").is_err());
        assert!(rename_id(&p, "sword_iron", "Bad-Id").is_err());
        assert!(rename_id(&p, "no_such_thing", "x").is_err());
        assert!(rename_id(&p, "sword_iron", "sword_iron").is_err());
    }

    #[test]
    fn keeps_display_text() {
        let mut p = template_project(None);
        // 名稱剛好等於 ID 時，名稱不能被換掉
        p.items.get_mut("potion_hp").unwrap().name = "potion_hp".into();
        let (q, _) = rename_id(&p, "potion_hp", "potion_small").unwrap();
        assert_eq!(q.items["potion_small"].name, "potion_hp");
    }
}
