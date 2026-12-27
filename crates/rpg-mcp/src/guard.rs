//! 路徑限制（issue #80）：rpg-mcp 只動專案資料夾裡的檔案。
//!
//! - 匯出、預覽圖這類輸出路徑一律要在專案資料夾內：擋 `..`、絕對路徑跳出去、符號連結跳出去。
//! - 啟動時給 `--root 資料夾`（或環境變數 RPG_MCP_ROOT），所有 project_dir 都要在這個資料夾底下；
//!   網頁連本機 rpg-mcp（#78）時一定要設。
//! - 除錯快照只讀 `debug_report_*.json`。

use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;

use serde_json::{json, Value};

static ROOT: OnceLock<Option<PathBuf>> = OnceLock::new();

/// 設定允許的根資料夾（只在啟動時呼叫一次）。
pub fn set_root(dir: Option<PathBuf>) {
    let dir = dir.map(|d| real(&d));
    let _ = ROOT.set(dir);
}

/// 命令列 `--root 資料夾` 或環境變數 RPG_MCP_ROOT。
pub fn root_from_env() -> Option<PathBuf> {
    let mut args = std::env::args().skip(1);
    let mut root = std::env::var("RPG_MCP_ROOT").ok();
    while let Some(a) = args.next() {
        if a == "--root" {
            root = args.next();
        }
    }
    root.filter(|r| !r.is_empty()).map(PathBuf::from)
}

pub fn root() -> Option<&'static Path> {
    ROOT.get().and_then(|r| r.as_deref())
}

/// 只看字面把 `.`、`..` 消掉（不碰檔案系統）。
fn lexical(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// 實際位置：存在的部分照符號連結展開，還不存在的部分照字面接上。
fn real(p: &Path) -> PathBuf {
    let abs = if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(p)
    };
    let abs = lexical(&abs);
    let mut base = abs.clone();
    let mut rest: Vec<std::ffi::OsString> = Vec::new();
    loop {
        if let Ok(c) = base.canonicalize() {
            let mut out = c;
            for r in rest.iter().rev() {
                out.push(r);
            }
            return out;
        }
        match (base.file_name().map(|n| n.to_os_string()), base.parent()) {
            (Some(name), Some(parent)) => {
                rest.push(name);
                base = parent.to_path_buf();
            }
            _ => return abs,
        }
    }
}

/// p 在 base 裡面嗎（符號連結展開後）。
pub fn within(base: &Path, p: &Path) -> bool {
    real(p).starts_with(real(base))
}

/// 有設根資料夾時，project_dir 要在它底下。
pub fn check_project_dir(dir: &str) -> Result<(), Value> {
    match root() {
        Some(r) if !within(r, Path::new(dir)) => Err(json!({
            "error": format!("{dir} 不在允許的資料夾裡"),
            "hint": "這個 rpg-mcp 啟動時用 --root 限制了可以動的資料夾",
        })),
        _ => Ok(()),
    }
}

/// 使用者給的輸出路徑：相對路徑以專案根目錄為準，結果一定要在專案根目錄裡。
pub fn inside_project(project_root: &Path, user: &str) -> Result<PathBuf, Value> {
    let p = Path::new(user);
    let full = if p.is_absolute() {
        p.to_path_buf()
    } else {
        project_root.join(p)
    };
    if within(project_root, &full) {
        Ok(lexical(&full))
    } else {
        Err(json!({
            "error": format!("{user} 不在專案資料夾裡"),
            "hint": "輸出位置只能在專案資料夾裡面，例如 export/web",
        }))
    }
}

/// 除錯快照的路徑：檔名要是 debug_report_*.json；有根資料夾時要在它底下。
pub fn check_report(path: &str) -> Result<(), Value> {
    let name = Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    if !(name.starts_with("debug_report_") && name.ends_with(".json")) {
        return Err(json!({"error": "只能讀除錯快照 debug_report_*.json"}));
    }
    match root() {
        Some(r) if !within(r, Path::new(path)) => {
            Err(json!({"error": format!("{path} 不在允許的資料夾裡")}))
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_paths_stay_inside_the_project() {
        let base = std::env::temp_dir().join(format!("rpg-guard-{}", std::process::id()));
        std::fs::create_dir_all(base.join("export")).unwrap();
        assert!(inside_project(&base, "export/web").is_ok());
        assert!(inside_project(&base, "./export/../export/web").is_ok());
        assert!(inside_project(&base, "../outside").is_err());
        assert!(inside_project(&base, "export/../../outside").is_err());
        let abs_out = std::env::temp_dir().join("elsewhere");
        assert!(inside_project(&base, &abs_out.display().to_string()).is_err());
        assert!(inside_project(&base, &base.join("export/x").display().to_string()).is_ok());
        #[cfg(unix)]
        {
            // 專案裡的符號連結指到外面也擋
            let link = base.join("sneaky");
            let _ = std::fs::remove_file(&link);
            std::os::unix::fs::symlink(std::env::temp_dir(), &link).unwrap();
            assert!(inside_project(&base, "sneaky/x").is_err());
        }
        assert!(check_report("/tmp/debug_report_1.json").is_ok());
        assert!(check_report("/etc/passwd").is_err());
        assert!(check_report("C:/Users/me/.ssh/id_rsa").is_err());
        let _ = std::fs::remove_dir_all(&base);
    }
}
