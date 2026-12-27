//! 用參數產生怪物圖與圖塊（issue #67）：project.json 的 monsters、tile_gen。
//!
//! 產生 32×32 的 RGBA（每像素 4 bytes，列優先）。純函式、不用亂數狀態，同樣的參數每次都一樣，
//! 播放器、MCP 預覽、匯出共用。想手改就用 MCP 的 bake_image 存成 PNG 再修。

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::effects::parse_color;

pub const SIZE: u32 = 32;

/// 怪物外形。
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MonsterShape {
    Slime,
    Bat,
    Skeleton,
    Ghost,
    Plant,
    Eye,
}

pub const MONSTER_SHAPES: &[&str] = &["slime", "bat", "skeleton", "ghost", "plant", "eye"];

/// 一隻參數怪物。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MonsterSpec {
    pub shape: MonsterShape,
    /// 身體顏色 #RRGGBB。
    pub color: String,
    /// 第二個顏色（花瓣、翅膀內側、眼睛虹膜……）；不寫自動用身體顏色調亮。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color2: Option<String>,
}

/// 圖塊花紋。
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TilePattern {
    Floor,
    Wall,
    Roof,
    Grass,
    Water,
    Wood,
    Sand,
}

pub const TILE_PATTERNS: &[&str] = &["floor", "wall", "roof", "grass", "water", "wood", "sand"];

/// 一個參數圖塊。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TileGenSpec {
    pub pattern: TilePattern,
    /// 主要顏色 #RRGGBB。
    pub color: String,
    /// 第二個顏色（縫隙、紋路）；不寫自動用主色調暗。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color2: Option<String>,
}

type Rgb = [f32; 3];

fn shade(c: Rgb, k: f32) -> Rgb {
    if k >= 1.0 {
        [
            c[0] + (1.0 - c[0]) * (k - 1.0),
            c[1] + (1.0 - c[1]) * (k - 1.0),
            c[2] + (1.0 - c[2]) * (k - 1.0),
        ]
    } else {
        [c[0] * k, c[1] * k, c[2] * k]
    }
}

/// 固定的雜湊雜訊（0～1）。
fn noise(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374_761_393)
        ^ (y as u32).wrapping_mul(668_265_263)
        ^ seed.wrapping_mul(2_246_822_519);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) & 0xffff) as f32 / 65535.0
}

struct Canvas {
    px: Vec<u8>,
}

impl Canvas {
    fn new() -> Self {
        Canvas {
            px: vec![0; (SIZE * SIZE * 4) as usize],
        }
    }
    fn set(&mut self, x: i32, y: i32, c: Rgb, a: f32) {
        if x < 0 || y < 0 || x >= SIZE as i32 || y >= SIZE as i32 {
            return;
        }
        let i = ((y as u32 * SIZE + x as u32) * 4) as usize;
        let old_a = self.px[i + 3] as f32 / 255.0;
        let na = a + old_a * (1.0 - a);
        for k in 0..3 {
            let old = self.px[i + k] as f32 / 255.0;
            let v = if na > 0.0 {
                (c[k] * a + old * old_a * (1.0 - a)) / na
            } else {
                0.0
            };
            self.px[i + k] = (v.clamp(0.0, 1.0) * 255.0) as u8;
        }
        self.px[i + 3] = (na * 255.0) as u8;
    }
    fn get_a(&self, x: i32, y: i32) -> u8 {
        if x < 0 || y < 0 || x >= SIZE as i32 || y >= SIZE as i32 {
            return 0;
        }
        self.px[((y as u32 * SIZE + x as u32) * 4 + 3) as usize]
    }
    /// 填一個橢圓，上半部亮、下半部暗。
    fn ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, c: Rgb, a: f32) {
        for y in 0..SIZE as i32 {
            for x in 0..SIZE as i32 {
                let dx = (x as f32 + 0.5 - cx) / rx;
                let dy = (y as f32 + 0.5 - cy) / ry;
                if dx * dx + dy * dy <= 1.0 {
                    let light = 1.0 - (dy * 0.25 + dx * 0.1);
                    self.set(x, y, shade(c, light.clamp(0.7, 1.2)), a);
                }
            }
        }
    }
    fn rect(&mut self, x0: i32, y0: i32, w: i32, h: i32, c: Rgb, a: f32) {
        for y in y0..y0 + h {
            for x in x0..x0 + w {
                self.set(x, y, c, a);
            }
        }
    }
    /// 不透明區域外圍描一圈深色邊。
    fn outline(&mut self, c: Rgb) {
        let mut edge = Vec::new();
        for y in 0..SIZE as i32 {
            for x in 0..SIZE as i32 {
                if self.get_a(x, y) == 0
                    && [(1, 0), (-1, 0), (0, 1), (0, -1)]
                        .iter()
                        .any(|(dx, dy)| self.get_a(x + dx, y + dy) > 128)
                {
                    edge.push((x, y));
                }
            }
        }
        for (x, y) in edge {
            self.set(x, y, c, 1.0);
        }
    }
}

