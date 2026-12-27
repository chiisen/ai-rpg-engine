//! 語意檢查：資料格式都對、但玩起來會出問題的地方（軟鎖、旗標永遠不成立、沒用到的對話、買不起的商品）。
//! 都是警告；能自動修的附上 apply_changes 的變更清單（Issue.fix）。

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde_json::{json, Value};

use crate::issue::Issue;
use crate::model::{Block, LegendEntry};
use crate::project::Project;
use crate::refs::find_references;

fn tree(p: &Project) -> Value {
    json!({
        "project": p.config, "maps": p.maps, "dialogues": p.dialogues, "quests": p.quests,
        "items": p.items, "enemies": p.enemies, "encounters": p.encounters,
    })
}

/// 收集旗標與變數：被設定的（set_flag、set_var 指令）與被讀取的（條件裡的 flag／not_flag／var），附上讀取位置。
fn flags(v: &Value, path: &str, set: &mut BTreeSet<String>, read: &mut Vec<(String, String)>) {
    match v {
        Value::Object(o) => {
            let cmd = o.get("cmd").and_then(Value::as_str);
            let is_set = matches!(
                cmd,
                Some("set_flag") | Some("set_var") | Some("input_number")
            );
            for (k, x) in o {
                let here = format!("{path}.{k}");
                if let Value::String(s) = x {
                    // 變數和旗標共用名稱
                    if (k == "flag" || k == "var") && is_set {
                        set.insert(s.clone());
                    } else if (k == "flag" || k == "not_flag" || k == "var") && cmd.is_none() {
                        read.push((s.clone(), here.clone()));
                    }
                }
                flags(x, &here, set, read);
            }
        }
        Value::Array(a) => {
            for (i, x) in a.iter().enumerate() {
                flags(x, &format!("{path}[{i}]"), set, read);
            }
        }
        _ => {}
    }
}

/// 收集所有傳送指令的目的地圖。
fn teleports(v: &Value, out: &mut BTreeSet<String>) {
    match v {
        Value::Object(o) => {
            if o.get("cmd").and_then(Value::as_str) == Some("teleport") {
                if let Some(m) = o.get("map").and_then(Value::as_str) {
                    out.insert(m.to_string());
                }
            }
            o.values().for_each(|x| teleports(x, out));
        }
        Value::Array(a) => a.iter().for_each(|x| teleports(x, out)),
        _ => {}
    }
}

