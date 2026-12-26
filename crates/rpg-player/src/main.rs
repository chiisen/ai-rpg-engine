//! rpg-player：AI 優先 RPG 引擎的播放器與 CLI。
//!
//! ```text
//! rpg-player [game_data 目錄]              開視窗遊玩（沒給目錄時找 ./game_data，再找 game.json，最後用內建範例）
//! rpg-player verify <game_data 目錄>       不開視窗，驗證；通過 exit 0，失敗 exit 1 並印出錯誤 JSON
//! rpg-player new <目錄>                    在 <目錄>/game_data 產生範例專案
//! rpg-player pack <game_data> [-o game.json] 打包成單一檔（WASM 與發行版載入用）
//! rpg-player simulate <game_data> [目標]     自動試玩（目標：all_quests、quest:ID、item:ID、map:ID）
//! rpg-player export <game_data> <輸出資料夾> [--web]  匯出成可以直接發給別人玩的資料夾
//! rpg-player replay <debug_report.json> [步數]  載入 F12 除錯快照並重播
//! rpg-player coverage <game_data>          主線試玩＋亂按的覆蓋率
//! rpg-player fuzz <game_data> [--seeds N] [--steps N] [--seconds N] [--out 資料夾]  亂按測試
//! ```

mod app;
mod assets;
mod audio;
#[cfg(not(target_arch = "wasm32"))]
mod export;
mod log;
mod perf;
#[cfg(not(target_arch = "wasm32"))]
mod watch;

use macroquad::prelude::*;

