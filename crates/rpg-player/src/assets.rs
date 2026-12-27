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
    "tiles" / "grass_v1",
    "tiles" / "grass_v2",
    "tiles" / "grass_v3",
    "tiles" / "decor_flower_a",
    "tiles" / "decor_flower_b",
    "tiles" / "decor_flower_c",
    "tiles" / "decor_flower_d",
    "tiles" / "decor_rock_a",
    "tiles" / "decor_rock_b",
    "sprites" / "hero",
    "sprites" / "hero_down",
    "sprites" / "hero_up",
    "sprites" / "hero_left",
    "sprites" / "hero_right",
    "sprites" / "npc_elder",
    "sprites" / "npc_villager",
    "sprites" / "enemy_slime",
    "sprites" / "enemy_log",
    "sprites" / "chest_closed",
    "sprites" / "chest_open",
    "sprites" / "door",
    "sprites" / "gate_closed",
    "sprites" / "npc_merchant",
    "sprites" / "npc_innkeeper",
    "sprites" / "sign",
    "sprites" / "save_crystal",
    "sprites" / "boat",
    "sprites" / "icon_potion_red",
    "sprites" / "icon_potion_blue",
    "sprites" / "icon_potion_green",
    "sprites" / "icon_sword",
    "sprites" / "icon_dagger",
    "sprites" / "icon_axe",
    "sprites" / "icon_staff",
    "sprites" / "icon_shield",
];

macro_rules! builtin32 {
    ($($dir:literal / $name:literal),* $(,)?) => {
        &[$(($name, include_bytes!(concat!("../../../assets32/", $dir, "/", $name, ".png")) as &[u8])),*]
    };
}

/// tile_size 32、48 用的內建圖（LPC Revised，OGA-BY 3.0）。必須跟 rpg-schema 的 BUILTIN_IMAGES_32 一致。
const BUILTIN32: &[(&str, &[u8])] = builtin32![
    "tiles" / "grass",
    "tiles" / "grass_v1",
    "tiles" / "grass_v2",
    "tiles" / "grass_v3",
    "tiles" / "grass_tall",
    "tiles" / "dirt",
    "tiles" / "sand",
    "tiles" / "water",
    "tiles" / "wall",
    "tiles" / "floor_wood",
    "tiles" / "floor_stone",
    "tiles" / "bridge",
    "tiles" / "rock",
    "tiles" / "tree",
    "tiles" / "tree_small",
    "tiles" / "bush",
    "tiles" / "decor_flower_a",
    "tiles" / "decor_flower_b",
    "tiles" / "decor_flower_c",
    "tiles" / "decor_flower_d",
    "tiles" / "decor_rock_a",
    "tiles" / "decor_rock_b",
    "tiles" / "grass_edge",
    "tiles" / "water_edge",
    "sprites" / "hero",
    "sprites" / "npc_elder",
    "sprites" / "npc_villager",
    "sprites" / "npc_merchant",
    "sprites" / "npc_innkeeper",
    "sprites" / "npc_traveler",
    "sprites" / "npc_lina",
    "sprites" / "chest_closed",
    "sprites" / "chest_open",
    "sprites" / "door",
    "sprites" / "gate_closed",
    "sprites" / "sign",
    "sprites" / "save_crystal",
    "sprites" / "boat",
    "sprites" / "enemy_slime",
    "sprites" / "enemy_plant",
];

/// 介面外觀：Kenney「UI Pack: RPG Expansion」（CC0）的面板、游標與血條。
pub struct Skin {
    pub panel: Texture2D,
    pub cursor: Texture2D,
    /// 顏色名稱 → 左端、中段、右端。
    pub bars: HashMap<&'static str, [Texture2D; 3]>,
}

macro_rules! ui_png {
    ($name:literal) => {
        include_bytes!(concat!("../../../assets/ui/", $name, ".png")) as &[u8]
    };
}

fn ui_texture(bytes: &[u8]) -> Texture2D {
    let img = Image::from_file_with_format(bytes, Some(ImageFormat::Png)).expect("內建介面圖");
    crate::perf::count_texture();
    let t = Texture2D::from_image(&img);
    t.set_filter(FilterMode::Linear);
    t
}

