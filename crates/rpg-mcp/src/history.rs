//! 變更紀錄與復原：每次寫入前把 game_data 的 JSON 備份到 `game_data/.history/<編號>/`。
//!
//! 專案很小（幾十 KB），所以直接整份備份，復原時整份放回去，簡單可靠。

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rpg_schema::project::read_dir_files;
use serde::{Deserialize, Serialize};

/// 最多保留幾份。
pub const KEEP: usize = 20;
const DIR: &str = ".history";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    /// 資料夾名稱，也是排序依據。
    pub id: String,
    /// Unix 秒數。
    pub time: u64,
    /// 哪個工具寫入的、改了什麼。
    pub summary: String,
    /// 同時搬動的專案圖片（相對專案根目錄：舊路徑 → 新路徑），復原時搬回去。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub moved: Vec<(String, String)>,
}

fn history_dir(game_data: &Path) -> PathBuf {
    game_data.join(DIR)
}

/// 列出紀錄，新的在前。
pub fn list(game_data: &Path) -> Vec<Entry> {
    let Ok(rd) = std::fs::read_dir(history_dir(game_data)) else {
        return Vec::new();
    };
    let mut v: Vec<Entry> = rd
        .flatten()
        .filter_map(|e| {
            let t = std::fs::read_to_string(e.path().join("meta.json")).ok()?;
            serde_json::from_str(&t).ok()
        })
        .collect();
    v.sort_by(|a, b| b.id.cmp(&a.id));
    v
}

/// 寫入前呼叫：備份目前的 game_data。回傳紀錄編號。
pub fn snapshot(
    game_data: &Path,
    summary: &str,
    moved: Vec<(String, String)>,
) -> std::io::Result<String> {
    let files = read_dir_files(game_data)?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let base = format!("{:013}", now.as_millis());
    let hist = history_dir(game_data);
    let mut n = 0;
    let mut id = format!("{base}_{n:03}");
    while hist.join(&id).exists() {
        n += 1;
        id = format!("{base}_{n:03}");
    }
    let dir = hist.join(&id);
    for (rel, text) in &files {
        let target = dir.join("files").join(rel);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(target, text)?;
    }
    std::fs::create_dir_all(&dir)?;
    let entry = Entry {
        id: id.clone(),
        time: now.as_secs(),
        summary: summary.to_string(),
        moved,
    };
    std::fs::write(
        dir.join("meta.json"),
        serde_json::to_string_pretty(&entry).unwrap_or_default(),
    )?;
    for old in list(game_data).into_iter().skip(KEEP) {
        std::fs::remove_dir_all(hist.join(&old.id)).ok();
    }
    Ok(id)
}

/// 記下搬動的圖片（給已經 snapshot 過的紀錄補上）。
pub fn set_moved(game_data: &Path, id: &str, moved: Vec<(String, String)>) -> std::io::Result<()> {
    let path = history_dir(game_data).join(id).join("meta.json");
    let mut e: Entry = serde_json::from_str(&std::fs::read_to_string(&path)?)
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    e.moved = moved;
    std::fs::write(path, serde_json::to_string_pretty(&e).unwrap_or_default())
}

