//! 地圖預覽：不用開視窗，直接把地圖畫成 PNG，讓看得懂圖的 AI 檢查排版。
//!
//! 圖片載入順序與播放器相同：專案 assets 的 PNG → 參數角色 → 內建圖 → 依名稱上色的佔位方塊。

use std::collections::HashMap;
use std::path::Path;

use image::{imageops, Rgba, RgbaImage};
use rpg_schema::charagen::{render, CharFacing};
use rpg_schema::{compile, InstanceKind, Project};

/// 每格像素（16px 美術放大 2 倍，和遊戲畫面一樣大）。
const T: u32 = 32;
/// 上方與左方留給座標數字的邊。
const MARGIN: u32 = 18;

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

/// tile_size 32、48 用的內建圖，必須跟 rpg-schema 的 BUILTIN_IMAGES_32 一致。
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

/// 走路圖只取面向下方的第一格。
fn first_frame(i: RgbaImage) -> RgbaImage {
    match i.dimensions() {
        (64, 128) => imageops::crop_imm(&i, 0, 0, 16, 32).to_image(),
        (256, 256) => imageops::crop_imm(&i, 0, 0, 64, 64).to_image(),
        _ => i,
    }
}

pub struct Options {
    pub grid: bool,
    pub markers: bool,
}

struct Loader<'a> {
    project: &'a Project,
    root: Option<&'a Path>,
    cache: HashMap<String, RgbaImage>,
    tile_size: u32,
}

impl Loader<'_> {
    fn get(&mut self, name: &str) -> RgbaImage {
        if let Some(i) = self.cache.get(name) {
            return i.clone();
        }
        let img = self.load(name);
        // 原圖每 tile_px 像素是一格（16×16 以內的小圖一律算一格），換算成每格 T 像素
        let tp = if img.width().max(img.height()) <= 16 {
            16
        } else {
            self.tile_size
        };
        let img = if tp == T {
            img
        } else {
            imageops::resize(
                &img,
                (img.width() * T / tp).max(1),
                (img.height() * T / tp).max(1),
                imageops::FilterType::Nearest,
            )
        };
        self.cache.insert(name.to_string(), img.clone());
        img
    }

    fn load(&self, name: &str) -> RgbaImage {
        if let Some(root) = self.root {
            for dir in ["sprites", "tiles"] {
                let p = root.join("assets").join(dir).join(format!("{name}.png"));
                if let Ok(i) = image::open(&p) {
                    return first_frame(i.to_rgba8());
                }
            }
        }
        let chars = &self.project.config.characters;
        let c = &self.project.config;
        if let Some(px) = rpg_schema::spritegen::generated_rgba(&c.monsters, &c.tile_gen, name) {
            let s = rpg_schema::spritegen::SIZE;
            if let Some(i) = RgbaImage::from_raw(s, s, px) {
                return i;
            }
        }
        if self.tile_size >= 32 && !chars.contains_key(name) {
            if let Some((_, bytes)) = BUILTIN32.iter().find(|(n, _)| *n == name) {
                if let Ok(i) = image::load_from_memory(bytes) {
                    return first_frame(i.to_rgba8());
                }
            }
        }
        // 走路圖：取面向下方的第一格（16×32）
        {
            use rpg_schema::charagen::{
                builtin_sheet_spec, render_sheet, FRAME_H, FRAME_W, SHEET_H, SHEET_W,
            };
            let spec = chars
                .get(name)
                .map(|s| Some(s.clone()))
                .or_else(|| builtin_sheet_spec(name));
            if let Some(spec) = spec {
                if let Some(sheet) =
                    RgbaImage::from_raw(SHEET_W, SHEET_H, render_sheet(spec.as_ref()))
                {
                    return imageops::crop_imm(&sheet, 0, 0, FRAME_W, FRAME_H).to_image();
                }
            }
        }
        let (spec, facing) = match chars.get(name) {
            Some(s) => (Some(s), CharFacing::Down),
            None => {
                let (base, f) = CharFacing::split(name);
                (chars.get(base), f)
            }
        };
        if let Some(spec) = spec {
            if let Some(i) = RgbaImage::from_raw(16, 16, render(spec, facing)) {
                return i;
            }
        }
        if let Some((_, bytes)) = BUILTIN.iter().chain(BUILTIN32).find(|(n, _)| *n == name) {
            if let Ok(i) = image::load_from_memory(bytes) {
                return first_frame(i.to_rgba8());
            }
        }
        placeholder(name)
    }
}

