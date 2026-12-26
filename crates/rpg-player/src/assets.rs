//! 圖片載入：專案 assets → 內建像素圖 → 依名稱雜湊產生的佔位方塊。

use std::collections::HashMap;
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;

use macroquad::prelude::*;

/// 內建字型：Noto Sans TC 子集（SIL OFL 1.1）。
pub const FONT_BYTES: &[u8] = include_bytes!("../../../assets/fonts/NotoSansTC-subset.ttf");

macro_rules! builtin {
    ($($dir:literal / $name:literal),* $(,)?) => {
        &[$(($name, include_bytes!(concat!("../../../assets/", $dir, "/", $name, ".png")) as &[u8])),*]
    };
}

const BUILTIN: &[(&str, &[u8])] = builtin![
    "tiles" / "grass",
    "tiles" / "grass_tall",
    "tiles" / "dirt",
    "tiles" / "sand",
    "tiles" / "floor_wood",
    "tiles" / "floor_stone",
    "tiles" / "bridge",
    "tiles" / "wall",
    "tiles" / "water",
    "tiles" / "tree",
    "tiles" / "rock",
    "sprites" / "hero",
    "sprites" / "hero_down",
    "sprites" / "hero_up",
    "sprites" / "hero_left",
    "sprites" / "hero_right",
    "sprites" / "npc_elder",
    "sprites" / "npc_villager",
    "sprites" / "enemy_slime",
    "sprites" / "chest_closed",
    "sprites" / "chest_open",
    "sprites" / "door",
    "sprites" / "gate_closed",
    "sprites" / "npc_merchant",
    "sprites" / "npc_innkeeper",
    "sprites" / "sign",
    "sprites" / "save_crystal",
];

/// 引擎有沒有內建這張圖。
pub fn is_builtin(name: &str) -> bool {
    BUILTIN.iter().any(|(n, _)| *n == name)
}

#[derive(Clone)]
pub enum Sprite {
    Texture(Texture2D),
    /// 找不到圖：顏色 + 名稱縮寫。
    Placeholder(Color, String),
}

pub struct Assets {
    #[cfg(not(target_arch = "wasm32"))]
    root: Option<PathBuf>,
    /// 打包在 game.json 裡的圖片。
    embedded: HashMap<String, Vec<u8>>,
    /// project.json 的 characters：用參數產生的角色。
    characters: HashMap<String, rpg_schema::model::CharacterSpec>,
    cache: HashMap<String, Sprite>,
}

impl Assets {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new(root: Option<PathBuf>) -> Self {
        Assets {
            root,
            embedded: HashMap::new(),
            characters: HashMap::new(),
            cache: HashMap::new(),
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub fn new() -> Self {
        Assets {
            embedded: HashMap::new(),
            characters: HashMap::new(),
            cache: HashMap::new(),
        }
    }

    /// 換上 game.json 裡附帶的圖片。
    pub fn set_embedded(&mut self, images: impl IntoIterator<Item = (String, Vec<u8>)>) {
        self.embedded = images.into_iter().collect();
        self.cache.clear();
    }

    /// 換上專案的角色參數；有變才清快取。
    pub fn set_characters(
        &mut self,
        c: &std::collections::BTreeMap<String, rpg_schema::model::CharacterSpec>,
    ) {
        let new: HashMap<_, _> = c.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        if new != self.characters {
            self.characters = new;
            self.cache.clear();
        }
    }

    /// 熱重載時清掉快取，重新讀圖。
    pub fn clear(&mut self) {
        self.cache.clear();
    }

    pub fn exists(&mut self, name: &str) -> bool {
        matches!(self.get(name), Sprite::Texture(_))
    }

    pub fn get(&mut self, name: &str) -> Sprite {
        if let Some(s) = self.cache.get(name) {
            return s.clone();
        }
        let s = self.load(name);
        self.cache.insert(name.to_string(), s.clone());
        s
    }

    fn load(&self, name: &str) -> Sprite {
        if let Some(bytes) = self.embedded.get(name) {
            if let Some(t) = texture(bytes) {
                return Sprite::Texture(t);
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(root) = &self.root {
            for dir in ["sprites", "tiles"] {
                let p = root.join("assets").join(dir).join(format!("{name}.png"));
                if let Ok(bytes) = std::fs::read(&p) {
                    if let Some(t) = texture(&bytes) {
                        return Sprite::Texture(t);
                    }
                }
            }
        }
        {
            use rpg_schema::charagen::{render, CharFacing};
            let (spec, facing) = match self.characters.get(name) {
                Some(s) => (Some(s), CharFacing::Down),
                None => {
                    let (base, f) = CharFacing::split(name);
                    (self.characters.get(base), f)
                }
            };
            if let Some(spec) = spec {
                let t = Texture2D::from_rgba8(16, 16, &render(spec, facing));
                t.set_filter(FilterMode::Nearest);
                return Sprite::Texture(t);
            }
        }
        if let Some((_, bytes)) = BUILTIN.iter().find(|(n, _)| *n == name) {
            if let Some(t) = texture(bytes) {
                return Sprite::Texture(t);
            }
        }
        placeholder(name)
    }
}

fn texture(bytes: &[u8]) -> Option<Texture2D> {
    let img = Image::from_file_with_format(bytes, Some(ImageFormat::Png)).ok()?;
    let t = Texture2D::from_image(&img);
    t.set_filter(FilterMode::Nearest);
    Some(t)
}

/// 依名稱雜湊產生穩定的顏色與縮寫。
pub fn placeholder(name: &str) -> Sprite {
    let mut h: u32 = 2166136261;
    for b in name.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(16777619);
    }
    let hue = (h % 360) as f32 / 360.0;
    let c = macroquad::color::hsl_to_rgb(hue, 0.55, 0.5);
    let short: String = name
        .rsplit('_')
        .next()
        .unwrap_or(name)
        .chars()
        .take(2)
        .collect::<String>()
        .to_uppercase();
    Sprite::Placeholder(c, short)
}