const INK: Rgb = [0.10, 0.10, 0.16];
const WHITE: Rgb = [1.0, 1.0, 1.0];

fn eyes(c: &mut Canvas, y: i32, gap: i32, cx: i32) {
    for sx in [cx - gap, cx + gap - 2] {
        c.rect(sx, y, 3, 3, WHITE, 1.0);
        c.rect(sx + 1, y + 1, 2, 2, INK, 1.0);
    }
}

/// 產生一隻 32×32 的怪物圖。
pub fn render_monster(spec: &MonsterSpec) -> Vec<u8> {
    let body = parse_color(&spec.color).unwrap_or([0.4, 0.8, 0.4]);
    let second = spec
        .color2
        .as_deref()
        .and_then(parse_color)
        .unwrap_or_else(|| shade(body, 1.4));
    let mut c = Canvas::new();
    match spec.shape {
        MonsterShape::Slime => {
            c.ellipse(16.0, 22.0, 12.0, 9.0, body, 1.0);
            c.rect(5, 22, 22, 7, body, 1.0);
            c.ellipse(16.0, 28.0, 11.0, 2.5, shade(body, 0.75), 1.0);
            c.ellipse(11.0, 17.0, 3.0, 2.0, shade(second, 1.3), 0.9);
            eyes(&mut c, 20, 4, 16);
        }
        MonsterShape::Bat => {
            for i in 0..12 {
                let h = 10 - (i as f32 * 0.7) as i32;
                c.rect(15 - i - 1, 12 + (i / 3), 1, h.max(2), shade(body, 0.8), 1.0);
                c.rect(16 + i + 1, 12 + (i / 3), 1, h.max(2), shade(body, 0.8), 1.0);
                if i > 2 && i % 4 == 0 {
                    c.rect(15 - i - 1, 14 + (i / 3), 1, (h - 3).max(1), second, 1.0);
                    c.rect(16 + i + 1, 14 + (i / 3), 1, (h - 3).max(1), second, 1.0);
                }
            }
            c.ellipse(16.0, 16.0, 5.0, 6.0, body, 1.0);
            c.rect(12, 9, 2, 3, body, 1.0);
            c.rect(18, 9, 2, 3, body, 1.0);
            c.rect(13, 14, 2, 2, [1.0, 0.2, 0.2], 1.0);
            c.rect(17, 14, 2, 2, [1.0, 0.2, 0.2], 1.0);
        }
        MonsterShape::Skeleton => {
            let bone = body;
            c.ellipse(16.0, 9.0, 6.0, 6.0, bone, 1.0);
            c.rect(13, 13, 6, 3, bone, 1.0);
            c.rect(12, 8, 3, 3, INK, 1.0);
            c.rect(17, 8, 3, 3, INK, 1.0);
            c.rect(15, 16, 2, 9, bone, 1.0);
            for r in 0..3 {
                c.rect(11, 17 + r * 2, 10, 1, shade(bone, 0.9), 1.0);
            }
            c.rect(9, 17, 2, 7, bone, 1.0);
            c.rect(21, 17, 2, 7, bone, 1.0);
            c.rect(12, 25, 2, 6, bone, 1.0);
            c.rect(18, 25, 2, 6, bone, 1.0);
            c.rect(24, 12, 1, 12, second, 1.0);
            c.rect(22, 21, 5, 1, second, 1.0);
        }
        MonsterShape::Ghost => {
            c.ellipse(16.0, 13.0, 10.0, 10.0, body, 0.85);
            c.rect(6, 13, 21, 12, body, 0.85);
            for i in 0..5 {
                c.ellipse(8.0 + i as f32 * 4.0, 25.0, 2.0, 2.5, body, 0.85);
            }
            c.rect(11, 11, 3, 4, INK, 1.0);
            c.rect(18, 11, 3, 4, INK, 1.0);
            c.ellipse(16.0, 19.0, 2.0, 2.5, INK, 1.0);
            c.ellipse(11.0, 7.0, 2.5, 1.5, shade(second, 1.3), 0.6);
        }
        MonsterShape::Plant => {
            let stem = [0.25, 0.55, 0.25];
            c.rect(15, 16, 3, 14, stem, 1.0);
            c.ellipse(10.0, 24.0, 5.0, 2.5, stem, 1.0);
            c.ellipse(22.0, 21.0, 5.0, 2.5, stem, 1.0);
            for i in 0..6 {
                let a = i as f32 * std::f32::consts::TAU / 6.0;
                c.ellipse(
                    16.0 + a.cos() * 7.0,
                    11.0 + a.sin() * 6.0,
                    4.0,
                    4.0,
                    second,
                    1.0,
                );
            }
            c.ellipse(16.0, 11.0, 6.0, 5.0, body, 1.0);
            c.rect(12, 12, 9, 3, INK, 1.0);
            for x in (13..20).step_by(2) {
                c.rect(x, 12, 1, 1, WHITE, 1.0);
            }
        }
        MonsterShape::Eye => {
            c.ellipse(16.0, 15.0, 11.0, 10.0, WHITE, 1.0);
            c.ellipse(16.0, 16.0, 6.0, 6.0, body, 1.0);
            c.ellipse(16.0, 16.0, 3.0, 3.0, INK, 1.0);
            c.rect(14, 13, 2, 2, WHITE, 1.0);
            for i in 0..4 {
                c.rect(8 + i * 5, 25, 2, 5, second, 1.0);
            }
        }
    }
    c.outline(shade(body, 0.3));
    c.px
}