/// 依名稱雜湊上色的方塊，和播放器的佔位圖一樣。
fn placeholder(name: &str) -> RgbaImage {
    let h = name
        .bytes()
        .fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619));
    let c = Rgba([
        (h >> 16) as u8 | 0x40,
        (h >> 8) as u8 | 0x40,
        h as u8 | 0x40,
        255,
    ]);
    let mut i = RgbaImage::from_pixel(16, 16, c);
    for k in 0..16 {
        i.put_pixel(k, 0, Rgba([0, 0, 0, 255]));
        i.put_pixel(k, 15, Rgba([0, 0, 0, 255]));
        i.put_pixel(0, k, Rgba([0, 0, 0, 255]));
        i.put_pixel(15, k, Rgba([0, 0, 0, 255]));
    }
    i
}

fn blend(img: &mut RgbaImage, x: i64, y: i64, c: [u8; 4]) {
    if x < 0 || y < 0 || x >= img.width() as i64 || y >= img.height() as i64 {
        return;
    }
    let p = img.get_pixel_mut(x as u32, y as u32);
    let a = c[3] as u32;
    for k in 0..3 {
        p.0[k] = ((p.0[k] as u32 * (255 - a) + c[k] as u32 * a) / 255) as u8;
    }
    p.0[3] = 255;
}

fn rect(img: &mut RgbaImage, x: i64, y: i64, w: i64, h: i64, c: [u8; 4]) {
    for yy in y..y + h {
        for xx in x..x + w {
            blend(img, xx, yy, c);
        }
    }
}

/// 3×5 的數字點陣。
const DIGITS: [[u8; 5]; 10] = [
    [7, 5, 5, 5, 7],
    [2, 6, 2, 2, 7],
    [7, 1, 7, 4, 7],
    [7, 1, 7, 1, 7],
    [5, 5, 7, 1, 1],
    [7, 4, 7, 1, 7],
    [7, 4, 7, 5, 7],
    [7, 1, 1, 1, 1],
    [7, 5, 7, 5, 7],
    [7, 5, 7, 1, 7],
];

fn number(img: &mut RgbaImage, n: i32, cx: i64, y: i64, c: [u8; 4]) {
    let s = n.to_string();
    let scale = 2i64;
    let w = s.len() as i64 * 4 * scale - scale;
    let mut x = cx - w / 2;
    for ch in s.bytes() {
        let d = &DIGITS[(ch - b'0') as usize];
        for (row, bits) in d.iter().enumerate() {
            for col in 0..3 {
                if bits & (4 >> col) != 0 {
                    rect(
                        img,
                        x + col * scale,
                        y + row as i64 * scale,
                        scale,
                        scale,
                        c,
                    );
                }
            }
        }
        x += 4 * scale;
    }
}