pub fn lint(p: &Project) -> Vec<Issue> {
    let mut out = Vec::new();
    let t = tree(p);

    // 1. 旗標永遠不成立
    let (mut set, mut read) = (BTreeSet::new(), Vec::new());
    flags(&t, "", &mut set, &mut read);
    let mut seen = BTreeSet::new();
    for (flag, path) in read {
        if !set.contains(&flag) && seen.insert(flag.clone()) {
            out.push(
                Issue::new(
                    "flag_never_set",
                    path.trim_start_matches('.').to_string(),
                    format!("條件用到旗標或變數「{flag}」，但沒有任何 set_flag 或 set_var 指令設定它，這個條件的結果永遠不會變"),
                )
                .hint("在對話選項、腳本或任務完成時加一個 {\"cmd\":\"set_flag\",\"flag\":\"…\"}；或檢查旗標名稱是否打錯"),
            );
        }
    }

    // 2. 沒用到的對話
    for id in p.dialogues.keys() {
        if find_references(p, id).is_empty() {
            out.push(
                Issue::new(
                    "dialogue_unused",
                    format!("dialogues.{id}"),
                    format!("對話「{id}」沒有任何 NPC、腳本、任務或選項用到，玩家看不到"),
                )
                .hint("接到 NPC 的 talk、腳本的 say 指令或其他對話的 next；確定不要就刪掉")
                .fix(json!([{"op": "delete", "kind": "dialogue", "id": id}])),
            );
        }
    }

    // 3. 軟鎖：走得進去、回不到起點的地圖
    let mut edges: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (mid, m) in &p.maps {
        let e = edges.entry(mid.clone()).or_default();
        for entry in m.legend.values() {
            if let LegendEntry::Block(Block::Door(d)) = entry {
                e.insert(d.door.clone());
            }
        }
        if let Some(n) = &m.neighbors {
            for t in [&n.north, &n.south, &n.east, &n.west].into_iter().flatten() {
                e.insert(t.clone());
            }
        }
    }
    let mut tele = BTreeSet::new();
    teleports(&t, &mut tele);
    let reach = |from: &str| -> BTreeSet<String> {
        let mut seen = BTreeSet::from([from.to_string()]);
        let mut q = VecDeque::from([from.to_string()]);
        while let Some(m) = q.pop_front() {
            // 傳送指令可能在任何地方觸發，保守地當作哪裡都能去
            for t in edges.get(&m).into_iter().flatten().chain(tele.iter()) {
                if p.maps.contains_key(t) && seen.insert(t.clone()) {
                    q.push_back(t.clone());
                }
            }
        }
        seen
    };
    let start = p.config.start.map.clone();
    if p.maps.contains_key(&start) {
        for m in reach(&start) {
            if m != start && !reach(&m).contains(&start) {
                out.push(
                    Issue::new(
                        "soft_lock",
                        format!("maps.{m}"),
                        format!("走進地圖「{m}」之後，沒有門、相鄰地圖或傳送能回到起點「{start}」，玩家會被困住"),
                    )
                    .hint(format!("在 {m} 加一個通往其他地圖的門，或設定 neighbors 指回來")),
                );
            }
        }
    }

    // 6. 文字控制碼拼錯（{color:…}、{icon:…}、{wait:…}、{speed:…}）
    for text in crate::i18n::display_strings(p) {
        let probs = crate::richtext::check(&text);
        if probs.is_empty() {
            continue;
        }
        let shown: String = text.chars().take(30).collect();
        out.push(
            Issue::new(
                "text_code_invalid",
                "texts",
                format!("「{shown}」：{}", probs.join("；")),
            )
            .hint("控制碼寫法：{color:red}…{/color}、{icon:道具ID}、{wait:0.5}、{speed:fast}"),
        );
    }
    // {icon:…} 要指到存在的道具
    for text in crate::i18n::display_strings(p) {
        for sp in crate::richtext::parse(&text) {
            if let crate::richtext::Span::Icon(id) = sp {
                if !p.items.contains_key(&id) {
                    out.push(Issue::new(
                        "text_code_invalid",
                        "texts",
                        format!("{{icon:{id}}} 找不到道具 {id}"),
                    ));
                }
            }
        }
    }

    // 5. 漏翻：有翻譯檔的語言，列出還沒翻的句子
    if !p.locales.is_empty() {
        let texts = crate::i18n::display_strings(p);
        for lang in p.locales.keys() {
            let t = crate::i18n::Translator::new(Some(p), lang);
            let missing: Vec<&String> = texts.iter().filter(|s| !t.has(s)).collect();
            if !missing.is_empty() {
                let list: Vec<String> = missing
                    .iter()
                    .take(20)
                    .map(|s| format!("「{s}」"))
                    .collect();
                out.push(
                    Issue::new(
                        "translation_missing",
                        format!("locales/{lang}.json"),
                        format!("{lang} 還有 {} 句沒翻譯：{}", missing.len(), list.join("、")),
                    )
                    .hint(format!(
                        "用 apply_changes 的 {{\"op\":\"upsert\",\"kind\":\"locale\",\"id\":\"{lang}\",\"data\":{{\"原文\":\"譯文\"}}}} 補上；原文要和畫面上的字完全一樣，可以保留 {{player}} 之類的空位"
                    )),
                );
            }
        }
    }

    // 4. 買不起的商品：沒有任何賺錢方式，價格又超過初始金錢
    let gold_source = p.enemies.values().any(|e| e.gold > 0)
        || serde_json::to_string(&t)
            .unwrap_or_default()
            .contains("\"give_gold\"");
    if !gold_source {
        let start_gold = p.config.player.gold;
        for (mid, m) in &p.maps {
            for (key, entry) in &m.legend {
                if let LegendEntry::Block(Block::Shop(s)) = entry {
                    for item in &s.shop {
                        if let Some(it) = p.items.get(item) {
                            if it.price > start_gold {
                                out.push(Issue::new(
                                    "shop_unaffordable",
                                    format!("maps.{mid}.legend.{key}.shop"),
                                    format!(
                                        "商店賣的「{}」要 {} 金，但初始只有 {start_gold} 金，遊戲裡也沒有任何賺錢方式（怪物都不給錢、沒有 give_gold）",
                                        it.name, it.price
                                    ),
                                ).hint("讓怪物掉錢、在寶箱或任務獎勵加 give_gold，或降低價格"));
                            }
                        }
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::template_project;

    #[test]
    fn template_is_clean() {
        let issues = lint(&template_project(None));
        assert!(issues.is_empty(), "{issues:#?}");
    }

    #[test]
    fn detects_problems() {
        let mut p = template_project(None);
        // 沒人用的對話
        let d = p.dialogues.values().next().unwrap().clone();
        p.dialogues.insert("dlg_orphan".into(), d);
        // 沒人設定的旗標
        let mut q = serde_json::to_value(&p.maps["village_01"]).unwrap();
        q["legend"]["G"]["open_when"] = json!({"flag": "never_set_flag"});
        p.maps
            .insert("village_01".into(), serde_json::from_value(q).unwrap());
        // 單向相鄰造成軟鎖：市集只能進不能出
        let mut m = serde_json::to_value(&p.maps["meadow_01"]).unwrap();
        m["neighbors"] = json!(null);
        let grid: Vec<String> = m["grid"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r.as_str().unwrap().replace(['.', ' '], "."))
            .collect();
        m["grid"] = json!(grid);
        p.maps
            .insert("meadow_01".into(), serde_json::from_value(m).unwrap());
        let codes: Vec<String> = lint(&p).into_iter().map(|i| i.code).collect();
        for c in ["dialogue_unused", "flag_never_set", "soft_lock"] {
            assert!(codes.iter().any(|x| x == c), "{c} 不在 {codes:?}");
        }
        let fix = lint(&p)
            .into_iter()
            .find(|i| i.code == "dialogue_unused")
            .unwrap()
            .fix
            .unwrap();
        let changes: Vec<crate::Change> = serde_json::from_value(*fix).unwrap();
        p.apply(&changes).unwrap();
        assert!(!p.dialogues.contains_key("dlg_orphan"));
    }
}