/// 產生一張 32×32 的圖塊。
pub fn render_tile(spec: &TileGenSpec) -> Vec<u8> {
    let base = parse_color(&spec.color).unwrap_or([0.5, 0.5, 0.5]);
    let line = spec
        .color2
        .as_deref()
        .and_then(parse_color)
        .unwrap_or_else(|| shade(base, 0.6));
    let mut c = Canvas::new();
    let s = SIZE as i32;
    for y in 0..s {
        for x in 0..s {
            let n = noise(x, y, 7) * 0.12 + 0.94;
            let col = match spec.pattern {
                TilePattern::Floor => {
                    if x % 16 == 0 || y % 16 == 0 {
                        line
                    } else {
                        shade(
                            base,
                            n + if (x / 16 + y / 16) % 2 == 0 {
                                0.04
                            } else {
                                -0.04
                            },
                        )
                    }
                }
                TilePattern::Wall => {
                    let row = y / 8;
                    let off = if row % 2 == 0 { 0 } else { 8 };
                    if y % 8 == 7 || (x + off) % 16 == 15 {
                        line
                    } else if y % 8 == 0 {
                        shade(base, 1.15)
                    } else {
                        shade(base, n)
                    }
                }
                TilePattern::Roof => {
                    let row = y / 6;
                    let off = if row % 2 == 0 { 0 } else { 4 };
                    if y % 6 == 5 {
                        line
                    } else if (x + off) % 8 == 7 {
                        shade(base, 0.8)
                    } else {
                        shade(base, n * (1.1 - (y % 6) as f32 * 0.05))
                    }
                }
                TilePattern::Grass => {
                    let blade = noise(x, y / 3, 11) > 0.86;
                    if blade {
                        line
                    } else {
                        shade(base, n)
                    }
                }
                TilePattern::Water => {
                    let w = ((x as f32 * 0.4 + (y / 8) as f32 * 2.0).sin() * 1.5) as i32;
                    if (y + w) % 8 == 0 && noise(x / 4, y, 3) > 0.3 {
                        shade(base, 1.35)
                    } else {
                        shade(base, n)
                    }
                }
                TilePattern::Wood => {
                    let plank = y / 8;
                    let off = (plank * 11) % 32;
                    if y % 8 == 7 || (x + off) % 32 == 0 {
                        line
                    } else {
                        let grain = ((x as f32 * 0.7 + plank as f32 * 3.0).sin() * 0.04) + n;
                        shade(base, grain)
                    }
                }
                TilePattern::Sand => {
                    if noise(x, y, 5) > 0.93 {
                        line
                    } else {
                        shade(base, n + noise(x / 3, y / 3, 9) * 0.06)
                    }
                }
            };
            c.set(x, y, col, 1.0);
        }
    }
    c.px
}