/// 記錄記憶體用量（F3 面板、除錯快照、長時間測試用）。
#[global_allocator]
static GLOBAL: perf::CountingAlloc = perf::CountingAlloc;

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

    use rpg_schema::{unbundle, validate, Project};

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
                 rpg-player pack <game_data> [-o game.json] 打包成單一檔\n  \
                 rpg-player simulate <game_data> [目標]    自動試玩，目標預設完成所有任務\n  \
                 rpg-player export <game_data> <資料夾> [--web] 匯出成可發佈的遊戲資料夾\n  \
                 rpg-player replay <快照檔> [步數]         載入 F12 除錯快照並重播\n  \
                 rpg-player fuzz <game_data> [--seconds N] 亂按測試，抓當機與狀態錯誤\n\n\
                 遊戲中：方向鍵／WASD 移動，Space／Enter／Z 確認，Esc／X 取消與選單，F5 存檔，F9 讀檔，\
                 F2 切換平滑畫面，F12 存除錯快照"
            );
        }
        Some("export") => {
            let dir = PathBuf::from(args.get(1).map(String::as_str).unwrap_or("game_data"));
            let dir = find_game_data(&dir).unwrap_or(dir);
            let web = args.iter().any(|a| a == "--web");
            let Some(out) = args.iter().skip(2).find(|a| !a.starts_with("--")) else {
                eprintln!("用法：rpg-player export <game_data> <輸出資料夾> [--web]");
                std::process::exit(2);
            };
            let p = match Project::load_dir(&dir) {
                Ok(p) => p,
                Err(errors) => {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&errors).unwrap_or_default()
                    );
                    std::process::exit(1);
                }
            };
            let r = validate(&p);
            if !r.ok() {
                println!("{}", serde_json::to_string_pretty(&r).unwrap_or_default());
                eprintln!("驗證失敗，不匯出。");
                std::process::exit(1);
            }
            match export::export(&dir, &p, Path::new(out), web) {
                Ok(rep) => {
                    println!("{}", serde_json::to_string_pretty(&rep).unwrap_or_default());
                    eprintln!("已匯出到 {out}");
                }
                Err(e) => {
                    println!("{}", serde_json::json!({ "error": e }));
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        Some("fuzz") => {
            // rpg-player fuzz <game_data> [--seeds N] [--steps N] [--seconds N] [--out 資料夾]
            use rpg_core::fuzz::{finding_report, fuzz, FuzzOptions};
            let dir = PathBuf::from(args.get(1).map(String::as_str).unwrap_or("game_data"));
            let dir = find_game_data(&dir).unwrap_or(dir);
            let p = Project::load_dir(&dir).unwrap_or_else(|errors| {
                eprintln!(
                    "讀取失敗：{}",
                    serde_json::to_string_pretty(&errors).unwrap_or_default()
                );
                std::process::exit(1);
            });
            let flag = |name: &str| {
                args.iter()
                    .position(|a| a == name)
                    .and_then(|i| args.get(i + 1))
                    .cloned()
            };
            let opts = FuzzOptions {
                // 只給時間上限時，一直換種子跑到時間到
                seeds: flag("--seeds").and_then(|v| v.parse().ok()).unwrap_or(
                    if flag("--seconds").is_some() {
                        u32::MAX
                    } else {
                        20
                    },
                ),
                steps: flag("--steps").and_then(|v| v.parse().ok()).unwrap_or(5000),
                seconds: flag("--seconds").and_then(|v| v.parse().ok()),
                ..Default::default()
            };
            let out = flag("--out")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."));
            let game = rpg_schema::compile(&p);
            let s = fuzz(&game, &opts);
            println!("{}", serde_json::to_string_pretty(&s).unwrap_or_default());
            for f in &s.findings {
                let r = finding_report(&game, rpg_schema::bundle(&p), f, env!("CARGO_PKG_VERSION"));
                let _ = std::fs::create_dir_all(&out);
                let path = out.join(format!("fuzz_report_{}_{}.json", f.code, f.seed));
                if std::fs::write(&path, serde_json::to_string_pretty(&r).unwrap_or_default())
                    .is_ok()
                {
                    eprintln!(
                        "發現 {}：{}（縮小成 {} 步）→ {}",
                        f.code,
                        f.message,
                        f.minimized_steps,
                        path.display()
                    );
                }
            }
            eprintln!(
                "亂按 {} 輪、{} 步、{:.1} 秒，發現 {} 個問題",
                s.runs,
                s.presses,
                s.seconds,
                s.findings.len()
            );
            if !s.findings.is_empty() {
                std::process::exit(1);
            }
        }
        Some("coverage") => {
            // rpg-player coverage <game_data>：主線試玩＋亂按的覆蓋率
            let dir = PathBuf::from(args.get(1).map(String::as_str).unwrap_or("game_data"));
            let dir = find_game_data(&dir).unwrap_or(dir);
            let p = Project::load_dir(&dir).unwrap_or_else(|errors| {
                eprintln!(
                    "讀取失敗：{}",
                    serde_json::to_string_pretty(&errors).unwrap_or_default()
                );
                std::process::exit(1);
            });
            let r = rpg_core::coverage::coverage(
                &rpg_schema::compile(&p),
                3,
                &rpg_core::fuzz::FuzzOptions {
                    seeds: 20,
                    steps: 3000,
                    ..Default::default()
                },
            );
            println!("{}", serde_json::to_string_pretty(&r).unwrap_or_default());
            eprintln!(
                "覆蓋率：地圖 {}%、格子 {}%、對話 {}%、寶箱與事件 {}%、怪物 {}%、商店 {}%",
                r.maps.percent,
                r.tiles.percent,
                r.dialogues.percent,
                r.one_time_objects.percent,
                r.enemies.percent,
                r.shops.percent
            );
        }
        Some("replay") => {
            // rpg-player replay <快照檔> [步數]：載入 F12 除錯快照並重播
            let Some(path) = args.get(1) else {
                eprintln!("用法：rpg-player replay <debug_report_*.json> [只重播前幾步]");
                std::process::exit(2);
            };
            let text = std::fs::read_to_string(path).unwrap_or_else(|e| {
                eprintln!("讀不到 {path}：{e}");
                std::process::exit(1);
            });
            let report: rpg_core::debug::DebugReport =
                serde_json::from_str(&text).unwrap_or_else(|e| {
                    eprintln!("快照格式錯誤：{e}");
                    std::process::exit(1);
                });
            let stop = args.get(2).and_then(|s| s.parse().ok());
            match rpg_core::debug::replay(&report, stop) {
                Ok(r) => {
                    println!("{}", serde_json::to_string_pretty(&r).unwrap_or_default());
                    if r.matches {
                        eprintln!("重播 {} 步，和快照完全一致", r.replayed);
                    } else if stop.is_some() {
                        eprintln!("重播前 {} 步（共 {} 步）", r.replayed, report.inputs.len());
                    } else {
                        eprintln!("重播 {} 步，和快照不一致：{:?}", r.replayed, r.differences);
                        std::process::exit(1);
                    }
                }
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        Some("simulate") => {
            use rpg_core::sim::{simulate, Goal, SimOptions};
            let dir = PathBuf::from(args.get(1).map(String::as_str).unwrap_or("game_data"));
            let dir = find_game_data(&dir).unwrap_or(dir);
            let p = match Project::load_dir(&dir) {
                Ok(p) => p,
                Err(errors) => {
                    eprintln!(
                        "讀取失敗：{}",
                        serde_json::to_string_pretty(&errors).unwrap_or_default()
                    );
                    std::process::exit(1);
                }
            };
            let report = validate(&p);
            if !report.ok() {
                eprintln!(
                    "專案有錯誤，先修好再試玩：{}",
                    serde_json::to_string_pretty(&report.errors).unwrap_or_default()
                );
                std::process::exit(1);
            }
            let goal = match Goal::parse(args.get(2).map(String::as_str).unwrap_or("")) {
                Ok(g) => g,
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(2);
                }
            };
            let r = simulate(
                rpg_schema::compile(&p),
                &SimOptions {
                    goal,
                    ..Default::default()
                },
            );
            println!("{}", serde_json::to_string_pretty(&r).unwrap_or_default());
            if r.goal_reached {
                eprintln!("試玩成功：{}（按了 {} 次鍵）", r.goal, r.presses);
            } else {
                eprintln!("試玩沒有達成：{}", r.goal);
                std::process::exit(1);
            }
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
                    let images = export::project_images(&dir, &p);
                    if let Err(e) =
                        std::fs::write(&out, rpg_schema::bundle_with_images(&p, &images))
                    {
                        eprintln!("寫入失敗：{e}");
                        std::process::exit(1);
                    }
                    println!("已打包：{out}（附帶 {} 張圖片）", images.len());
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
                        .and_then(|t| {
                            unbundle(&t)
                                .map(|proj| (proj, rpg_schema::bundle_images(&t)))
                                .map_err(|e| format!("{e:?}"))
                        }) {
                        Ok((proj, imgs)) => app::Source::Bundle(Box::new(proj), imgs),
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
            } else if let Some((proj, imgs)) = exe_bundle() {
                app::Source::Bundle(Box::new(proj), imgs)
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
fn exe_bundle() -> Option<(
    rpg_schema::Project,
    std::collections::BTreeMap<String, Vec<u8>>,
)> {
    let mut candidates = vec![std::path::PathBuf::from("game.json")];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            candidates.push(d.join("game.json"));
        }
    }
    candidates
        .into_iter()
        .filter_map(|p| std::fs::read_to_string(p).ok())
        .find_map(|t| {
            rpg_schema::unbundle(&t)
                .ok()
                .map(|p| (p, rpg_schema::bundle_images(&t)))
        })
}

#[cfg(target_arch = "wasm32")]
fn main() {
    log::init();
    macroquad::Window::from_config(window_conf(), app::run(app::Source::Web));
}
