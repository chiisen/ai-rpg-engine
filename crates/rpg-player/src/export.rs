//! 一鍵匯出：把專案做成可以直接發給別人玩的資料夾（Windows 或網頁版）。
//! 只帶遊戲用到的圖片。Windows 版把圖片和資料一起打包進 game.json；
//! 網頁版把圖片分開放在 images/，遊戲先進來、圖片在背景下載（issue #20）。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use rpg_schema::{bundle_with_images, used_images, Project};
use serde::Serialize;

const OFL: &str = include_str!("../../../assets/fonts/OFL.txt");
/// 32 格子內建圖（LPC Revised，OGA-BY 3.0）的作者標註：發佈遊戲時要附上。
const LPC_CREDITS: &str = include_str!("../../../assets32/CREDITS.md");
const ASSET_CREDITS: &str = include_str!("../../../assets/CREDITS.md");

#[derive(Serialize)]
pub struct ExportReport {
    pub target: String,
    pub out_dir: String,
    pub files: Vec<String>,
    /// 專案自己的圖片，已打包進 game.json。
    pub images_included: Vec<String>,
    /// 用引擎內建圖的名稱。
    pub images_builtin: Vec<String>,
    /// 用 project.json 的 characters 參數產生的角色圖。
    pub images_generated: Vec<String>,
    /// 找不到圖片、遊戲裡會顯示成佔位方塊的名稱。
    pub images_missing: Vec<String>,
    /// 專案 assets/audio 裡有用到、放進 audio 資料夾的音檔（issue #61）。
    pub audio_included: Vec<String>,
}

/// 專案 assets/sprites、assets/tiles 裡、遊戲有用到的圖片。
pub fn project_images(game_data: &Path, p: &Project) -> BTreeMap<String, Vec<u8>> {
    let Some(root) = game_data.parent() else {
        return BTreeMap::new();
    };
    let mut out = BTreeMap::new();
    for name in used_images(p) {
        for dir in ["sprites", "tiles", "pictures"] {
            let path = root.join("assets").join(dir).join(format!("{name}.png"));
            if let Ok(bytes) = std::fs::read(&path) {
                out.insert(name.clone(), bytes);
                break;
            }
        }
    }
    out
}

/// 找網頁版需要的檔案（rpg-player 旁邊的 web 資料夾）。
fn web_source() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    [dir.join("web"), dir.join("..").join("web")]
        .into_iter()
        .find(|d| d.join("rpg-player.wasm").is_file())
}

/// 匯出目標（issue #63）：windows、linux、macos 或 web。
pub const TARGETS: &[&str] = &["windows", "linux", "macos", "web"];

/// 這台電腦的作業系統對應的匯出目標。
pub fn host_target() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}

/// 匯出用的播放器執行檔：目標和這台電腦一樣就用自己，否則找旁邊的 players/<目標>/。
fn player_for(target: &str) -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("找不到 rpg-player 執行檔：{e}"))?;
    if target == host_target() {
        return Ok(exe);
    }
    let name = if target == "windows" {
        "rpg-player.exe"
    } else {
        "rpg-player"
    };
    let dir = exe.parent().unwrap_or(Path::new("."));
    [dir.join("players").join(target), dir.join("..").join("players").join(target)]
        .into_iter()
        .map(|d| d.join(name))
        .find(|p| p.is_file())
        .ok_or_else(|| {
            format!(
                "這台電腦是 {}，要匯出 {target} 版需要 rpg-player 旁邊有 players/{target}/{name}（從該平台的 Release zip 拿），或直接在 {target} 上匯出",
                host_target()
            )
        })
}

