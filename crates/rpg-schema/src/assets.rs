//! 素材清單：列出專案可以用的圖片、音效和音樂，以及它們從哪裡來。

use std::collections::BTreeSet;
use std::path::Path;

use serde::Serialize;

use crate::project::Project;
use crate::refs::{find_references, used_images};
use crate::synth::SOUND_EVENTS;

/// 播放器內建的圖片（資料夾, 名稱）。rpg-player 的內建圖清單必須與這裡一致。
pub const BUILTIN_IMAGES: &[(&str, &str)] = &[
    ("tiles", "grass"),
    ("tiles", "grass_tall"),
    ("tiles", "dirt"),
    ("tiles", "sand"),
    ("tiles", "floor_wood"),
    ("tiles", "floor_stone"),
    ("tiles", "bridge"),
    ("tiles", "wall"),
    ("tiles", "water"),
    ("tiles", "tree"),
    ("tiles", "rock"),
    ("tiles", "grass_v1"),
    ("tiles", "grass_v2"),
    ("tiles", "grass_v3"),
    ("tiles", "decor_flower_a"),
    ("tiles", "decor_flower_b"),
    ("tiles", "decor_flower_c"),
    ("tiles", "decor_flower_d"),
    ("tiles", "decor_rock_a"),
    ("tiles", "decor_rock_b"),
    ("sprites", "hero"),
    ("sprites", "hero_down"),
    ("sprites", "hero_up"),
    ("sprites", "hero_left"),
    ("sprites", "hero_right"),
    ("sprites", "npc_elder"),
    ("sprites", "npc_villager"),
    ("sprites", "enemy_slime"),
    ("sprites", "enemy_log"),
    ("sprites", "chest_closed"),
    ("sprites", "chest_open"),
    ("sprites", "door"),
    ("sprites", "gate_closed"),
    ("sprites", "npc_merchant"),
    ("sprites", "npc_innkeeper"),
    ("sprites", "sign"),
    ("sprites", "save_crystal"),
    ("sprites", "boat"),
    ("sprites", "icon_potion_red"),
    ("sprites", "icon_potion_blue"),
    ("sprites", "icon_potion_green"),
    ("sprites", "icon_sword"),
    ("sprites", "icon_dagger"),
    ("sprites", "icon_axe"),
    ("sprites", "icon_staff"),
    ("sprites", "icon_shield"),
];

/// tile_size 是 32 或 48 時改用的內建圖（LPC Revised，32×32 一格；敵人是 CraftPix.net 的 OGA-BY 素材）。
/// 沒列在這裡的名稱沿用上面的 16×16 版本；16 格子找不到的名稱（例如 enemy_plant）也會用這裡的。
/// 角色是 256×256 的走路圖（4 列：下、右、上、左 × 4 格，每格 64×64）。
/// grass_edge、water_edge 是自動接邊用的圖集（見 autotile 模組）。
pub const BUILTIN_IMAGES_32: &[(&str, &str)] = &[
    ("tiles", "grass"),
    ("tiles", "grass_v1"),
    ("tiles", "grass_v2"),
    ("tiles", "grass_v3"),
    ("tiles", "grass_tall"),
    ("tiles", "dirt"),
    ("tiles", "sand"),
    ("tiles", "water"),
    ("tiles", "wall"),
    ("tiles", "floor_wood"),
    ("tiles", "floor_stone"),
    ("tiles", "bridge"),
    ("tiles", "rock"),
    ("tiles", "tree"),
    ("tiles", "tree_small"),
    ("tiles", "bush"),
    ("tiles", "decor_flower_a"),
    ("tiles", "decor_flower_b"),
    ("tiles", "decor_flower_c"),
    ("tiles", "decor_flower_d"),
    ("tiles", "decor_rock_a"),
    ("tiles", "decor_rock_b"),
    ("tiles", "grass_edge"),
    ("tiles", "water_edge"),
    ("sprites", "hero"),
    ("sprites", "npc_elder"),
    ("sprites", "npc_villager"),
    ("sprites", "npc_merchant"),
    ("sprites", "npc_innkeeper"),
    ("sprites", "npc_traveler"),
    ("sprites", "npc_lina"),
    ("sprites", "chest_closed"),
    ("sprites", "chest_open"),
    ("sprites", "door"),
    ("sprites", "gate_closed"),
    ("sprites", "sign"),
    ("sprites", "save_crystal"),
    ("sprites", "boat"),
    ("sprites", "enemy_slime"),
    ("sprites", "enemy_plant"),
];

