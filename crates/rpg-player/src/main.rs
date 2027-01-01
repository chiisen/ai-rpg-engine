//! rpg-player：AI 優先 RPG 引擎的播放器與 CLI。
//!
//! ```text
//! rpg-player [game_data 目錄]              開視窗遊玩（沒給目錄時找 ./game_data，再找 game.json，最後用內建範例）
//! rpg-player verify <game_data 目錄>       不開視窗，驗證；通過 exit 0，失敗 exit 1 並印出錯誤 JSON
//! rpg-player new <目錄>                    在 <目錄>/game_data 產生範例專案
//! rpg-player pack <game_data> [-o game.json] 打包成單一檔（WASM 與發行版載入用）
//! rpg-player simulate <game_data> [目標]     自動試玩（目標：all_quests、quest:ID、item:ID、map:ID）
//! rpg-player export <game_data> <輸出資料夾> [--web | --target windows|linux|macos|web]  匯出成可以直接發給別人玩的資料夾
//! rpg-player replay <debug_report.json> [步數]  載入 F12 除錯快照並重播
//! rpg-player coverage <game_data>          主線試玩＋亂按的覆蓋率
//! rpg-player stress <目錄>                   產生壓力測試專案（大地圖、很多 NPC）
//! rpg-player bench <game_data>               量載入、編譯、按鍵處理速度
//! rpg-player fuzz <game_data> [--seeds N] [--steps N] [--seconds N] [--out 資料夾]  亂按測試
//! ```

mod app;
mod assets;
mod audio;
mod bridge;
#[cfg(not(target_arch = "wasm32"))]
mod export;
mod fontprune;
mod gamepad;
mod glyphs;
mod log;
mod perf;
mod storage;
#[cfg(not(target_arch = "wasm32"))]
mod watch;
mod wood;

use macroquad::prelude::*;

/// 記錄記憶體用量（F3 面板、除錯快照、長時間測試用）。
#[global_allocator]
static GLOBAL: perf::CountingAlloc = perf::CountingAlloc;

