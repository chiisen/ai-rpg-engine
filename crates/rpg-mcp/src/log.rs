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
        /// 已寫入的位元組數；超過上限就停止寫檔，避免記錄檔越長越大。
        written: u64,
    }

    /// 記錄檔大小上限。
    const MAX_BYTES: u64 = 4 * 1024 * 1024;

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
                    written: 0,
                };
            }
        }
        Log {
            file: None,
            path: PathBuf::new(),
            start: Instant::now(),
            written: 0,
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
            let text = format!("[{t:8.2}] {msg}");
            let over = l.written + text.len() as u64 > MAX_BYTES;
            l.written += text.len() as u64 + 1;
            if let Some(f) = &mut l.file {
                if over {
                    let _ = writeln!(f, "（記錄檔超過 4 MB，之後不再寫入；重新啟動會清空）");
                    l.file = None;
                } else {
                    let _ = writeln!(f, "{text}");
                    let _ = f.flush();
                }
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
