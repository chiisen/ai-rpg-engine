//! rpg-schema：AI 優先 RPG 引擎的資料層。
//!
//! - [`model`]：AI 寫入層的資料結構（可產生 JSON Schema）
//! - [`table`]：表格式陣列
//! - [`project`]：讀寫 game_data、批次變更
//! - [`validate`]：合併後狀態的全專案驗證
//! - [`compile`]：積木展開成執行期結構
//! - [`template`]：範例專案

pub mod assets;
pub mod autotile;
pub mod b64;
pub mod charagen;
pub mod compile;
pub mod effects;
pub mod hero_sheet;
pub mod i18n;
pub mod issue;
pub mod lint;
pub mod mapgen;
pub mod model;
pub mod plugins;
pub mod project;
pub mod refs;
pub mod rename;
pub mod richtext;
pub mod spritegen;
pub mod synth;
pub mod table;
pub mod tactics;
pub mod template;
pub mod validate;

pub use compile::{compile, CompiledGame, CompiledMap, Instance, InstanceKind};
pub use issue::{Issue, Report};
pub use project::{Change, Files, Kind, Op, Project};
pub use refs::{find_references, used_images};

use std::collections::BTreeMap;
pub use template::{template_files, template_project};
pub use validate::validate;

/// 把專案打包成單一 JSON（WASM 與發行版載入用）。
pub fn bundle(p: &Project) -> String {
    serde_json::to_string(&p.to_files()).unwrap_or_default()
}

/// 打包並附上圖片（PNG 原始位元組，鍵為圖片名稱）。圖片存成 `images/{名稱}.png` → Base64，
/// 舊版播放器會忽略這些鍵。
pub fn bundle_with_images(p: &Project, images: &BTreeMap<String, Vec<u8>>) -> String {
    let mut files = p.to_files();
    for (name, bytes) in images {
        files.insert(format!("images/{name}.png"), b64::encode(bytes));
    }
    serde_json::to_string(&files).unwrap_or_default()
}

/// 取出 bundle 裡附帶的圖片。
pub fn bundle_images(text: &str) -> BTreeMap<String, Vec<u8>> {
    let Ok(files) = serde_json::from_str::<Files>(text) else {
        return BTreeMap::new();
    };
    files
        .iter()
        .filter_map(|(k, v)| {
            let name = k.strip_prefix("images/")?.strip_suffix(".png")?;
            Some((name.to_string(), b64::decode(v)?))
        })
        .collect()
}

/// 從 bundle 還原專案。
pub fn unbundle(text: &str) -> Result<Project, Vec<Issue>> {
    let files: Files = serde_json::from_str(text).map_err(|e| {
        vec![Issue::new(
            "parse_error",
            "bundle",
            format!("打包檔格式錯誤：{e}"),
        )]
    })?;
    Project::parse_files(&files)
}
