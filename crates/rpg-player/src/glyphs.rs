//! 自己管理的文字貼圖，取代 macroquad 的字型快取。
//!
//! macroquad 的字型快取只增不減，塞滿時整張長寬各加倍（記憶體變四倍），放大時重新排列的
//! 順序又不固定，壓力測試裡偶爾一次撐到 4096² 甚至 8192²（64～256 MB）。這裡改成：
//! - 一張固定大小的貼圖（一般 1024²，字級很大時 2048²），只上傳新畫的那一小塊，
//!   不在記憶體留整張圖的副本；
//! - 每幀開始時快滿就整張清空重來，之後畫到的字再畫進去（一幀用到的字遠少於一張的容量）；
//! - 一幀內真的放不下時，那個字這一幀先不畫，下一幀清空後就有。

use macroquad::prelude::*;
use std::cell::RefCell;
use std::collections::HashMap;

/// 字和字之間留的空隙（像素），避免線性濾波吃到隔壁的字。
const GAP: u16 = 1;

#[derive(Clone, Copy)]
struct Glyph {
    x: u16,
    y: u16,
    w: u16,
    h: u16,
    xmin: f32,
    ymin: f32,
    advance: f32,
    /// false：這一幀貼圖放不下，只有寬度、不畫。
    placed: bool,
}

struct Atlas {
    tex: Texture2D,
    side: u16,
    map: HashMap<(char, u16), Glyph>,
    x: u16,
    y: u16,
    row: u16,
    full: bool,
}

impl Atlas {
    fn new(side: u16) -> Atlas {
        let n = side as usize * side as usize * 4;
        let tex = Texture2D::from_rgba8(side, side, &vec![0u8; n]);
        tex.set_filter(FilterMode::Linear);
        crate::perf::count_texture();
        Atlas {
            tex,
            side,
            map: HashMap::new(),
            x: 0,
            y: 0,
            row: 0,
            full: false,
        }
    }

    fn clear(&mut self) {
        self.map.clear();
        self.x = 0;
        self.y = 0;
        self.row = 0;
        self.full = false;
        crate::perf::count_font_rebuild();
    }

    /// 找一塊 w×h 的空位；放不下回傳 None。
    fn alloc(&mut self, w: u16, h: u16) -> Option<(u16, u16)> {
        if w + GAP * 2 > self.side {
            return None;
        }
        if self.x + w + GAP * 2 > self.side {
            self.y += self.row;
            self.x = 0;
            self.row = 0;
        }
        if self.y + h + GAP * 2 > self.side {
            self.full = true;
            return None;
        }
        let pos = (self.x + GAP, self.y + GAP);
        self.x += w + GAP * 2;
        self.row = self.row.max(h + GAP * 2);
        Some(pos)
    }
}

pub struct Glyphs {
    font: fontdue::Font,
    atlas: RefCell<Atlas>,
}

impl Glyphs {
    pub fn new(bytes: &[u8]) -> Option<Glyphs> {
        let font = fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default()).ok()?;
        Some(Glyphs {
            font,
            atlas: RefCell::new(Atlas::new(1024)),
        })
    }

    /// 每幀開始時呼叫，px 是對話字級（16）目前的點陣大小。
    /// 字級很大（4K 螢幕）時換成 2048² 的貼圖；快滿或上一幀放不下就清空。
    pub fn begin_frame(&self, px: u16) {
        let want = if px > 48 { 2048 } else { 1024 };
        let mut a = self.atlas.borrow_mut();
        if a.side != want {
            *a = Atlas::new(want);
            return;
        }
        let used = u32::from(a.y) + u32::from(a.row);
        if a.full || used * 100 > u32::from(a.side) * 80 {
            a.clear();
        }
    }

    fn glyph(&self, c: char, px: u16) -> Glyph {
        let mut a = self.atlas.borrow_mut();
        if let Some(g) = a.map.get(&(c, px)) {
            return *g;
        }
        let (m, bitmap) = self.font.rasterize(c, f32::from(px));
        let (w, h) = (m.width as u16, m.height as u16);
        let mut g = Glyph {
            x: 0,
            y: 0,
            w,
            h,
            xmin: m.xmin as f32,
            ymin: m.ymin as f32,
            advance: m.advance_width,
            placed: true,
        };
        if w > 0 && h > 0 {
            match a.alloc(w, h) {
                Some((x, y)) => {
                    let bytes: Vec<u8> = bitmap.iter().flat_map(|&v| [255, 255, 255, v]).collect();
                    let img = Image {
                        bytes,
                        width: w,
                        height: h,
                    };
                    a.tex
                        .update_part(&img, i32::from(x), i32::from(y), i32::from(w), i32::from(h));
                    g.x = x;
                    g.y = y;
                }
                // 這一幀放不下：先不畫，也不記下來，下一幀清空後再畫
                None => {
                    g.placed = false;
                    return g;
                }
            }
        }
        a.map.insert((c, px), g);
        g
    }

    /// 文字寬度（螢幕像素）。
    pub fn measure(&self, s: &str, px: u16, scale: f32) -> f32 {
        let mut w = 0.0;
        let mut prev = None;
        for c in s.chars() {
            if let Some(p) = prev {
                w += self
                    .font
                    .horizontal_kern(p, c, f32::from(px))
                    .unwrap_or(0.0)
                    * scale;
            }
            w += self.glyph(c, px).advance * scale;
            prev = Some(c);
        }
        w
    }

    /// 從 (x, baseline) 開始畫一行字。
    pub fn draw(&self, s: &str, x: f32, baseline: f32, px: u16, scale: f32, color: Color) {
        let tex = self.atlas.borrow().tex.clone();
        let mut pen = x;
        let mut prev = None;
        for c in s.chars() {
            if let Some(p) = prev {
                pen += self
                    .font
                    .horizontal_kern(p, c, f32::from(px))
                    .unwrap_or(0.0)
                    * scale;
            }
            prev = Some(c);
            let g = self.glyph(c, px);
            if g.placed && g.w > 0 && g.h > 0 {
                let (w, h) = (f32::from(g.w) * scale, f32::from(g.h) * scale);
                let dx = pen + g.xmin * scale;
                let dy = baseline - (f32::from(g.h) + g.ymin) * scale;
                let (dx, dy) = if scale == 1.0 {
                    (dx.round(), dy.round())
                } else {
                    (dx, dy)
                };
                draw_texture_ex(
                    &tex,
                    dx,
                    dy,
                    color,
                    DrawTextureParams {
                        dest_size: Some(vec2(w, h)),
                        source: Some(Rect::new(
                            f32::from(g.x),
                            f32::from(g.y),
                            f32::from(g.w),
                            f32::from(g.h),
                        )),
                        ..Default::default()
                    },
                );
            }
            pen += g.advance * scale;
        }
    }
}