/// 退回最近 `steps` 次寫入。回傳被退回的紀錄（新的在前）。
pub fn undo(game_data: &Path, steps: usize) -> Result<Vec<Entry>, String> {
    let entries = list(game_data);
    if entries.is_empty() {
        return Err("沒有可以復原的紀錄".into());
    }
    let steps = steps.max(1);
    if steps > entries.len() {
        return Err(format!(
            "只有 {} 筆紀錄，無法退回 {steps} 步",
            entries.len()
        ));
    }
    let undone: Vec<Entry> = entries.into_iter().take(steps).collect();
    let target = undone.last().expect("至少一筆");
    let snap = history_dir(game_data).join(&target.id).join("files");
    let saved = read_dir_files(&snap).map_err(|e| format!("讀取備份失敗：{e}"))?;
    let current = read_dir_files(game_data).map_err(|e| format!("讀取專案失敗：{e}"))?;
    for rel in current.keys().filter(|k| !saved.contains_key(*k)) {
        std::fs::remove_file(game_data.join(rel)).map_err(|e| format!("刪除 {rel} 失敗：{e}"))?;
    }
    for (rel, text) in &saved {
        if current.get(rel) == Some(text) {
            continue;
        }
        let path = game_data.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(&path, text).map_err(|e| format!("寫回 {rel} 失敗：{e}"))?;
    }
    if let Some(root) = game_data.parent() {
        for e in &undone {
            for (old, new) in e.moved.iter().rev() {
                std::fs::rename(root.join(new), root.join(old)).ok();
            }
        }
    }
    for e in &undone {
        std::fs::remove_dir_all(history_dir(game_data).join(&e.id)).ok();
    }
    Ok(undone)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rpg_hist_{name}_{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        std::fs::create_dir_all(d.join("game_data/maps")).unwrap();
        d
    }

    #[test]
    fn undo_restores_files() {
        let root = tmp("a");
        let gd = root.join("game_data");
        std::fs::write(gd.join("project.json"), "v1").unwrap();
        std::fs::write(gd.join("maps/a.json"), "a").unwrap();

        snapshot(&gd, "第一次", vec![]).unwrap();
        std::fs::write(gd.join("project.json"), "v2").unwrap();
        std::fs::remove_file(gd.join("maps/a.json")).unwrap();
        std::fs::write(gd.join("maps/b.json"), "b").unwrap();

        snapshot(&gd, "第二次", vec![]).unwrap();
        std::fs::write(gd.join("project.json"), "v3").unwrap();

        assert_eq!(list(&gd).len(), 2);
        assert_eq!(list(&gd)[0].summary, "第二次");

        undo(&gd, 1).unwrap();
        assert_eq!(
            std::fs::read_to_string(gd.join("project.json")).unwrap(),
            "v2"
        );
        assert!(gd.join("maps/b.json").exists());

        undo(&gd, 1).unwrap();
        assert_eq!(
            std::fs::read_to_string(gd.join("project.json")).unwrap(),
            "v1"
        );
        assert!(gd.join("maps/a.json").exists(), "刪掉的檔案要回來");
        assert!(!gd.join("maps/b.json").exists(), "新增的檔案要刪掉");
        assert!(undo(&gd, 1).is_err());
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn undo_two_steps_and_moves_images_back() {
        let root = tmp("b");
        let gd = root.join("game_data");
        std::fs::create_dir_all(root.join("assets/sprites")).unwrap();
        std::fs::write(gd.join("project.json"), "v1").unwrap();
        snapshot(&gd, "改名", vec![]).unwrap();
        std::fs::write(gd.join("project.json"), "v2").unwrap();
        std::fs::write(root.join("assets/sprites/new.png"), "png").unwrap();
        let id = list(&gd)[0].id.clone();
        set_moved(
            &gd,
            &id,
            vec![(
                "assets/sprites/old.png".into(),
                "assets/sprites/new.png".into(),
            )],
        )
        .unwrap();
        snapshot(&gd, "再改", vec![]).unwrap();
        std::fs::write(gd.join("project.json"), "v3").unwrap();

        let undone = undo(&gd, 2).unwrap();
        assert_eq!(undone.len(), 2);
        assert_eq!(
            std::fs::read_to_string(gd.join("project.json")).unwrap(),
            "v1"
        );
        assert!(root.join("assets/sprites/old.png").exists());
        assert!(!root.join("assets/sprites/new.png").exists());
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn keeps_at_most_twenty() {
        let root = tmp("c");
        let gd = root.join("game_data");
        std::fs::write(gd.join("project.json"), "x").unwrap();
        for i in 0..25 {
            snapshot(&gd, &format!("{i}"), vec![]).unwrap();
        }
        let l = list(&gd);
        assert_eq!(l.len(), KEEP);
        assert_eq!(l[0].summary, "24");
        std::fs::remove_dir_all(&root).ok();
    }
}
