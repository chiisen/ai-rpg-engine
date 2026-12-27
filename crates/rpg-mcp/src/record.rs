//! 錄下 AI 用 rpg-mcp 做遊戲的過程（issue #76），給網頁的重播頁（replay.html）播放。
//!
//! 用法：`rpg-mcp --record 過程.jsonl`（或環境變數 RPG_MCP_RECORD）。每呼叫一次工具寫三種行：
//! - `{"t": 秒數, "kind": "call", "tool": 工具名稱, "args": {...}}`
//! - `{"t": 秒數, "kind": "result", "tool": 工具名稱, "ok": true, "text": 結果（太長會截斷）}`
//! - `{"t": 秒數, "kind": "files", "changed": {路徑: 內容}, "removed": [路徑]}`：這次呼叫後專案改了哪些檔案
//!   （第一次是整個專案），重播時遊戲畫面跟著換。
//!
//! 公開前要清掉的東西會先換掉：專案資料夾的路徑換成 `<專案>`，家目錄換成 `~`，使用者名稱換成 `<使用者>`；
//! 圖片（base64）不錄。

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde_json::{json, Value};

/// 結果文字最多錄幾個字。
const MAX_TEXT: usize = 2000;

pub struct Recorder {
    out: std::fs::File,
    start: Instant,
    /// 每個專案上一次錄到的檔案（算差異用）。
    last: BTreeMap<PathBuf, BTreeMap<String, String>>,
    /// 要換掉的字串（長的先換）。
    hide: Vec<(String, String)>,
}

impl Recorder {
    /// 命令列 `--record 檔案` 或環境變數 RPG_MCP_RECORD 有給就開始錄。
    pub fn from_env() -> Option<Recorder> {
        let mut args = std::env::args().skip(1);
        let mut path = std::env::var("RPG_MCP_RECORD").ok();
        while let Some(a) = args.next() {
            if a == "--record" {
                path = args.next();
            }
        }
        let path = path.filter(|p| !p.is_empty())?;
        match std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
        {
            Ok(out) => Some(Recorder::new(out)),
            Err(e) => {
                crate::log::line(&format!("無法開啟錄製檔 {path}：{e}"));
                None
            }
        }
    }

    pub fn new(out: std::fs::File) -> Recorder {
        let mut hide = Vec::new();
        for key in ["HOME", "USERPROFILE"] {
            if let Ok(h) = std::env::var(key) {
                if h.len() > 1 {
                    hide.push((h.clone(), "~".into()));
                    hide.push((h.replace('\\', "\\\\"), "~".into()));
                }
            }
        }
        for key in ["USER", "USERNAME"] {
            if let Ok(u) = std::env::var(key) {
                if u.len() > 2 {
                    hide.push((u, "<使用者>".into()));
                }
            }
        }
        Recorder {
            out,
            start: Instant::now(),
            last: BTreeMap::new(),
            hide,
        }
    }

    fn t(&self) -> f64 {
        (self.start.elapsed().as_secs_f64() * 10.0).round() / 10.0
    }

    fn write(&mut self, v: Value) {
        let _ = writeln!(self.out, "{v}");
        let _ = self.out.flush();
    }

    /// 把路徑、家目錄、使用者名稱換掉。
    fn clean_str(&self, s: &str, project: Option<&str>) -> String {
        let mut s = s.to_string();
        if let Some(p) = project.filter(|p| !p.is_empty()) {
            s = s.replace(p, "<專案>");
            s = s.replace(&p.replace('\\', "\\\\"), "<專案>");
        }
        for (from, to) in &self.hide {
            s = s.replace(from, to);
        }
        s
    }

    fn clean(&self, v: &Value, project: Option<&str>) -> Value {
        match v {
            Value::String(s) if s.len() > 4000 && !s.contains(' ') => json!("<圖片已省略>"),
            Value::String(s) => json!(self.clean_str(s, project)),
            Value::Array(a) => Value::Array(a.iter().map(|x| self.clean(x, project)).collect()),
            Value::Object(o) => Value::Object(
                o.iter()
                    .filter(|(k, _)| k.as_str() != crate::tools::IMAGE_KEY)
                    .map(|(k, x)| (k.clone(), self.clean(x, project)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }

    /// 錄一次工具呼叫：參數、結果，以及之後專案檔案的變化。
    pub fn record(&mut self, tool: &str, args: &Value, result: &Result<Value, Value>) {
        let project = args
            .get("project_dir")
            .and_then(Value::as_str)
            .map(str::to_string);
        let p = project.as_deref();
        let t = self.t();
        let call = json!({"t": t, "kind": "call", "tool": tool, "args": self.clean(args, p)});
        self.write(call);
        let (ok, v) = match result {
            Ok(v) => (true, v),
            Err(v) => (false, v),
        };
        let mut text = serde_json::to_string(&self.clean(v, p)).unwrap_or_default();
        if text.chars().count() > MAX_TEXT {
            text = text.chars().take(MAX_TEXT).collect::<String>() + "…";
        }
        self.write(json!({"t": t, "kind": "result", "tool": tool, "ok": ok, "text": text}));
        if let Some(dir) = p {
            self.record_files(Path::new(dir), t);
        }
    }

    fn record_files(&mut self, dir: &Path, t: f64) {
        let data = if dir.join("project.json").is_file() {
            dir.to_path_buf()
        } else {
            dir.join("game_data")
        };
        let Ok(p) = rpg_schema::Project::load_dir(&data) else {
            return;
        };
        let now: BTreeMap<String, String> = p.to_files().into_iter().collect();
        let before = self.last.get(dir).cloned().unwrap_or_default();
        let changed: serde_json::Map<String, Value> = now
            .iter()
            .filter(|(k, v)| before.get(*k) != Some(*v))
            .map(|(k, v)| (k.clone(), json!(self.clean_str(v, None))))
            .collect();
        let removed: Vec<&String> = before.keys().filter(|k| !now.contains_key(*k)).collect();
        if !changed.is_empty() || !removed.is_empty() {
            let line = json!({"t": t, "kind": "files", "changed": changed, "removed": removed});
            self.write(line);
        }
        self.last.insert(dir.to_path_buf(), now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_paths_and_records_file_changes() {
        let dir = std::env::temp_dir().join(format!("rpg-rec-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("rec.jsonl");
        let mut r = Recorder::new(std::fs::File::create(&log).unwrap());
        let proj = dir.join("game");
        let pdir = proj.display().to_string();
        let mut state = crate::tools::State::default();
        let args = json!({"project_dir": pdir, "title": "錄影測試"});
        let res = crate::tools::call(&mut state, "init_project", args.clone());
        r.record("init_project", &args, &res);
        let args = json!({"project_dir": pdir});
        let res = crate::tools::call(&mut state, "validate", args.clone());
        r.record("validate", &args, &res);
        let text = std::fs::read_to_string(&log).unwrap();
        assert!(!text.contains(&pdir), "路徑要換掉：{text}");
        let lines: Vec<Value> = text
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        let kinds: Vec<&str> = lines.iter().map(|l| l["kind"].as_str().unwrap()).collect();
        // 第一次呼叫有檔案（整個專案），驗證沒改檔案就沒有 files 行
        assert_eq!(kinds, ["call", "result", "files", "call", "result"]);
        assert!(lines[2]["changed"]["project.json"].is_string());
        assert_eq!(lines[0]["args"]["project_dir"], "<專案>");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