pub fn load_skin() -> Skin {
    let mut bars = HashMap::new();
    for (name, l, m, r) in [
        (
            "green",
            ui_png!("bar_green_left"),
            ui_png!("bar_green_mid"),
            ui_png!("bar_green_right"),
        ),
        (
            "red",
            ui_png!("bar_red_left"),
            ui_png!("bar_red_mid"),
            ui_png!("bar_red_right"),
        ),
        (
            "yellow",
            ui_png!("bar_yellow_left"),
            ui_png!("bar_yellow_mid"),
            ui_png!("bar_yellow_right"),
        ),
        (
            "blue",
            ui_png!("bar_blue_left"),
            ui_png!("bar_blue_mid"),
            ui_png!("bar_blue_right"),
        ),
    ] {
        bars.insert(name, [ui_texture(l), ui_texture(m), ui_texture(r)]);
    }
    Skin {
        panel: ui_texture(ui_png!("panel")),
        cursor: ui_texture(ui_png!("cursor")),
        bars,
    }
}

/// Scale2x（EPX）：把像素圖放大兩倍並修圓斜邊，讓放大後的圖不那麼方塊。
pub fn scale2x(img: &Image) -> Image {
    let (w, h) = (img.width() as i32, img.height() as i32);
    let src = img.get_image_data();
    let at = |x: i32, y: i32| src[(y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize];
    let mut out = Image::gen_image_color((w * 2) as u16, (h * 2) as u16, BLANK);
    let ow = w * 2;
    let dst = out.get_image_data_mut();
    for y in 0..h {
        for x in 0..w {
            let p = at(x, y);
            let (a, b, c, d) = (at(x, y - 1), at(x + 1, y), at(x - 1, y), at(x, y + 1));
            let mut e = [p; 4];
            if c == a && c != d && a != b {
                e[0] = a;
            }
            if a == b && a != c && b != d {
                e[1] = b;
            }
            if d == c && d != b && c != a {
                e[2] = c;
            }
            if b == d && b != a && d != c {
                e[3] = d;
            }
            let (ox, oy) = (x * 2, y * 2);
            dst[(oy * ow + ox) as usize] = e[0];
            dst[(oy * ow + ox + 1) as usize] = e[1];
            dst[((oy + 1) * ow + ox) as usize] = e[2];
            dst[((oy + 1) * ow + ox + 1) as usize] = e[3];
        }
    }
    out
}

/// 依設定把圖做成貼圖：smooth 時先 Scale2x 兩次（四倍）。
pub fn make_texture(img: Image, smooth: bool) -> Texture2D {
    let img = if smooth && img.width() <= 64 {
        scale2x(&scale2x(&img))
    } else {
        img
    };
    crate::perf::count_texture();
    let t = Texture2D::from_image(&img);
    t.set_filter(FilterMode::Nearest);
    t
}

/// 引擎有沒有內建這張圖。
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub fn is_builtin(name: &str) -> bool {
    BUILTIN.iter().chain(BUILTIN32).any(|(n, _)| *n == name)
}

#[derive(Clone)]
pub enum Sprite {
    /// 一般圖：貼圖與原始像素大小（一格的大小見 tile_px；更大的圖底部對齊格子、往上長）。
    Texture(Texture2D, Vec2),
    /// 走路圖：4 列（下、右、上、左）× 4 格。第二個值是每格的原始像素大小：
    /// 64×128 的圖每格 16×32，256×256 的圖每格 64×64。
    Sheet(Texture2D, Vec2),
    /// 找不到圖：顏色 + 名稱縮寫。
    Placeholder(Color, String),
}

pub struct Assets {
    #[cfg(not(target_arch = "wasm32"))]
    root: Option<PathBuf>,
    /// 打包在 game.json 裡的圖片。
    embedded: HashMap<String, Vec<u8>>,
    /// 放大時用 Scale2x 修圓邊緣（F2 切換）。
    pub smooth: bool,
    /// project.json 的 characters：用參數產生的角色。
    characters: HashMap<String, rpg_schema::model::CharacterSpec>,
    /// project.json 的 monsters、tile_gen。
    gen_monsters: std::collections::BTreeMap<String, rpg_schema::spritegen::MonsterSpec>,
    gen_tiles: std::collections::BTreeMap<String, rpg_schema::spritegen::TileGenSpec>,
    cache: HashMap<String, Sprite>,
    /// 這張地圖期間用過的圖（換地圖時沒用過的會被移除）。
    touched: std::collections::HashSet<String>,
    /// 累計移除過幾張圖。
    evicted: usize,
    /// 專案的格子大小（16、32、48）。
    tile_size: u32,
}

impl Assets {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new(root: Option<PathBuf>) -> Self {
        Assets {
            root,
            embedded: HashMap::new(),
            smooth: true,
            characters: HashMap::new(),
            gen_monsters: Default::default(),
            gen_tiles: Default::default(),
            cache: HashMap::new(),
            touched: Default::default(),
            evicted: 0,
            tile_size: 16,
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub fn new() -> Self {
        Assets {
            embedded: HashMap::new(),
            smooth: true,
            characters: HashMap::new(),
            gen_monsters: Default::default(),
            gen_tiles: Default::default(),
            cache: HashMap::new(),
            touched: Default::default(),
            evicted: 0,
            tile_size: 16,
        }
    }

    /// 換上 game.json 裡附帶的圖片。
    pub fn set_embedded(&mut self, images: impl IntoIterator<Item = (String, Vec<u8>)>) {
        self.embedded = images.into_iter().collect();
        self.cache.clear();
    }

    /// 背景下載到的圖片陸續加進來（網頁版，issue #20）；之前畫的佔位方塊會換成真圖。
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn add_embedded(&mut self, images: impl IntoIterator<Item = (String, Vec<u8>)>) {
        let mut any = false;
        for (name, bytes) in images {
            self.embedded.insert(name, bytes);
            any = true;
        }
        if any {
            self.cache.clear();
        }
    }

    /// 換上專案的參數怪物與圖塊（issue #67）；有變才清快取。
    pub fn set_generated(&mut self, c: &rpg_schema::model::ProjectConfig) {
        if c.monsters != self.gen_monsters || c.tile_gen != self.gen_tiles {
            self.gen_monsters = c.monsters.clone();
            self.gen_tiles = c.tile_gen.clone();
            self.cache.clear();
        }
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

    /// 換上專案的格子大小；32、48 預設不平滑（原圖已經夠細）。
    pub fn set_tile_size(&mut self, t: u32) {
        if t != self.tile_size {
            self.tile_size = t;
            self.smooth = t == 16;
            self.cache.clear();
        }
    }

    pub fn tile_size(&self) -> u32 {
        self.tile_size
    }

    /// 這張圖幾像素算一格：16×16 以內的小圖（舊的內建圖、敵人）一律填滿一格，其他照專案的格子大小。
    pub fn tile_px(&self, size: Vec2) -> f32 {
        if size.x.max(size.y) <= 16.0 {
            16.0
        } else {
            self.tile_size as f32
        }
    }

    pub fn cache_len(&self) -> usize {
        self.cache.len()
    }

    /// 熱重載時清掉快取，重新讀圖。
    pub fn clear(&mut self) {
        self.cache.clear();
    }

    /// 專案自己放了同名圖（或打包附帶），就不要套用內建的草地裝飾。
    #[cfg_attr(target_arch = "wasm32", allow(clippy::needless_bool))]
    pub fn overridden(&self, name: &str) -> bool {
        if self.embedded.contains_key(name) {
            return true;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(root) = &self.root {
            return ["sprites", "tiles"].iter().any(|d| {
                root.join("assets")
                    .join(d)
                    .join(format!("{name}.png"))
                    .is_file()
            });
        }
        false
    }

    pub fn exists(&mut self, name: &str) -> bool {
        !matches!(self.get(name), Sprite::Placeholder(..))
    }

    /// 換地圖時呼叫：上一張地圖期間沒用到的圖從記憶體移除（需要時會再載入）。
    /// 回傳移除了幾張。
    pub fn evict_untouched(&mut self) -> usize {
        let before = self.cache.len();
        let touched = std::mem::take(&mut self.touched);
        self.cache.retain(|k, _| touched.contains(k));
        let n = before - self.cache.len();
        self.evicted += n;
        n
    }

    /// 載入過的圖總數（目前快取的加上移除過的），效能檢查用。
    pub fn loaded_total(&self) -> usize {
        self.cache.len() + self.evicted
    }

    /// 多格建築的圖（issue #73），依參數快取。
    pub fn building(&mut self, b: &rpg_schema::model::BuildingBlock) -> Sprite {
        let key = format!("building:{}", serde_json::to_string(b).unwrap_or_default());
        self.touched.insert(key.clone());
        if let Some(s) = self.cache.get(&key) {
            return s.clone();
        }
        let (bytes, w, h) = rpg_schema::spritegen::render_building(b);
        let img = Image {
            bytes,
            width: w as u16,
            height: h as u16,
        };
        let s = Sprite::Texture(make_texture(img, self.smooth), vec2(w as f32, h as f32));
        self.cache.insert(key, s.clone());
        s
    }

    pub fn get(&mut self, name: &str) -> Sprite {
        if !self.touched.contains(name) {
            self.touched.insert(name.to_string());
        }
        if let Some(s) = self.cache.get(name) {
            return s.clone();
        }
        let s = self.load(name);
        self.cache.insert(name.to_string(), s.clone());
        s
    }

    fn load(&self, name: &str) -> Sprite {
        if let Some(bytes) = self.embedded.get(name) {
            if let Some(s) = texture(bytes, self.smooth) {
                return s;
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(root) = &self.root {
            for dir in ["sprites", "tiles", "pictures"] {
                let p = root.join("assets").join(dir).join(format!("{name}.png"));
                if let Ok(bytes) = std::fs::read(&p) {
                    if let Some(s) = texture(&bytes, self.smooth) {
                        return s;
                    }
                }
            }
        }
        // 32 格子的內建圖；專案用參數定義了同名角色時以專案為準
        if self.tile_size >= 32 && !self.characters.contains_key(name) {
            if let Some((_, bytes)) = BUILTIN32.iter().find(|(n, _)| *n == name) {
                if let Some(s) = texture(bytes, self.smooth) {
                    return s;
                }
            }
        }
        // 用參數產生的怪物與圖塊（issue #67）
        if let Some(bytes) =
            rpg_schema::spritegen::generated_rgba(&self.gen_monsters, &self.gen_tiles, name)
        {
            let s = rpg_schema::spritegen::SIZE as u16;
            let img = Image {
                bytes,
                width: s,
                height: s,
            };
            return Sprite::Texture(make_texture(img, self.smooth), vec2(s as f32, s as f32));
        }
        // 用參數產生的角色、內建角色：走路圖
        {
            use rpg_schema::charagen::{builtin_sheet_spec, render_sheet, SHEET_H, SHEET_W};
            let spec = self
                .characters
                .get(name)
                .map(|s| Some(s.clone()))
                .or_else(|| builtin_sheet_spec(name));
            if let Some(spec) = spec {
                let img = Image {
                    bytes: render_sheet(spec.as_ref()),
                    width: SHEET_W as u16,
                    height: SHEET_H as u16,
                };
                return Sprite::Sheet(make_texture(img, self.smooth), vec2(16.0, 32.0));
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
                let img = Image {
                    bytes: render(spec, facing),
                    width: 16,
                    height: 16,
                };
                return Sprite::Texture(make_texture(img, self.smooth), vec2(16.0, 16.0));
            }
        }
        // 16 內建圖沒有的名稱（例如 enemy_plant），16 格子也用 32 的版本
        if let Some((_, bytes)) = BUILTIN.iter().chain(BUILTIN32).find(|(n, _)| *n == name) {
            if let Some(s) = texture(bytes, self.smooth) {
                return s;
            }
        }
        placeholder(name)
    }
}

fn texture(bytes: &[u8], smooth: bool) -> Option<Sprite> {
    let img = Image::from_file_with_format(bytes, Some(ImageFormat::Png)).ok()?;
    let size = vec2(img.width() as f32, img.height() as f32);
    let t = make_texture(img, smooth);
    Some(if size == vec2(64.0, 128.0) {
        Sprite::Sheet(t, vec2(16.0, 32.0))
    } else if size == vec2(256.0, 256.0) {
        Sprite::Sheet(t, vec2(64.0, 64.0))
    } else {
        Sprite::Texture(t, size)
    })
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

#[cfg(test)]
mod builtin_list_tests {
    #[test]
    fn matches_schema_list_32() {
        let here: Vec<&str> = super::BUILTIN32.iter().map(|(n, _)| *n).collect();
        let schema: Vec<&str> = rpg_schema::assets::BUILTIN_IMAGES_32
            .iter()
            .map(|(_, n)| *n)
            .collect();
        assert_eq!(here, schema);
    }

    #[test]
    fn matches_schema_list() {
        let here: Vec<&str> = super::BUILTIN.iter().map(|(n, _)| *n).collect();
        let schema: Vec<&str> = rpg_schema::assets::BUILTIN_IMAGES
            .iter()
            .map(|(_, n)| *n)
            .collect();
        assert_eq!(
            here, schema,
            "rpg-schema 的 BUILTIN_IMAGES 要跟內建圖清單一致"
        );
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod evict_tests {
    use super::*;

    #[test]
    fn evicts_images_unused_on_last_map() {
        let mut a = Assets::new(None);
        // 不存在的名字會得到佔位圖，不需要顯示卡
        a.get("zz_test_a");
        a.get("zz_test_b");
        assert_eq!(a.evict_untouched(), 0, "上一張地圖都用過");
        a.get("zz_test_a");
        assert_eq!(a.evict_untouched(), 1, "b 這張地圖沒用到");
        assert_eq!(a.cache_len(), 1);
        assert_eq!(a.loaded_total(), 2);
    }
}