fn window_conf() -> Conf {
    // RPG_WINDOW_SIZE=390x844 用來測試手機直式畫面（截圖測試用）
    let (w, h) = std::env::var("RPG_WINDOW_SIZE")
        .ok()
        .and_then(|v| {
            let (a, b) = v.split_once('x')?;
            Some((a.parse().ok()?, b.parse().ok()?))
        })
        .unwrap_or((1280, 720));
    Conf {
        window_title: "AI RPG Engine".to_string(),
        window_width: w,
        window_height: h,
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
                 rpg-player export <game_data> <資料夾> [--web | --target windows|linux|macos] 匯出成可發佈的遊戲資料夾\n  \
                 rpg-player replay <快照檔> [步數]         載入 F12 除錯快照並重播\n  \
                 rpg-player fuzz <game_data> [--seconds N] 亂按測試，抓當機與狀態錯誤\n\n\
                 遊戲中：方向鍵／WASD 移動，Space／Enter／Z 確認，Esc／X 取消與選單，F5 存檔，F9 讀檔，\
                 F2 切換平滑畫面，F12 存除錯快照"
            );
        }
        Some("export") => {
            let dir = PathBuf::from(args.get(1).map(String::as_str).unwrap_or("game_data"));
            let dir = find_game_data(&dir).unwrap_or(dir);
            let target = if args.iter().any(|a| a == "--web") {
                "web".to_string()
            } else {
                args.iter()
                    .position(|a| a == "--target")
                    .and_then(|i| args.get(i + 1).cloned())
                    .unwrap_or_else(|| export::host_target().to_string())
            };
            let target_value = args
                .iter()
                .position(|a| a == "--target")
                .and_then(|i| args.get(i + 1));
            let Some(out) = args
                .iter()
                .skip(2)
                .find(|a| !a.starts_with("--") && Some(*a) != target_value)
            else {
                eprintln!("用法：rpg-player export <game_data> <輸出資料夾> [--web | --target windows|linux|macos|web]");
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
            match export::export(&dir, &p, Path::new(out), &target) {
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
        Some("stress") => {
            // rpg-player stress <目錄>：產生壓力測試專案（64×48 大地圖、60 個 NPC）
            let dir = PathBuf::from(args.get(1).map(String::as_str).unwrap_or("stress"));
            let p = stress_project();
            let r = validate(&p);
            if !r.ok() {
                eprintln!(
                    "壓力專案沒通過驗證：{}",
                    serde_json::to_string_pretty(&r.errors).unwrap_or_default()
                );
                std::process::exit(1);
            }
            match p.save_dir(&dir.join("game_data")) {
                Ok(_) => println!("已建立壓力測試專案：{}", dir.display()),
                Err(e) => {
                    eprintln!("寫入失敗：{e}");
                    std::process::exit(1);
                }
            }
        }
        Some("golden") => {
            // rpg-player golden [game_data] [輸出檔]：產生黃金破關紀錄（不給 game_data 就用內建範例）
            let p = match args.get(1) {
                Some(d) => {
                    let dir = PathBuf::from(d);
                    let dir = find_game_data(&dir).unwrap_or(dir);
                    Project::load_dir(&dir).unwrap_or_else(|errors| {
                        eprintln!(
                            "{}",
                            serde_json::to_string_pretty(&errors).unwrap_or_default()
                        );
                        std::process::exit(1);
                    })
                }
                None => rpg_schema::template_project(None),
            };
            let out = args
                .get(2)
                .map(String::as_str)
                .unwrap_or("tests/golden/sample.json");
            match rpg_core::regress::make_golden(rpg_schema::compile(&p), 1, "all_quests") {
                Ok(g) => {
                    if let Some(dir) = std::path::Path::new(out).parent() {
                        let _ = std::fs::create_dir_all(dir);
                    }
                    std::fs::write(out, serde_json::to_string_pretty(&g).unwrap_or_default())
                        .unwrap_or_else(|e| {
                            eprintln!("寫不進 {out}：{e}");
                            std::process::exit(1);
                        });
                    eprintln!("黃金破關紀錄：{} 個輸入，寫到 {out}", g.inputs.len());
                }
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        Some("regress") => {
            // rpg-player regress [資料夾]：重播回歸快照庫與黃金破關紀錄
            let dir = PathBuf::from(
                args.get(1)
                    .map(String::as_str)
                    .unwrap_or("tests/regressions"),
            );
            let results = rpg_core::regress::run_regressions(&dir);
            let mut failed = 0;
            for r in &results {
                if r.ok {
                    eprintln!("通過  {}", r.file);
                } else {
                    failed += 1;
                    eprintln!("失敗  {}：{}", r.file, r.problems.join("；"));
                }
            }
            let golden = dir.parent().unwrap_or(&dir).join("golden/sample.json");
            if let Ok(text) = std::fs::read_to_string(&golden) {
                match serde_json::from_str::<rpg_core::regress::Golden>(&text) {
                    Ok(g) => {
                        let diff = rpg_core::regress::check_golden(
                            rpg_schema::compile(&rpg_schema::template_project(None)),
                            &g,
                        );
                        if diff.is_empty() {
                            eprintln!("通過  黃金破關紀錄（{} 個輸入）", g.inputs.len());
                        } else {
                            failed += 1;
                            eprintln!("失敗  黃金破關紀錄：{}", diff.join("；"));
                        }
                    }
                    Err(e) => {
                        failed += 1;
                        eprintln!("失敗  黃金破關紀錄讀不出來：{e}");
                    }
                }
            }
            eprintln!("回歸測試：{} 個快照，{failed} 個失敗", results.len());
            if failed > 0 {
                std::process::exit(1);
            }
        }
        Some("bench") => {
            // rpg-player bench <game_data>：量載入、編譯、按鍵處理的速度
            let dir = PathBuf::from(args.get(1).map(String::as_str).unwrap_or("game_data"));
            let dir = find_game_data(&dir).unwrap_or(dir);
            let t = std::time::Instant::now();
            let mut p = None;
            for _ in 0..20 {
                p = Project::load_dir(&dir).ok();
            }
            let load_ms = t.elapsed().as_secs_f64() * 1000.0 / 20.0;
            let Some(p) = p else {
                eprintln!("讀取失敗");
                std::process::exit(1);
            };
            let t = std::time::Instant::now();
            let mut g = None;
            for _ in 0..20 {
                g = Some(rpg_schema::compile(&p));
            }
            let compile_ms = t.elapsed().as_secs_f64() * 1000.0 / 20.0;
            let g = g.expect("編譯過");
            let t = std::time::Instant::now();
            let s = rpg_core::fuzz::fuzz(
                &g,
                &rpg_core::fuzz::FuzzOptions {
                    seeds: 10,
                    steps: 20_000,
                    ..Default::default()
                },
            );
            let secs = t.elapsed().as_secs_f64();
            let out = serde_json::json!({
                "load_ms": load_ms,
                "compile_ms": compile_ms,
                "presses": s.presses,
                "presses_per_second": (s.presses as f64 / secs.max(1e-9)).round(),
                "us_per_press": secs * 1e6 / s.presses.max(1) as f64,
            });
            println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default());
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
                    // rpg-player simulate <game_data> [目標] [亂數種子]
                    seed: args.get(3).and_then(|v| v.parse().ok()).unwrap_or(1),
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
/// 壓力測試專案：範例專案加一張 64×48 的森林，放 60 個 NPC，起點改到這張地圖。
#[cfg(not(target_arch = "wasm32"))]
fn stress_project() -> rpg_schema::Project {
    use rpg_schema::mapgen::{generate, GenOptions, MapKind, Side};
    let mut p = rpg_schema::template_project(Some("壓力測試"));
    let g = generate(&GenOptions {
        id: "stress_forest".into(),
        name: Some("壓力測試森林".into()),
        kind: MapKind::Forest,
        width: 64,
        height: 48,
        seed: 7,
        exits: vec![Side::North, Side::South, Side::East, Side::West],
    })
    .expect("產生壓力地圖");
    let mut map = serde_json::to_value(&g.map).expect("地圖轉 JSON");
    let mut grid: Vec<Vec<char>> = g.map.grid.iter().map(|r| r.chars().collect()).collect();
    let letters: Vec<char> = "abcdefhijklmopqrstuvxyzABCDFGHIJKLMOPQRUVXYZ0123456789!$%&*+=?"
        .chars()
        .collect();
    let mut placed = 0;
    let (w, h) = (grid[0].len(), grid.len());
    let mut k: usize = 0;
    'outer: for y in (2..h - 2).step_by(3) {
        for x in (2..w - 2).step_by(5) {
            k += 1;
            let c = grid[y][x];
            if (c == '.' || c == ',' || c == 'g') && placed < letters.len().min(60) {
                let l = letters[placed];
                grid[y][x] = l;
                let sprite = ["npc_elder", "npc_villager", "npc_merchant", "npc_innkeeper"][k % 4];
                map["legend"][l.to_string()] = serde_json::json!({
                    "npc": format!("stress_npc_{placed}"),
                    "name": format!("旅人{placed}"),
                    "sprite": sprite,
                    "talk": "dlg_villager_hint"
                });
                placed += 1;
            }
            if placed >= 60 {
                break 'outer;
            }
        }
    }
    map["grid"] = serde_json::json!(grid
        .iter()
        .map(|r| r.iter().collect::<String>())
        .collect::<Vec<_>>());
    // 天氣粒子與色調也算進效能測試（issue #48）
    map["weather"] = serde_json::json!("rain");
    // 夜晚加 120 個光源（issue #70：效能測試涵蓋大量光源）
    map["tint"] = serde_json::json!("night");
    let (gw, gh) = (grid[0].len() as i32, grid.len() as i32);
    let colors = ["#ffcc77", "#66ccff", "#ff7744"];
    map["lights"] = serde_json::json!((0..120)
        .map(|i| {
            let color = colors[i as usize % 3];
            serde_json::json!({
                "x": (i * 7) % gw,
                "y": (i * 5) % gh,
                "radius": 2.0 + (i % 3) as f32,
                "color": color,
            })
        })
        .collect::<Vec<_>>());
    let map: rpg_schema::model::MapDef = serde_json::from_value(map).expect("地圖轉回");
    p.maps.insert("stress_forest".into(), map);
    p.config.start.map = "stress_forest".into();
    p.config.start.spawn = "default".into();
    p
}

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
