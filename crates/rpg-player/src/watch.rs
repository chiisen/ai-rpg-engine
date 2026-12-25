//! 桌面端熱重載：監聽 game_data 與 assets 的檔案變更。

use std::path::Path;
use std::sync::mpsc::{channel, Receiver};

use notify::{RecommendedWatcher, RecursiveMode, Watcher};

pub struct Watch {
    _watcher: RecommendedWatcher,
    rx: Receiver<bool>,
}

impl Watch {
    pub fn new(game_data: &Path, assets: Option<&Path>) -> Option<Watch> {
        let (tx, rx) = channel();
        let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            if let Ok(ev) = res {
                let relevant = ev
                    .paths
                    .iter()
                    .any(|p| p.extension().is_some_and(|e| e == "json" || e == "png"));
                if relevant && !ev.kind.is_access() {
                    let _ = tx.send(
                        ev.paths
                            .iter()
                            .any(|p| p.extension().is_some_and(|e| e == "png")),
                    );
                }
            }
        })
        .ok()?;
        watcher.watch(game_data, RecursiveMode::Recursive).ok()?;
        if let Some(a) = assets {
            if a.is_dir() {
                let _ = watcher.watch(a, RecursiveMode::Recursive);
            }
        }
        Some(Watch {
            _watcher: watcher,
            rx,
        })
    }

    /// 回傳（有沒有變更、有沒有圖片變更）。
    pub fn poll(&self) -> (bool, bool) {
        let mut any = false;
        let mut png = false;
        while let Ok(is_png) = self.rx.try_recv() {
            any = true;
            png |= is_png;
        }
        (any, png)
    }
}
