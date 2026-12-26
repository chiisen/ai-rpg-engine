//! 記錄檔：寫到執行檔旁邊的 rpg-mcp.log（每次啟動清空），記下每則收到的請求與回覆。
//! 寫不進去時改寫到暫存資料夾。

mod imp {
    use std::io::Write;
    use std::path::PathBuf;
    use std::sync::{Mutex, OnceLock};
    use std::time::Instant;

    struct Log {
        file: Option<std::fs::File>,
        path: PathBuf,
        start: Instant,
    }

    static LOG: OnceLock<Mutex<Log>> = OnceLock::new();

    fn open() -> Log {
        let mut candidates = Vec::new();
        if let Ok(exe) = std::env::current_exe() {
            if let Some(d) = exe.parent() {
                candidates.push(d.join("rpg-mcp.log"));
            }
        }
        candidates.push(std::env::temp_dir().join("rpg-mcp.log"));
        for p in candidates {
            if let Ok(f) = std::fs::File::create(&p) {
                return Log {
                    file: Some(f),
                    path: p,
                    start: Instant::now(),
                };
            }
        }
        Log {
            file: None,
            path: PathBuf::new(),
            start: Instant::now(),
        }
    }

    pub fn init() {
        let _ = LOG.get_or_init(|| Mutex::new(open()));
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            line(&format!("程式當掉：{info}"));
            prev(info);
        }));
        line(&format!(
            "rpg-mcp {} 啟動，參數：{:?}",
            env!("CARGO_PKG_VERSION"),
            std::env::args().skip(1).collect::<Vec<_>>()
        ));
    }

    pub fn line(msg: &str) {
        let Some(m) = LOG.get() else {
            return;
        };
        if let Ok(mut l) = m.lock() {
            let t = l.start.elapsed().as_secs_f32();
            if let Some(f) = &mut l.file {
                let _ = writeln!(f, "[{t:8.2}] {msg}");
                let _ = f.flush();
            }
        }
    }

    #[allow(dead_code)]
    pub fn path() -> String {
        LOG.get()
            .and_then(|m| m.lock().ok().map(|l| l.path.display().to_string()))
            .unwrap_or_default()
    }
}

pub use imp::*;

/// 截斷過長的文字。
pub fn clip(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let head: String = s.chars().take(max).collect();
        format!("{head}…（共 {} 字）", s.chars().count())
    }
}
