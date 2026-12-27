//! 存檔保護：檢查碼、版本轉換、原子寫入、備份輪替、讀檔修復。
//!
//! 檔案格式：`{"format":"rpg-save","version":2,"checksum":"…","state":{…}}`。
//! 舊版（v1）直接就是 SaveState，讀得進來，下次存檔時會升級成新格式。

use serde_json::{json, Value};

use crate::{Engine, SaveState};

pub const FORMAT: &str = "rpg-save";
pub const FILE_VERSION: u32 = 2;
/// 保留幾份舊存檔（.bak1～.bak3）。
pub const BACKUPS: usize = 3;

/// FNV-1a 64 位元雜湊，16 進位。
pub(crate) fn checksum(text: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in text.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

/// 轉成存檔文字。
pub fn encode(state: &SaveState) -> String {
    let st = serde_json::to_value(state).unwrap_or(Value::Null);
    let sum = checksum(&serde_json::to_string(&st).unwrap_or_default());
    serde_json::to_string_pretty(&json!({
        "format": FORMAT,
        "version": FILE_VERSION,
        "checksum": sum,
        "state": st,
    }))
    .unwrap_or_default()
}

/// 讀存檔文字：檢查格式與檢查碼，必要時從舊版轉換。
pub fn decode(text: &str) -> Result<SaveState, String> {
    let v: Value = serde_json::from_str(text)
        .map_err(|e| format!("存檔不是完整的 JSON（可能寫到一半）：{e}"))?;
    if v.get("format").and_then(Value::as_str) == Some(FORMAT) {
        let version = v.get("version").and_then(Value::as_u64).unwrap_or(0) as u32;
        if version > FILE_VERSION {
            return Err(format!(
                "存檔版本 {version} 比遊戲新（{FILE_VERSION}），請更新遊戲"
            ));
        }
        let st = v.get("state").cloned().ok_or("存檔缺少 state")?;
        let expect = v.get("checksum").and_then(Value::as_str).unwrap_or("");
        let got = checksum(&serde_json::to_string(&st).unwrap_or_default());
        if expect != got {
            return Err("存檔檢查碼不符，檔案可能被截斷或改壞".into());
        }
        return serde_json::from_value(st).map_err(|e| format!("存檔內容格式錯誤：{e}"));
    }
    // v1：整個檔案就是 SaveState
    serde_json::from_value(v).map_err(|e| format!("存檔格式錯誤：{e}"))
}

/// 讀檔時對照目前的專案資料，修掉指到不存在東西的地方。回傳修過的說明。
pub fn repair(e: &mut Engine) -> Vec<String> {
    let mut notes = Vec::new();
    let cfg = e.game.project.config.clone();
    let to_start = |e: &mut Engine| {
        let start = e.game.maps.get(&cfg.start.map);
        let (x, y) = start
            .and_then(|m| m.spawns.get(&cfg.start.spawn).copied())
            .unwrap_or((0, 0));
        e.state.map = cfg.start.map.clone();
        e.state.x = x;
        e.state.y = y;
    };
    if !e.game.maps.contains_key(&e.state.map) {
        notes.push(format!("地圖 {} 已經不存在，回到起點", e.state.map));
        to_start(e);
    } else {
        let m = &e.game.maps[&e.state.map];
        if !m.in_bounds(e.state.x, e.state.y) || !e.cell_walkable_static(e.state.x, e.state.y) {
            notes.push(format!(
                "{} 的 ({}, {}) 已經不能站，回到起點",
                e.state.map, e.state.x, e.state.y
            ));
            to_start(e);
        }
    }
    let items = &e.game.project.items;
    let unknown: Vec<String> = e
        .state
        .inventory
        .iter()
        .filter(|(id, n)| !items.contains_key(*id) || **n == 0)
        .map(|(id, _)| id.clone())
        .collect();
    for id in unknown {
        e.state.inventory.remove(&id);
        if !items.contains_key(&id) {
            notes.push(format!("道具 {id} 已經不存在，從背包移除"));
        }
    }
    let p = &mut e.state.player;
    for slot in [&mut p.weapon, &mut p.armor] {
        if let Some(id) = slot.clone() {
            if !e.state.inventory.contains_key(&id) {
                notes.push(format!("裝備 {id} 不在背包裡，已卸下"));
                *slot = None;
            }
        }
    }
    let gone: Vec<String> = p
        .gear
        .iter()
        .filter(|(_, id)| !e.state.inventory.contains_key(*id))
        .map(|(k, _)| k.clone())
        .collect();
    for k in gone {
        if let Some(id) = p.gear.remove(&k) {
            notes.push(format!("裝備 {id} 不在背包裡，已卸下"));
        }
    }
    let quests = &e.game.project.quests;
    let gone: Vec<String> = e
        .state
        .quests
        .keys()
        .filter(|q| !quests.contains_key(*q))
        .cloned()
        .collect();
    for q in gone {
        e.state.quests.remove(&q);
        notes.push(format!("任務 {q} 已經不存在，移除進度"));
    }
    let p = &mut e.state.player;
    if p.max_hp <= 0 {
        p.max_hp = cfg.player.hp.max(1);
        notes.push("最大 HP 不正常，改回初始值".into());
    }
    if p.hp <= 0 || p.hp > p.max_hp {
        p.hp = p.hp.clamp(1, p.max_hp);
        notes.push("HP 超出範圍，已修正".into());
    }
    if p.gold < 0 {
        p.gold = 0;
        notes.push("金錢是負的，改成 0".into());
    }
    notes
}

#[cfg(not(target_arch = "wasm32"))]
mod disk {
    use std::io::Write;
    use std::path::{Path, PathBuf};

    use super::{decode, encode, BACKUPS};
    use crate::SaveState;

    pub fn backup_path(path: &Path, n: usize) -> PathBuf {
        let mut s = path.as_os_str().to_owned();
        s.push(format!(".bak{n}"));
        PathBuf::from(s)
    }

    /// 原子寫入並輪替備份：先寫暫存檔、確實寫到磁碟，舊檔依序變成 .bak1～.bak3，最後改名。
    pub fn write(path: &Path, state: &SaveState) -> std::io::Result<()> {
        let text = encode(state);
        let mut tmp = path.as_os_str().to_owned();
        tmp.push(".tmp");
        let tmp = PathBuf::from(tmp);
        {
            let mut f = std::fs::File::create(&tmp)?;
            f.write_all(text.as_bytes())?;
            f.sync_all()?;
        }
        // 確認暫存檔讀得回來才換上
        decode(&std::fs::read_to_string(&tmp)?).map_err(std::io::Error::other)?;
        if path.exists() {
            for n in (1..BACKUPS).rev() {
                let from = backup_path(path, n);
                if from.exists() {
                    std::fs::rename(&from, backup_path(path, n + 1))?;
                }
            }
            std::fs::rename(path, backup_path(path, 1))?;
        }
        std::fs::rename(&tmp, path)
    }

    /// 讀存檔；主檔壞了就依序試 .bak1～.bak3。回傳狀態、實際讀到的檔案、以及失敗的說明。
    pub fn read(path: &Path) -> Result<(SaveState, PathBuf, Vec<String>), Vec<String>> {
        let mut errors = Vec::new();
        let candidates =
            std::iter::once(path.to_path_buf()).chain((1..=BACKUPS).map(|n| backup_path(path, n)));
        for p in candidates {
            let Ok(text) = std::fs::read_to_string(&p) else {
                continue;
            };
            match decode(&text) {
                Ok(s) => return Ok((s, p, errors)),
                Err(e) => errors.push(format!("{}：{e}", p.display())),
            }
        }
        if errors.is_empty() {
            errors.push("找不到存檔".into());
        }
        Err(errors)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use disk::{backup_path, read, write};

#[cfg(test)]
mod tests {
    use super::*;
    use rpg_schema::{compile, template_project};

    fn engine() -> Engine {
        Engine::new(compile(&template_project(None)), 1)
    }

    #[test]
    fn roundtrip_and_detects_tampering() {
        let e = engine();
        let text = encode(&e.state);
        assert_eq!(decode(&text).unwrap(), e.state);
        let bad = text.replace("\"gold\": 20", "\"gold\": 99999");
        assert_ne!(bad, text);
        assert!(decode(&bad).unwrap_err().contains("檢查碼"));
        let cut = &text[..text.len() / 2];
        assert!(decode(cut).is_err());
        // 舊版純 SaveState 也讀得進來
        assert_eq!(decode(&e.state.to_json()).unwrap(), e.state);
    }

    #[test]
    fn repairs_dangling_references() {
        let mut e = engine();
        e.state.map = "deleted_map".into();
        e.state.inventory.insert("deleted_item".into(), 2);
        e.state.player.weapon = Some("sword_iron".into());
        e.state.player.hp = 0;
        let notes = repair(&mut e);
        assert_eq!(e.state.map, "village_01");
        assert!(!e.state.inventory.contains_key("deleted_item"));
        assert_eq!(e.state.player.weapon, None);
        assert!(e.state.player.hp >= 1);
        assert!(notes.len() >= 4, "{notes:?}");
        assert!(crate::invariants::check(&e).is_empty());
    }

    #[test]
    fn atomic_write_rotates_and_falls_back() {
        let dir = std::env::temp_dir().join(format!("rpg_save_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("save_1.json");
        let mut e = engine();
        for gold in [1, 2, 3, 4, 5] {
            e.state.player.gold = gold;
            write(&path, &e.state).unwrap();
        }
        assert!(backup_path(&path, 3).exists());
        assert!(!backup_path(&path, 4).exists());
        // 主檔寫壞（只剩一半）→ 退回 .bak1（金錢 4）
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, &text[..text.len() / 3]).unwrap();
        let (s, from, errs) = read(&path).unwrap();
        assert_eq!(s.player.gold, 4);
        assert_eq!(from, backup_path(&path, 1));
        assert_eq!(errs.len(), 1);
        std::fs::remove_dir_all(&dir).ok();
    }
}