/// 畫出地圖，回傳 PNG 位元組與圖例說明。
pub fn render_map(
    p: &Project,
    root: Option<&Path>,
    map_id: &str,
    opt: &Options,
) -> Result<(Vec<u8>, Vec<String>), String> {
    let game = compile(p);
    let m = game
        .maps
        .get(map_id)
        .ok_or_else(|| format!("地圖 {map_id} 不存在"))?;
    let (mw, mh) = (m.width as u32, m.height as u32);
    let mut img = RgbaImage::from_pixel(mw * T + MARGIN, mh * T + MARGIN, Rgba([24, 26, 38, 255]));
    let mut ld = Loader {
        project: p,
        root,
        cache: HashMap::new(),
        tile_size: p.config.tile_size(),
    };
    let has = |r: Option<&Path>, n: &str| {
        r.is_some_and(|r| r.join(format!("assets/tiles/{n}.png")).is_file())
    };
    let water_quads = ld.tile_size >= 32 && !has(root, "water");
    let grass_quads = ld.tile_size >= 32 && !has(root, "grass");
    let ox = MARGIN as i64;
    let oy = MARGIN as i64;
    let at = |x: i32, y: i32| (ox + (x as u32 * T) as i64, oy + (y as u32 * T) as i64);

    // 依腳底排序後再畫的東西：(腳底 y, 左邊 x, 圖)
    let mut tall: Vec<(i64, i64, RgbaImage)> = Vec::new();
    // 圖塊
    for y in 0..m.height {
        for x in 0..m.width {
            let name = &m.cells[m.index(x, y)];
            let info = game.tiles.get(name);
            let sprite = info
                .map(|t| t.sprite.clone())
                .unwrap_or_else(|| name.clone());
            let (px, py) = at(x, y);
            let overridden = root.is_some_and(|r| r.join("assets/tiles/grass.png").is_file());
            let sprite_at = |dx: i32, dy: i32| {
                m.tile(x + dx, y + dy).map(|n| {
                    game.tiles
                        .get(n)
                        .map(|t| t.sprite.clone())
                        .unwrap_or_else(|| n.to_string())
                })
            };
            // 32 格子：水邊、草地邊緣用四分之一格拼
            let mut quad: Option<(&str, [(u32, u32); 4])> = None;
            if water_quads && sprite == "water" {
                quad = rpg_schema::autotile::quarters(|dx, dy| {
                    sprite_at(dx, dy).is_none_or(|n| n.contains("water") || n == "bridge")
                })
                .map(|q| ("water_edge", q));
            }
            let edge = rpg_schema::assets::GRASS_EDGE_GROUNDS;
            if grass_quads && sprite == "grass" {
                if let Some(q) = rpg_schema::autotile::quarters(|dx, dy| {
                    sprite_at(dx, dy).is_none_or(|n| !edge.contains(&n.as_str()))
                }) {
                    let under = [(0, -1), (0, 1), (-1, 0), (1, 0)]
                        .into_iter()
                        .filter_map(|(dx, dy)| sprite_at(dx, dy))
                        .find(|n| edge.contains(&n.as_str()))
                        .unwrap_or_else(|| "dirt".into());
                    imageops::overlay(&mut img, &ld.get(&under), px, py);
                    quad = Some(("grass_edge", q));
                }
            }
            if let Some((atlas, q)) = quad {
                let a = ld.get(atlas);
                let h = T / 2;
                for (i, (sx, sy)) in q.iter().enumerate() {
                    let part = imageops::crop_imm(&a, sx * h, sy * h, h, h).to_image();
                    let (dx, dy) = ((i as u32 % 2) * h, (i as u32 / 2) * h);
                    imageops::overlay(&mut img, &part, px + dx as i64, py + dy as i64);
                }
                continue;
            }
            if sprite == "grass" && !overridden {
                let (variant, decor) = rpg_schema::assets::grass_decor(&m.id, x, y);
                imageops::overlay(&mut img, &ld.get(variant.unwrap_or("grass")), px, py);
                if let Some(d) = decor.filter(|_| !m.instances.iter().any(|i| (i.x, i.y) == (x, y)))
                {
                    imageops::overlay(&mut img, &ld.get(d), px, py);
                }
            } else {
                // 32 格子的內建樹：成片的森林混用大樹、小樹、灌木（issue #72）
                let tree_mix = ld.tile_size >= 32
                    && sprite == "tree"
                    && !root.is_some_and(|r| r.join("assets/tiles/tree.png").is_file());
                let sprite = if tree_mix {
                    rpg_schema::assets::tree_variant(
                        |tx, ty| sprite_at(tx - x, ty - y).as_deref() == Some("tree"),
                        &m.id,
                        x,
                        y,
                    )
                    .to_string()
                } else {
                    sprite
                };
                let tile = ld.get(&sprite);
                if sprite == "bush" {
                    let under = rpg_schema::assets::grass_decor(&m.id, x, y)
                        .0
                        .unwrap_or("grass");
                    imageops::overlay(&mut img, &ld.get(under), px, py);
                }
                if tile.width() == T && tile.height() == T {
                    imageops::overlay(&mut img, &tile, px, py);
                } else {
                    // 大樹這類比一格大的圖：先鋪草地，圖本身之後跟角色一起依腳底排序
                    let under = rpg_schema::assets::grass_decor(&m.id, x, y)
                        .0
                        .unwrap_or("grass");
                    imageops::overlay(&mut img, &ld.get(under), px, py);
                    tall.push((
                        py + T as i64,
                        px + (T as i64 - tile.width() as i64) / 2,
                        tile,
                    ));
                }
            }
            if info.is_some_and(|t| t.autotile) {
                let differs = |dx: i32, dy: i32| m.tile(x + dx, y + dy).is_some_and(|t| t != name);
                let rim = if name.contains("water") {
                    [220, 242, 255, 216]
                } else {
                    [20, 20, 30, 178]
                };
                let (t, b) = (T as i64, 3);
                if differs(0, -1) {
                    rect(&mut img, px, py, t, b, rim);
                }
                if differs(0, 1) {
                    rect(&mut img, px, py + t - b, t, b, rim);
                }
                if differs(-1, 0) {
                    rect(&mut img, px, py, b, t, rim);
                }
                if differs(1, 0) {
                    rect(&mut img, px + t - b, py, b, t, rim);
                }
            }
        }
    }
    // 遇敵區
    let mut notes = Vec::new();
    if opt.markers && m.zone_at.iter().any(Option::is_some) {
        for y in 0..m.height {
            for x in 0..m.width {
                if m.zone_at[m.index(x, y)].is_some() {
                    let (px, py) = at(x, y);
                    rect(&mut img, px, py, T as i64, T as i64, [255, 60, 60, 60]);
                }
            }
        }
        notes.push("淡紅色格子：遇敵區".into());
    }
    // 實例（顯示初始狀態：寶箱關著、門檻關著）
    for inst in &m.instances {
        let name = match &inst.kind {
            InstanceKind::Npc(n) => {
                Some(n.sprite.clone().unwrap_or_else(|| format!("npc_{}", n.npc)))
            }
            InstanceKind::Chest(_) => Some("chest_closed".into()),
            InstanceKind::Door(d) => Some(d.sprite.clone().unwrap_or_else(|| "door".into())),
            InstanceKind::Gate(g) => Some(g.sprite.clone().unwrap_or_else(|| "gate_closed".into())),
            InstanceKind::Script(s) => s.sprite.clone(),
            InstanceKind::Shop(b) => {
                Some(b.sprite.clone().unwrap_or_else(|| "npc_merchant".into()))
            }
            InstanceKind::Inn(b) => {
                Some(b.sprite.clone().unwrap_or_else(|| "npc_innkeeper".into()))
            }
            InstanceKind::Sign(b) => Some(b.sprite.clone().unwrap_or_else(|| "sign".into())),
            InstanceKind::SavePoint(b) => {
                Some(b.sprite.clone().unwrap_or_else(|| "save_crystal".into()))
            }
            InstanceKind::Vehicle(b) => Some(b.sprite.clone().unwrap_or_else(|| "boat".into())),
        };
        let (px, py) = at(inst.x, inst.y);
        match name {
            Some(n) => {
                let sp = ld.get(&n);
                tall.push((py + T as i64, px + (T as i64 - sp.width() as i64) / 2, sp));
            }
            None if opt.markers => {
                // 看不見的劇情觸發點
                rect(&mut img, px + 10, py + 10, 12, 12, [255, 210, 60, 200]);
            }
            None => {}
        }
    }
    if opt.markers
        && m.instances
            .iter()
            .any(|i| matches!(&i.kind, InstanceKind::Script(s) if s.sprite.is_none()))
    {
        notes.push("黃色小方塊：看不見的劇情觸發點".into());
    }
    // 多格建築（issue #73）
    for b in &m.buildings {
        let (bw, bh) = b.block.size();
        let (raw, w, h) = rpg_schema::spritegen::render_building(&b.block);
        if let Some(full) = RgbaImage::from_raw(w, h, raw) {
            let sp = if T == 32 {
                full
            } else {
                imageops::resize(
                    &full,
                    bw as u32 * T,
                    bh as u32 * T,
                    imageops::FilterType::Nearest,
                )
            };
            let (px, py) = at(b.x, b.y);
            tall.push((py + T as i64, px, sp));
        }
    }
    tall.sort_by_key(|(bottom, _, _)| *bottom);
    for (bottom, x, sp) in &tall {
        imageops::overlay(&mut img, sp, *x, bottom - sp.height() as i64);
    }
    // 上層（issue #50）：屋頂、樹冠畫在最上面
    for y in 0..m.height {
        for x in 0..m.width {
            if let Some(name) = &m.overlay[m.index(x, y)] {
                let sprite = game
                    .tiles
                    .get(name)
                    .map(|t| t.sprite.clone())
                    .unwrap_or_else(|| name.clone());
                let sp = ld.get(&sprite);
                let (px, py) = at(x, y);
                imageops::overlay(
                    &mut img,
                    &sp,
                    px + (T as i64 - sp.width() as i64) / 2,
                    py + T as i64 - sp.height() as i64,
                );
            }
        }
    }
    // 出生點
    if opt.markers && !m.spawns.is_empty() {
        for (x, y) in m.spawns.values() {
            let (px, py) = at(*x, *y);
            let c = [80, 230, 255, 255];
            let t = T as i64;
            for k in 0..t {
                if k % 8 < 5 {
                    for w in 0..3 {
                        for (dx, dy) in [(k, w), (k, t - 1 - w), (w, k), (t - 1 - w, k)] {
                            blend(&mut img, px + dx, py + dy, c);
                        }
                    }
                }
            }
        }
        notes.push(format!(
            "青色虛線框：出生點（{}）",
            m.spawns
                .iter()
                .map(|(k, (x, y))| format!("{k} 在 {x},{y}"))
                .collect::<Vec<_>>()
                .join("、")
        ));
    }
    // 格線與座標
    if opt.grid {
        for x in 0..=mw {
            let px = ox + (x * T) as i64;
            rect(&mut img, px, oy, 1, (mh * T) as i64, [0, 0, 0, 60]);
        }
        for y in 0..=mh {
            let py = oy + (y * T) as i64;
            rect(&mut img, ox, py, (mw * T) as i64, 1, [0, 0, 0, 60]);
        }
    }
    let label = [200, 205, 220, 255];
    for x in 0..m.width {
        let (px, _) = at(x, 0);
        number(&mut img, x, px + T as i64 / 2, 4, label);
    }
    for y in 0..m.height {
        let (_, py) = at(0, y);
        number(&mut img, y, MARGIN as i64 / 2, py + T as i64 / 2 - 5, label);
    }
    notes.push(format!(
        "地圖 {}（{}）{}×{} 格，上方與左方的數字是 x、y 座標，每格 {T} 像素",
        m.id, m.name, m.width, m.height
    ));

    let mut png = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(
            &mut std::io::Cursor::new(&mut png),
            image::ImageOutputFormat::Png,
        )
        .map_err(|e| format!("PNG 編碼失敗：{e}"))?;
    Ok((png, notes))
}

