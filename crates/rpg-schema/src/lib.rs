//! rpg-schema：AI 優先 RPG 引擎的資料層。
//!
//! - [`model`]：AI 寫入層的資料結構（可產生 JSON Schema）
//! - [`table`]：表格式陣列
//! - [`project`]：讀寫 game_data、批次變更
//! - [`validate`]：合併後狀態的全專案驗證
//! - [`compile`]：積木展開成執行期結構
//! - [`template`]：範例專案

pub mod compile;
pub mod issue;
pub mod model;
pub mod project;
pub mod refs;
pub mod table;
pub mod template;
pub mod validate;

pub use compile::{compile, CompiledGame, CompiledMap, Instance, InstanceKind};
pub use issue::{Issue, Report};
pub use project::{Change, Files, Kind, Op, Project};
pub use refs::find_references;
pub use template::{template_files, template_project};
pub use validate::validate;

/// 把專案打包成單一 JSON（WASM 與發行版載入用）。
pub fn bundle(p: &Project) -> String {
    serde_json::to_string(&p.to_files()).unwrap_or_default()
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