/// 專案設定裡這個名稱的參數圖（怪物或圖塊），沒有回傳 None。
pub fn generated_rgba(
    monsters: &std::collections::BTreeMap<String, MonsterSpec>,
    tiles: &std::collections::BTreeMap<String, TileGenSpec>,
    name: &str,
) -> Option<Vec<u8>> {
    if let Some(m) = monsters.get(name) {
        return Some(render_monster(m));
    }
    tiles.get(name).map(render_tile)
}

/// 畫一棟建築（issue #73）：每格 32 像素，回傳 (RGBA, 寬, 高)。下面幾列是牆，上面是屋頂。
pub fn render_building(b: &crate::model::BuildingBlock) -> (Vec<u8>, u32, u32) {
    use crate::model::BuildingStyle as S;
    let (gw, gh) = b.size();
    let (w, h) = (gw * 32, gh * 32);
    let (def_wall, def_roof) = match b.building {
        S::House => ([0.88, 0.80, 0.64], [0.66, 0.24, 0.20]),
        S::Shop => ([0.70, 0.50, 0.32], [0.22, 0.38, 0.64]),
        S::Inn => ([0.90, 0.84, 0.70], [0.26, 0.50, 0.30]),
        S::Tower => ([0.62, 0.62, 0.66], [0.36, 0.36, 0.44]),
        S::Wall => ([0.60, 0.58, 0.56], [0.60, 0.58, 0.56]),
    };
    let wall = b.wall.as_deref().and_then(parse_color).unwrap_or(def_wall);
    let roof = b.roof.as_deref().and_then(parse_color).unwrap_or(def_roof);
    let stone = matches!(b.building, S::Tower | S::Wall);
    // 牆幾列：城牆整面都是牆；其他依高度，至少一列
    let wall_rows = if b.building == S::Wall {
        gh
    } else if gh >= 3 {
        (gh + 1) / 2 - if gh % 2 == 1 { 1 } else { 0 }
    } else {
        1
    }
    .max(1);
    let wall_top = h - wall_rows * 32;
    let mut px = vec![0u8; (w * h * 4) as usize];
    let ink = shade(wall, 0.35);
    // 牆
    for y in wall_top..h {
        for x in 0..w {
            let n = noise(x, y, 21) * 0.08 + 0.96;
            let c = if stone {
                let row = (y - wall_top) / 8;
                let off = if row % 2 == 0 { 0 } else { 8 };
                if (y - wall_top) % 8 == 7 || (x + off) % 16 == 15 {
                    shade(wall, 0.72)
                } else {
                    shade(wall, n)
                }
            } else if b.building == S::Shop {
                if x % 8 == 7 {
                    shade(wall, 0.75)
                } else {
                    shade(wall, n)
                }
            } else {
                // 灰泥牆加木頭框
                let beam = x % 32 == 0 || x % 32 == 31 || y == wall_top || y == wall_top + 1;
                if beam {
                    [0.42, 0.28, 0.18]
                } else {
                    shade(wall, n)
                }
            };
            put(&mut px, w, h, x, y, c);
        }
    }
    // 牆底的陰影線
    for x in 0..w {
        put(&mut px, w, h, x, h - 1, shade(wall, 0.5));
        put(&mut px, w, h, x, h - 2, shade(wall, 0.7));
    }
    // 屋頂（城牆是城垛）
    if b.building == S::Wall {
        for x in 0..w {
            for y in 0..6 {
                let gap = (x / 8) % 2 == 1;
                if gap {
                    // 城垛的缺口：透明
                    let i = ((y * w + x) * 4) as usize;
                    px[i + 3] = 0;
                } else if y == 0 {
                    put(&mut px, w, h, x, y, shade(wall, 1.15));
                }
            }
        }
    } else {
        for y in 0..wall_top {
            // 屋簷比牆稍微突出：用陰影帶表現
            let t = y as f32 / wall_top.max(1) as f32;
            for x in 0..w {
                let row = y / 5;
                let off = if row % 2 == 0 { 0 } else { 4 };
                let mut c = if y % 5 == 4 {
                    shade(roof, 0.65)
                } else if (x + off) % 8 == 7 {
                    shade(roof, 0.82)
                } else {
                    shade(roof, (noise(x, y, 33) * 0.08 + 0.92) * (1.12 - t * 0.2))
                };
                if y < 3 {
                    c = shade(roof, 0.55); // 屋脊
                }
                if x < 2 || x >= w - 2 {
                    c = shade(roof, 0.6);
                }
                put(&mut px, w, h, x, y, c);
            }
        }
        // 屋簷投在牆上的影子
        for y in wall_top..(wall_top + 4).min(h) {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                for k in 0..3 {
                    px[i + k] = (px[i + k] as f32 * 0.7) as u8;
                }
            }
        }
    }
    // 窗戶：牆的每一格（門以外）中間一扇
    let door = b.door_x();
    let bottom_row_top = h - 32;
    if b.building != S::Wall {
        for gx in 0..gw {
            for wr in 0..wall_rows {
                let top = h - (wr + 1) * 32;
                if wr == 0 && Some(gx) == door {
                    continue;
                }
                let (x0, y0) = (gx * 32 + 10, top + 9);
                for y in y0..y0 + 12 {
                    for x in x0..x0 + 12 {
                        let edge = x == x0 || x == x0 + 11 || y == y0 || y == y0 + 11;
                        let cross = x == x0 + 6 || y == y0 + 6;
                        let c = if edge || cross {
                            [0.36, 0.24, 0.16]
                        } else {
                            [0.55, 0.75, 0.95]
                        };
                        put(&mut px, w, h, x, y, c);
                    }
                }
            }
        }
    }
    // 門
    if let Some(d) = door {
        let (x0, y0) = (d * 32 + 7, bottom_row_top + 6);
        for y in y0..h - 1 {
            for x in x0..x0 + 18 {
                let arch = b.building == S::Wall || b.building == S::Tower;
                if arch {
                    // 拱門：上緣圓弧、裡面是暗的通道
                    let dx = x as f32 - (x0 as f32 + 8.5);
                    let dy = y as f32 - (y0 as f32 + 9.0);
                    if dy < 0.0 && dx * dx + dy * dy > 81.0 {
                        continue;
                    }
                    put(&mut px, w, h, x, y, [0.12, 0.10, 0.10]);
                } else {
                    let frame = x == x0 || x == x0 + 17 || y == y0;
                    let c = if frame {
                        [0.30, 0.18, 0.10]
                    } else if x % 4 == 0 {
                        [0.42, 0.26, 0.14]
                    } else {
                        [0.56, 0.36, 0.20]
                    };
                    put(&mut px, w, h, x, y, c);
                }
            }
        }
        if !matches!(b.building, S::Wall | S::Tower) {
            put(&mut px, w, h, x0 + 14, y0 + 13, [0.95, 0.85, 0.4]);
        }
        // 商店的遮雨棚、旅館的招牌
        if b.building == S::Shop {
            for y in bottom_row_top - 2..bottom_row_top + 5 {
                for x in d * 32 + 1..d * 32 + 31 {
                    let stripe = (x / 5) % 2 == 0;
                    put(
                        &mut px,
                        w,
                        h,
                        x,
                        y,
                        if stripe {
                            [0.85, 0.2, 0.2]
                        } else {
                            [0.95, 0.95, 0.92]
                        },
                    );
                }
            }
        }
        if b.building == S::Inn {
            let sx = (d * 32 + 26).min(w - 9);
            for y in bottom_row_top + 2..bottom_row_top + 12 {
                for x in sx..sx + 8 {
                    let edge = x == sx
                        || x == sx + 7
                        || y == bottom_row_top + 2
                        || y == bottom_row_top + 11;
                    put(
                        &mut px,
                        w,
                        h,
                        x,
                        y,
                        if edge {
                            [0.30, 0.18, 0.10]
                        } else {
                            [0.85, 0.70, 0.30]
                        },
                    );
                }
            }
        }
    }
    // 外框
    for x in 0..w {
        if px[((x) * 4 + 3) as usize] > 0 {
            put(&mut px, w, h, x, 0, ink);
        }
    }
    for y in 0..h {
        put(&mut px, w, h, 0, y, ink);
        put(&mut px, w, h, w - 1, y, ink);
    }
    (px, w as u32, h as u32)
}

