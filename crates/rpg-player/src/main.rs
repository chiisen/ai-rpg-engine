//! rpg-player：AI 優先 RPG 引擎的播放器與 CLI。
//!
//! ```text
//! rpg-player [game_data 目錄]              開視窗遊玩（沒給目錄時找 ./game_data，再找 game.json，最後用內建範例）
//! rpg-player verify <game_data 目錄>       不開視窗，驗證；通過 exit 0，失敗 exit 1 並印出錯誤 JSON
//! rpg-player new <目錄>                    在 <目錄>/game_data 產生範例專案
//! rpg-player pack <game_data> [-o game.json] 打包成單一檔（WASM 與發行版載入用）
//! ```

mod app;
mod assets;
mod log;
#[cfg(not(target_arch = "wasm32"))]
mod watch;

use macroquad::prelude::*;

fn window_conf() -> Conf {
    Conf {
        window_title: "AI RPG Engine".to_string(),
        window_width: 1280,
        window_height: 720,
        high_dpi: true,
        window_resizable: true,
        ..Default::default()
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    use std::path::{Path, PathBuf};

    use rpg_schema::{bundle, unbundle, validate, Project};

    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str);
    match cmd {
        Some("-h" | "--help" | "help") => {
            println!(
                "rpg-player：AI 優先 RPG 引擎播放器\n\n\
                 用法：\n  \
                 rpg-player [game_data 目錄]               開視窗遊玩\n  \
                 rpg-player verify <game_data 目錄>        只驗證，不開視窗\n  \
                 rpg-player new <目錄>                     產生範例專案到 <目錄>/game_data\n  \
                 rpg-player pack <game_data> [-o game.json] 打包成單一檔\n\n\
                 遊戲中：方向鍵／WASD 移動，Space／Enter／Z 確認，Esc／X 取消與選單，F5 存檔，F9 讀檔"
            );
        }
        Some("verify") => {
            let dir = PathBuf::from(args.get(1).map(String::as_str).unwrap_or("game_data"));
            let dir = find_game_data(&dir).unwrap_or(dir);
            let report = match Project::load_dir(&dir) {
                Ok(p) => validate(&p),
                Err(errors) => rpg_schema::Report {
                    errors,
                    warnings: Vec::new(),
                },
            };
            println!(
                "{}",
                serde_json::to_string_pretty(&report).unwrap_or_default()
            );
            if report.ok() {
                eprintln!("驗證通過（{} 個警告）", report.warnings.len());
            } else {
                eprintln!("驗證失敗：{} 個錯誤", report.errors.len());
                std::process::exit(1);
            }
        }
        Some("new") => {
            let dir = PathBuf::from(args.get(1).map(String::as_str).unwrap_or("."));
            let target = dir.join("game_data");
            if target.join("project.json").exists() {
                eprintln!("{} 已經有專案了，不覆蓋。", target.display());
                std::process::exit(1);
            }
            let p = rpg_schema::template_project(None);
            match p.save_dir(&target) {
                Ok(_) => println!(
                    "已建立範例專案：{}\n執行：rpg-player {}",
                    target.display(),
                    target.display()
                ),
                Err(e) => {
                    eprintln!("寫入失敗：{e}");
                    std::process::exit(1);
                }
            }
        }
        Some("pack") => {
            let dir = PathBuf::from(args.get(1).map(String::as_str).unwrap_or("game_data"));
            let dir = find_game_data(&dir).unwrap_or(dir);
            let out = args
                .iter()
                .position(|a| a == "-o")
                .and_then(|i| args.get(i + 1))
                .cloned()
                .unwrap_or_else(|| "game.json".into());
            match Project::load_dir(&dir) {
                Ok(p) => {
                    let r = validate(&p);
                    if !r.ok() {
                        println!("{}", serde_json::to_string_pretty(&r).unwrap_or_default());
                        eprintln!("驗證失敗，不打包。");
                        std::process::exit(1);
                    }
                    if let Err(e) = std::fs::write(&out, bundle(&p)) {
                        eprintln!("寫入失敗：{e}");
                        std::process::exit(1);
                    }
                    println!("已打包：{out}");
                }
                Err(e) => {
                    println!("{}", serde_json::to_string_pretty(&e).unwrap_or_default());
                    std::process::exit(1);
                }
            }
        }
        _ => {
            log::init();
            // 決定要玩哪個專案
            let source = if let Some(arg) = cmd {
                let p = PathBuf::from(arg);
                if p.is_file() {
                    match std::fs::read_to_string(&p)
                        .map_err(|e| e.to_string())
                        .and_then(|t| unbundle(&t).map_err(|e| format!("{e:?}")))
                    {
                        Ok(proj) => app::Source::Bundle(Box::new(proj)),
                        Err(e) => {
                            eprintln!("讀取 {arg} 失敗：{e}");
                            std::process::exit(1);
                        }
                    }
                } else {
                    match find_game_data(&p) {
                        Some(d) => app::Source::Dir(d),
                        None => {
                            eprintln!("{arg} 裡找不到 project.json");
                            std::process::exit(1);
                        }
                    }
                }
            } else if let Some(d) = find_game_data(Path::new("game_data")) {
                app::Source::Dir(d)
            } else if let Some(proj) = exe_bundle() {
                app::Source::Bundle(Box::new(proj))
            } else {
                app::Source::Builtin
            };
            log::line(&format!("記錄檔：{}", log::path()));
            macroquad::Window::from_config(window_conf(), app::run(source));
        }
    }
}

/// dir 本身有 project.json 就是它；否則看 dir/game_data。
#[cfg(not(target_arch = "wasm32"))]
fn find_game_data(dir: &std::path::Path) -> Option<std::path::PathBuf> {
    if dir.join("project.json").is_file() {
        Some(dir.to_path_buf())
    } else if dir.join("game_data").join("project.json").is_file() {
        Some(dir.join("game_data"))
    } else {
        None
    }
}

/// 執行檔旁邊或目前目錄的 game.json。
#[cfg(not(target_arch = "wasm32"))]
fn exe_bundle() -> Option<rpg_schema::Project> {
    let mut candidates = vec![std::path::PathBuf::from("game.json")];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            candidates.push(d.join("game.json"));
        }
    }
    candidates
        .into_iter()
        .filter_map(|p| std::fs::read_to_string(p).ok())
        .find_map(|t| rpg_schema::unbundle(&t).ok())
}

#[cfg(target_arch = "wasm32")]
fn main() {
    log::init();
    macroquad::Window::from_config(window_conf(), app::run(app::Source::Web));
}