/// 把資料化特效（issue #66）畫成幾張畫格，左右排成一張 PNG。每格 200×150，深色背景，
/// 中間的灰框是敵人的位置。回傳 PNG 和說明。
pub fn render_effect(
    spec: &rpg_schema::effects::EffectSpec,
    frames: u32,
) -> Result<(Vec<u8>, Vec<String>), String> {
    use rpg_schema::effects::ParticleShape;
    const W: u32 = 200;
    const H: u32 = 150;
    let frames = frames.clamp(1, 12);
    let mut img = RgbaImage::from_pixel(W * frames, H, Rgba([24, 24, 36, 255]));
    let blend = |img: &mut RgbaImage, x: i64, y: i64, c: [f32; 4]| {
        if x < 0 || y < 0 || x >= img.width() as i64 || y >= img.height() as i64 {
            return;
        }
        let p = img.get_pixel_mut(x as u32, y as u32);
        let a = c[3].clamp(0.0, 1.0);
        for i in 0..3 {
            p.0[i] = (p.0[i] as f32 * (1.0 - a) + c[i] * 255.0 * a) as u8;
        }
    };
    let dur = spec.seconds();
    let mut notes = Vec::new();
    for f in 0..frames {
        let t = dur * (f as f32 + 0.5) / frames as f32;
        let (ox, oy) = ((f * W) as f32 + W as f32 / 2.0, H as f32 / 2.0 + 10.0);
        // 敵人位置（64×64 的灰框）與畫格分隔線
        for i in 0..64 {
            for (x, y) in [
                (ox - 32.0 + i as f32, oy - 32.0),
                (ox - 32.0 + i as f32, oy + 31.0),
                (ox - 32.0, oy - 32.0 + i as f32),
                (ox + 31.0, oy - 32.0 + i as f32),
            ] {
                blend(&mut img, x as i64, y as i64, [0.5, 0.5, 0.55, 0.6]);
            }
        }
        for y in 0..H {
            blend(&mut img, (f * W) as i64, y as i64, [0.4, 0.4, 0.5, 1.0]);
        }
        let fa = spec.flash_alpha(t);
        if fa > 0.0 {
            for y in 0..H {
                for x in 0..W {
                    blend(&mut img, (f * W + x) as i64, y as i64, [1.0, 1.0, 1.0, fa]);
                }
            }
        }
        for p in spec.particles(t, 0.5) {
            let (cx, cy) = (ox + p.x, oy + p.y);
            match p.shape {
                ParticleShape::Circle | ParticleShape::Square => {
                    let r = p.size.max(1.0);
                    for dy in -(r as i64)..=(r as i64) {
                        for dx in -(r as i64)..=(r as i64) {
                            let inside = p.shape == ParticleShape::Square
                                || ((dx * dx + dy * dy) as f32) <= r * r;
                            if inside {
                                blend(&mut img, cx as i64 + dx, cy as i64 + dy, p.rgba);
                            }
                        }
                    }
                }
                ParticleShape::Spark => {
                    let (dx, dy) = (p.angle.cos() * p.size, p.angle.sin() * p.size);
                    for s in 0..=20 {
                        let k = s as f32 / 20.0 * 2.0 - 1.0;
                        blend(&mut img, (cx + dx * k) as i64, (cy + dy * k) as i64, p.rgba);
                    }
                }
                ParticleShape::Ring => {
                    for s in 0..96 {
                        let a = s as f32 / 96.0 * std::f32::consts::TAU;
                        blend(
                            &mut img,
                            (ox + a.cos() * p.size) as i64,
                            (oy + a.sin() * p.size * 0.7) as i64,
                            p.rgba,
                        );
                    }
                }
            }
        }
        notes.push(format!("第 {} 格：{:.2} 秒", f + 1, t));
    }
    notes.insert(
        0,
        format!(
            "特效全長 {:.2} 秒、{} 顆粒子，由左到右 {frames} 格，灰框是敵人（縮小一半）",
            dur,
            spec.count()
        ),
    );
    let mut png = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(
            &mut std::io::Cursor::new(&mut png),
            image::ImageOutputFormat::Png,
        )
        .map_err(|e| format!("PNG 編碼失敗：{e}"))?;
    Ok((png, notes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effect_frames_render() {
        let p = rpg_schema::template_project(None);
        let spec = &p.config.effects["war_cry_fx"];
        let (png, notes) = render_effect(spec, 6).unwrap();
        let img = image::load_from_memory(&png).unwrap();
        assert_eq!((img.width(), img.height()), (1200, 150));
        assert_eq!(notes.len(), 7);
        if let Ok(dir) = std::env::var("RPG_PREVIEW_OUT") {
            std::fs::write(std::path::Path::new(&dir).join("effect.png"), &png).unwrap();
        }
    }
    use rpg_schema::template_project;

    #[test]
    fn builtin_list_matches_schema() {
        let here: Vec<&str> = BUILTIN.iter().map(|(n, _)| *n).collect();
        let schema: Vec<&str> = rpg_schema::assets::BUILTIN_IMAGES
            .iter()
            .map(|(_, n)| *n)
            .collect();
        assert_eq!(here, schema);
    }

    #[test]
    fn builtin32_list_matches_schema() {
        let here: Vec<&str> = BUILTIN32.iter().map(|(n, _)| *n).collect();
        let schema: Vec<&str> = rpg_schema::assets::BUILTIN_IMAGES_32
            .iter()
            .map(|(_, n)| *n)
            .collect();
        assert_eq!(here, schema);
    }

    #[test]
    fn tile_size_16_still_renders() {
        let mut p = template_project(None);
        p.config.tile_size = None;
        let (png, _) = render_map(
            &p,
            None,
            "village_01",
            &Options {
                grid: false,
                markers: false,
            },
        )
        .unwrap();
        assert!(image::load_from_memory(&png).is_ok());
    }

    #[test]
    fn renders_every_template_map() {
        let p = template_project(None);
        for (id, m) in &p.maps {
            let (png, notes) = render_map(
                &p,
                None,
                id,
                &Options {
                    grid: true,
                    markers: true,
                },
            )
            .unwrap();
            // 想看圖：RPG_PREVIEW_OUT=資料夾 cargo test -p rpg-mcp renders_every
            if let Ok(dir) = std::env::var("RPG_PREVIEW_OUT") {
                std::fs::write(format!("{dir}/{id}.png"), &png).unwrap();
            }
            let img = image::load_from_memory(&png).unwrap();
            let w = m.grid[0].chars().count() as u32;
            assert_eq!(img.width(), w * T + MARGIN, "{id}");
            assert!(notes.iter().any(|n| n.contains("座標")));
        }
        assert!(render_map(
            &p,
            None,
            "nope",
            &Options {
                grid: false,
                markers: false
            }
        )
        .is_err());
    }
}