/// 32 格子時，跟草地交界會自動畫出草地邊緣的地面。
pub const GRASS_EDGE_GROUNDS: &[&str] = &["dirt", "sand"];

const DIRS: [&str; 4] = ["up", "down", "left", "right"];

#[derive(Debug, Clone, Serialize)]
pub struct AssetEntry {
    pub name: String,
    /// tile、sprite、sound、music。
    pub category: &'static str,
    /// built_in（內建）、project（專案 assets/ 裡的 PNG）、character（project.json 的參數角色）、
    /// generated（依名稱或參數由程式產生的音效與音樂）。
    pub source: &'static str,
    /// 專案目前有沒有用到。
    pub used: bool,
    /// 角色圖：有沒有上下左右四個方向的圖。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub four_directions: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AssetList {
    pub assets: Vec<AssetEntry>,
    /// 可以用參數產生的圖（issue #67）：怪物外形與圖塊花紋，寫在 project.json 的 monsters、tile_gen。
    pub generators: serde_json::Value,
    /// 專案用到、但哪裡都找不到的圖片（遊戲裡會顯示成佔位方塊）。
    pub missing_images: Vec<String>,
}

/// 讀取專案 assets/{sprites,tiles}/ 底下的 PNG 名稱。
pub fn project_images(root: &Path) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    for dir in ["sprites", "tiles", "pictures"] {
        let Ok(rd) = std::fs::read_dir(root.join("assets").join(dir)) else {
            continue;
        };
        for e in rd.flatten() {
            let path = e.path();
            if path
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("png"))
            {
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    out.push((dir, stem.to_string()));
                }
            }
        }
    }
    out.sort();
    out
}

/// 音檔副檔名（issue #61）。
pub const AUDIO_EXTS: &[&str] = &["ogg", "wav"];

/// 專案 assets/audio 底下的音檔：(名稱, 檔名)。
pub fn project_audio(root: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(root.join("assets").join("audio")) else {
        return out;
    };
    for e in rd.flatten() {
        let path = e.path();
        let ext = path
            .extension()
            .and_then(|x| x.to_str())
            .map(|x| x.to_ascii_lowercase())
            .unwrap_or_default();
        if !AUDIO_EXTS.contains(&ext.as_str()) {
            continue;
        }
        if let (Some(stem), Some(file)) = (
            path.file_stem().and_then(|s| s.to_str()),
            path.file_name().and_then(|s| s.to_str()),
        ) {
            out.push((stem.to_string(), file.to_string()));
        }
    }
    out.sort();
    out.dedup_by(|a, b| a.0 == b.0);
    out
}

/// 專案用到的音檔名稱：專案資料裡任何地方出現的字串（曲名、音效名、環境音），
/// 加上引擎自己會播的曲名（battle、title、ending、game_over）與事件音效。
pub fn used_audio(p: &Project, available: &[String]) -> BTreeSet<String> {
    fn walk(v: &serde_json::Value, want: &BTreeSet<&str>, out: &mut BTreeSet<String>) {
        match v {
            serde_json::Value::String(s) if want.contains(s.as_str()) => {
                out.insert(s.clone());
            }
            serde_json::Value::Object(o) => o.values().for_each(|x| walk(x, want, out)),
            serde_json::Value::Array(a) => a.iter().for_each(|x| walk(x, want, out)),
            _ => {}
        }
    }
    let want: BTreeSet<&str> = available.iter().map(String::as_str).collect();
    let mut out = BTreeSet::new();
    for n in ["battle", "title", "ending", "game_over"]
        .iter()
        .chain(SOUND_EVENTS.iter())
    {
        if want.contains(n) {
            out.insert(n.to_string());
        }
    }
    for text in p.to_files().values() {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(text) {
            walk(&v, &want, &mut out);
        }
    }
    out
}

