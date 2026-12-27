//! 範例專案（引擎導覽）：村長給任務、森林打史萊姆、回來領獎勵；旅人的古錢幣任務在森林深處。
//! 每加一個玩家看得到的功能，就在這裡多一段展示它（告示牌開頭寫【引擎導覽】）。

use crate::project::{Files, Project};

const TEMPLATE: &[(&str, &str)] = &[
    ("project.json", include_str!("../template/project.json")),
    (
        "maps/village_01.json",
        include_str!("../template/maps/village_01.json"),
    ),
    (
        "maps/forest_01.json",
        include_str!("../template/maps/forest_01.json"),
    ),
    (
        "maps/forest_02.json",
        include_str!("../template/maps/forest_02.json"),
    ),
    (
        "maps/meadow_01.json",
        include_str!("../template/maps/meadow_01.json"),
    ),
    ("dialogues.json", include_str!("../template/dialogues.json")),
    (
        "locales/en.json",
        include_str!("../template/locales/en.json"),
    ),
    ("quests.json", include_str!("../template/quests.json")),
    (
        "data/items.json",
        include_str!("../template/data/items.json"),
    ),
    (
        "data/enemies.json",
        include_str!("../template/data/enemies.json"),
    ),
    (
        "data/encounters.json",
        include_str!("../template/data/encounters.json"),
    ),
    (
        "data/skills.json",
        include_str!("../template/data/skills.json"),
    ),
    (
        "plugins/guide.rhai",
        include_str!("../template/plugins/guide.rhai"),
    ),
];

/// 範例專案的原始檔案。
pub fn template_files() -> Files {
    TEMPLATE
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// 範例專案；可指定標題。
pub fn template_project(title: Option<&str>) -> Project {
    let mut p = Project::parse_files(&template_files()).expect("內建範例專案必須能解析");
    if let Some(t) = title {
        p.config.title = t.to_string();
    }
    p
}