fn put(px: &mut [u8], w: i32, h: i32, x: i32, y: i32, c: Rgb) {
    if x < 0 || y < 0 || x >= w || y >= h {
        return;
    }
    let i = ((y * w + x) * 4) as usize;
    px[i] = (c[0].clamp(0.0, 1.0) * 255.0) as u8;
    px[i + 1] = (c[1].clamp(0.0, 1.0) * 255.0) as u8;
    px[i + 2] = (c[2].clamp(0.0, 1.0) * 255.0) as u8;
    px[i + 3] = 255;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buildings_have_the_right_size() {
        for style in ["house", "shop", "inn", "tower", "wall"] {
            let b: crate::model::BuildingBlock =
                serde_json::from_str(&format!(r#"{{"building":"{style}","width":4,"height":3}}"#))
                    .unwrap();
            let (px, w, h) = render_building(&b);
            assert_eq!((w, h), (128, 96), "{style}");
            assert_eq!(px.len(), (w * h * 4) as usize);
        }
    }

    #[test]
    fn every_shape_and_pattern_draws_something() {
        for sh in MONSTER_SHAPES {
            let spec: MonsterSpec =
                serde_json::from_str(&format!(r##"{{"shape":"{sh}","color":"#55aa33"}}"##))
                    .unwrap();
            let px = render_monster(&spec);
            assert_eq!(px.len(), 32 * 32 * 4);
            let opaque = px.chunks(4).filter(|p| p[3] > 0).count();
            assert!(opaque > 80, "{sh} 只有 {opaque} 個像素");
            assert!(opaque < 32 * 32, "{sh} 不該整片填滿");
            assert_eq!(px, render_monster(&spec), "同樣參數要畫出一樣的圖");
        }
        for pt in TILE_PATTERNS {
            let spec: TileGenSpec =
                serde_json::from_str(&format!(r##"{{"pattern":"{pt}","color":"#886644"}}"##))
                    .unwrap();
            let px = render_tile(&spec);
            assert!(px.chunks(4).all(|p| p[3] == 255), "{pt} 圖塊要整片不透明");
        }
    }
}