/// 列出素材。`root` 是專案根目錄（game_data 的上一層），沒有就只列內建與參數產生的。
/// `kind` 可以是 sprites、tiles、sounds、music 或 all。
pub fn list_assets(p: &Project, root: Option<&Path>, kind: &str) -> AssetList {
    let used = used_images(p);
    let mut assets = Vec::new();
    let mut names: BTreeSet<String> = BTreeSet::new();
    let want = |c: &str| kind == "all" || kind.trim_end_matches('s') == c;
    let category = |dir: &str| if dir == "tiles" { "tile" } else { "sprite" };

    let proj = root.map(project_images).unwrap_or_default();
    // 32 內建圖在 16 格子也找得到（16 版本沒有的名稱會用 32 的）
    let all_images: BTreeSet<String> = BUILTIN_IMAGES
        .iter()
        .chain(BUILTIN_IMAGES_32.iter())
        .map(|(_, n)| n.to_string())
        .chain(proj.iter().map(|(_, n)| n.clone()))
        .chain(p.config.characters.keys().cloned())
        .chain(p.config.monsters.keys().cloned())
        .chain(p.config.tile_gen.keys().cloned())
        .collect();
    let has_dirs = |name: &str| {
        DIRS.iter()
            .all(|d| all_images.contains(&format!("{name}_{d}")))
    };
    let is_dir_variant = |name: &str| {
        DIRS.iter().any(|d| {
            name.strip_suffix(&format!("_{d}"))
                .is_some_and(|base| all_images.contains(base))
        })
    };

    for (dir, name) in &proj {
        names.insert(name.clone());
        if want(category(dir)) && !is_dir_variant(name) {
            assets.push(AssetEntry {
                name: name.clone(),
                category: category(dir),
                source: "project",
                used: used.contains(name),
                four_directions: (*dir == "sprites").then(|| has_dirs(name)),
            });
        }
    }
    for name in p.config.characters.keys() {
        if names.insert(name.clone()) && want("sprite") {
            let used =
                used.contains(name) || DIRS.iter().any(|d| used.contains(&format!("{name}_{d}")));
            assets.push(AssetEntry {
                name: name.clone(),
                category: "sprite",
                source: "character",
                used,
                four_directions: Some(true),
            });
        }
    }
    // 參數產生的怪物與圖塊（issue #67）
    for (name, cat) in p
        .config
        .monsters
        .keys()
        .map(|n| (n, "sprite"))
        .chain(p.config.tile_gen.keys().map(|n| (n, "tile")))
    {
        if names.insert(name.clone()) && want(cat) {
            assets.push(AssetEntry {
                name: name.clone(),
                category: cat,
                source: "generated_image",
                used: used.contains(name),
                four_directions: None,
            });
        }
    }
    let extra32 = BUILTIN_IMAGES_32
        .iter()
        .filter(|(_, n)| !n.ends_with("_edge"));
    for (dir, name) in BUILTIN_IMAGES.iter().chain(extra32) {
        if names.insert(name.to_string()) && want(category(dir)) && !is_dir_variant(name) {
            assets.push(AssetEntry {
                name: name.to_string(),
                category: category(dir),
                source: "built_in",
                used: used.contains(*name),
                four_directions: (*dir == "sprites").then(|| has_dirs(name)),
            });
        }
    }

    if want("sound") {
        for ev in SOUND_EVENTS {
            let custom = p.config.sounds.contains_key(*ev);
            assets.push(AssetEntry {
                name: ev.to_string(),
                category: "sound",
                source: if custom { "project" } else { "generated" },
                used: true,
                four_directions: None,
            });
        }
        for name in p
            .config
            .sounds
            .keys()
            .filter(|n| !SOUND_EVENTS.contains(&n.as_str()))
        {
            assets.push(AssetEntry {
                name: name.clone(),
                category: "sound",
                source: "project",
                used: !find_references(p, name).is_empty(),
                four_directions: None,
            });
        }
    }
    if want("music") {
        let mut tracks: BTreeSet<String> = p.config.music.keys().cloned().collect();
        tracks.insert("battle".into());
        tracks.extend(p.maps.values().filter_map(|m| m.music.clone()));
        for name in tracks {
            let used =
                name == "battle" || p.maps.values().any(|m| m.music.as_deref() == Some(&name));
            assets.push(AssetEntry {
                source: if p.config.music.contains_key(&name) {
                    "project"
                } else {
                    "generated"
                },
                name,
                category: "music",
                used,
                four_directions: None,
            });
        }
    }

    // 專案的音檔（assets/audio）
    if let Some(root) = root {
        let files = project_audio(root);
        let avail: Vec<String> = files.iter().map(|f| f.0.clone()).collect();
        let used_a = used_audio(p, &avail);
        for (name, _) in files {
            let is_music = p.maps.values().any(|m| m.music.as_deref() == Some(&name))
                || ["battle", "title", "ending", "game_over"].contains(&name.as_str());
            let is_ambient = p.maps.values().any(|m| m.ambient.as_deref() == Some(&name));
            let category = if is_ambient {
                "ambient"
            } else if is_music {
                "music"
            } else {
                "audio"
            };
            if kind == "all" || kind == "audio" || want(category) {
                assets.push(AssetEntry {
                    used: used_a.contains(&name),
                    name,
                    category,
                    source: "project_file",
                    four_directions: None,
                });
            }
        }
    }

    // 有參數角色的 _up/_down 等方向圖會自動產生，不算缺。
    let missing_images = used
        .iter()
        .filter(|n| !all_images.contains(*n))
        .filter(|n| {
            let base = DIRS
                .iter()
                .find_map(|d| n.strip_suffix(&format!("_{d}")))
                .unwrap_or(n);
            !p.config.characters.contains_key(base)
        })
        .cloned()
        .collect();
    AssetList {
        assets,
        missing_images,
        generators: serde_json::json!({
            "characters": "project.json 的 characters：髮型、膚色、衣服、顏色、配件（四方向走路圖）",
            "monsters": {
                "shape": crate::spritegen::MONSTER_SHAPES,
                "fields": "color #RRGGBB（身體）、color2（花瓣、翅膀、虹膜，可省略）",
            },
            "tile_gen": {
                "pattern": crate::spritegen::TILE_PATTERNS,
                "fields": "color #RRGGBB、color2（縫隙、紋路，可省略）；在 tiles 宣告同名圖塊才能放進地圖",
            },
            "bake_image": "產生的圖可以用 MCP 的 bake_image 存成專案 PNG 再手改（PNG 優先）",
        }),
    }
}