pub fn export(
    game_data: &Path,
    p: &Project,
    out: &Path,
    target: &str,
) -> Result<ExportReport, String> {
    if !TARGETS.contains(&target) {
        return Err(format!(
            "匯出目標只能是 windows、linux、macos 或 web，收到 {target}"
        ));
    }
    let web = target == "web";
    std::fs::create_dir_all(out).map_err(|e| format!("建立 {} 失敗：{e}", out.display()))?;
    let images = project_images(game_data, p);
    let mut files = Vec::new();
    let mut write = |name: &str, bytes: &[u8]| -> Result<(), String> {
        std::fs::write(out.join(name), bytes).map_err(|e| format!("寫入 {name} 失敗：{e}"))?;
        files.push(name.to_string());
        Ok(())
    };
    if web {
        // 網頁版：game.json 只放資料，圖片各自一個檔，images.json 列出要下載的圖
        write(
            "game.json",
            bundle_with_images(p, &BTreeMap::new()).as_bytes(),
        )?;
        if !images.is_empty() {
            std::fs::create_dir_all(out.join("images"))
                .map_err(|e| format!("建立 images 資料夾失敗：{e}"))?;
            for (name, bytes) in &images {
                write(&format!("images/{name}.png"), bytes)?;
            }
            let list: Vec<&String> = images.keys().collect();
            write(
                "images.json",
                serde_json::to_string(&list).unwrap_or_default().as_bytes(),
            )?;
        }
    } else {
        write("game.json", bundle_with_images(p, &images).as_bytes())?;
    }
    // 音檔（issue #61）：只帶用到的，放 audio/，audio.json 列出檔名（網頁版背景下載用）
    let mut audio_included = Vec::new();
    if let Some(root) = game_data.parent() {
        let files = rpg_schema::assets::project_audio(root);
        let avail: Vec<String> = files.iter().map(|f| f.0.clone()).collect();
        let used = rpg_schema::assets::used_audio(p, &avail);
        let picked: Vec<&(String, String)> = files.iter().filter(|f| used.contains(&f.0)).collect();
        if !picked.is_empty() {
            std::fs::create_dir_all(out.join("audio"))
                .map_err(|e| format!("建立 audio 資料夾失敗：{e}"))?;
            for (_, file) in &picked {
                let bytes = std::fs::read(root.join("assets").join("audio").join(file))
                    .map_err(|e| format!("讀取音檔 {file} 失敗：{e}"))?;
                write(&format!("audio/{file}"), &bytes)?;
                audio_included.push(file.clone());
            }
            write(
                "audio.json",
                serde_json::to_string(&audio_included)
                    .unwrap_or_default()
                    .as_bytes(),
            )?;
        }
    }
    write("字型授權-OFL.txt", OFL.as_bytes())?;
    // 素材作者（issue #58）：遊戲的製作人員名單加上內建素材來源
    let mut credits = String::new();
    if !p.config.credits.is_empty() {
        credits.push_str(&format!("# {}\n\n", p.config.title));
        for c in &p.config.credits {
            credits.push_str(&format!("- {c}\n"));
        }
        credits.push('\n');
    }
    credits.push_str(ASSET_CREDITS);
    write("素材作者.txt", credits.as_bytes())?;
    if p.config.tile_size() >= 32 {
        write("素材作者-LPC-Revised.txt", LPC_CREDITS.as_bytes())?;
    }
    if web {
        let src = web_source().ok_or(
            "找不到網頁版檔案：rpg-player 旁邊要有 web 資料夾（裡面有 rpg-player.wasm），Windows 版 zip 裡有附",
        )?;
        for name in [
            "index.html",
            "playground.html",
            "rpg-files.js",
            "mq_js_bundle.js",
            "rpg-player.wasm",
            "serve.bat",
            "serve.ps1",
            "網頁版說明.txt",
        ] {
            let bytes =
                std::fs::read(src.join(name)).map_err(|e| format!("讀取 web/{name} 失敗：{e}"))?;
            write(name, &bytes)?;
        }
    } else {
        let exe = player_for(target)?;
        let name = exe
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "rpg-player.exe".into());
        let bytes = std::fs::read(&exe).map_err(|e| format!("讀取 {name} 失敗：{e}"))?;
        write(&name, &bytes)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ =
                std::fs::set_permissions(out.join(&name), std::fs::Permissions::from_mode(0o755));
        }
        let how = match target {
            "macos" => format!(
                "在 Finder 對 {name} 按右鍵選「打開」（第一次會問要不要開啟，沒有簽章的程式都會這樣）；或在終端機執行 ./{name}。"
            ),
            "linux" => format!("在終端機執行 ./{name}（需要能顯示視窗的桌面環境）。"),
            _ => format!("雙擊 {name} 開始玩。"),
        };
        let readme = format!(
            "{}\r\n\r\n{how}\r\n操作：方向鍵／WASD 或滑鼠點擊移動，Space／Enter 調查與確認，Esc 選單，Tab 系統選單（存檔、音效），F5 存檔，F9 讀檔。\r\n\r\n用 AI RPG Engine 製作。\r\n",
            p.config.title
        );
        write("遊戲說明.txt", readme.as_bytes())?;
    }
    let mut builtin = Vec::new();
    let mut generated = Vec::new();
    let mut missing = Vec::new();
    for name in used_images(p) {
        if images.contains_key(&name) {
            continue;
        }
        let (base, _) = rpg_schema::charagen::CharFacing::split(&name);
        if p.config.characters.contains_key(&name)
            || p.config.characters.contains_key(base)
            || p.config.monsters.contains_key(&name)
            || p.config.tile_gen.contains_key(&name)
        {
            generated.push(name);
        } else if crate::assets::is_builtin(&name) {
            builtin.push(name);
        } else if !(name.ends_with("_up")
            || name.ends_with("_down")
            || name.ends_with("_left")
            || name.ends_with("_right"))
        {
            // 方向圖是選用的，沒有就用不分方向的圖
            missing.push(name);
        }
    }
    Ok(ExportReport {
        target: target.into(),
        out_dir: out.display().to_string(),
        files,
        images_included: images.into_keys().collect(),
        images_builtin: builtin,
        images_generated: generated,
        images_missing: missing,
        audio_included,
    })
}