/// 草地的花紋變化與裝飾（播放器與地圖預覽共用，結果固定，不會每次畫都變）。
pub const GRASS_VARIANTS: &[&str] = &["grass_v1", "grass_v2", "grass_v3"];
pub const GRASS_DECOR: &[&str] = &[
    "decor_flower_a",
    "decor_flower_b",
    "decor_flower_c",
    "decor_flower_d",
    "decor_rock_a",
    "decor_rock_b",
];

/// 這格草地要換成哪種花紋、上面放什麼裝飾。只用在內建的 grass 圖塊。
pub fn grass_decor(map: &str, x: i32, y: i32) -> (Option<&'static str>, Option<&'static str>) {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in map.bytes().chain(x.to_le_bytes()).chain(y.to_le_bytes()) {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h ^= h >> 29;
    let variant =
        (h % 100 < 28).then(|| GRASS_VARIANTS[((h >> 8) % GRASS_VARIANTS.len() as u64) as usize]);
    let decor =
        ((h >> 16) % 100 < 9).then(|| GRASS_DECOR[((h >> 24) % GRASS_DECOR.len() as u64) as usize]);
    (variant, decor)
}

/// 32 格子的內建樹：地圖上的 T 依周圍挑大樹、小樹或灌木（issue #72）。
/// 單獨或兩棵並排的樹畫大樹；成片的森林只在稀疏的格點上放大樹，其餘混用小樹和灌木，
/// 才不會三格寬的大樹全部擠在一起。`is_tree(x, y)` 回答那一格是不是樹。
pub fn tree_variant(is_tree: impl Fn(i32, i32) -> bool, map: &str, x: i32, y: i32) -> &'static str {
    let mut n = 0;
    for dy in -1..=1 {
        for dx in -1..=1 {
            if (dx, dy) != (0, 0) && is_tree(x + dx, y + dy) {
                n += 1;
            }
        }
    }
    if n <= 1 {
        return "tree";
    }
    // 大樹放在每 3 列、每 4 欄的格點上，每一組錯開兩欄
    if y.rem_euclid(3) == 2 && (x + (y / 3) * 2).rem_euclid(4) == 0 {
        return "tree";
    }
    let mut h: u64 = 0x84222325cbf29ce4;
    for b in map.bytes().chain(x.to_le_bytes()).chain(y.to_le_bytes()) {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h ^= h >> 31;
    if h % 100 < 58 {
        "tree_small"
    } else {
        "bush"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::template_project;

    #[test]
    fn forest_mixes_tree_sizes() {
        // 10×6 整片森林：要有大樹、小樹、灌木，而且大樹不會左右相鄰
        let mut count = std::collections::BTreeMap::new();
        let mut big = std::collections::HashSet::new();
        for y in 0..6 {
            for x in 0..10 {
                let v = tree_variant(|_, _| true, "forest", x, y);
                *count.entry(v).or_insert(0) += 1;
                if v == "tree" {
                    big.insert((x, y));
                }
            }
        }
        assert!(count.len() == 3, "{count:?}");
        assert!(big.iter().all(|&(x, y)| !big.contains(&(x + 1, y))));
        // 單獨的樹是大樹
        assert_eq!(tree_variant(|x, y| (x, y) == (3, 3), "m", 3, 3), "tree");
    }

    #[test]
    fn lists_builtin_and_characters() {
        let p = template_project(None);
        let l = list_assets(&p, None, "all");
        let find = |n: &str| l.assets.iter().find(|a| a.name == n).cloned();
        let hero = find("hero").unwrap();
        assert_eq!(hero.source, "built_in");
        assert_eq!(hero.four_directions, Some(true));
        assert!(hero.used);
        assert!(find("hero_up").is_none(), "方向圖併在 hero 底下");
        for name in p.config.characters.keys() {
            assert_eq!(find(name).unwrap().source, "character");
        }
        assert!(find("battle").is_some());
        assert!(l.missing_images.is_empty(), "{:?}", l.missing_images);
        let only_tiles = list_assets(&p, None, "tiles");
        assert!(only_tiles.assets.iter().all(|a| a.category == "tile"));
    }

    #[test]
    fn finds_project_png() {
        let dir = std::env::temp_dir().join(format!("rpg_assets_{}", std::process::id()));
        std::fs::create_dir_all(dir.join("assets/sprites")).unwrap();
        std::fs::write(dir.join("assets/sprites/npc_wizard.png"), b"x").unwrap();
        let p = template_project(None);
        let l = list_assets(&p, Some(&dir), "sprites");
        let w = l.assets.iter().find(|a| a.name == "npc_wizard").unwrap();
        assert_eq!(w.source, "project");
        assert!(!w.used);
        assert_eq!(w.four_directions, Some(false));
        std::fs::remove_dir_all(&dir).ok();
    }
}
