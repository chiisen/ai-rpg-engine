//! 用程式產生的介面圖：木紋、木框、夕陽標題背景與像素標題字。
//! 不用另外找素材，也就沒有授權與下載量的問題。

use macroquad::prelude::*;

/// 木框角落的大小（圖上像素＝邏輯座標）。
pub const CORNER: f32 = 8.0;
/// 標題背景的大小，和邏輯畫面相同。
const SCENE_W: i32 = 640;
const SCENE_H: i32 = 360;

/// 固定種子的亂數：每次產生的圖都一樣。
struct Rng(u32);

impl Rng {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        self.0 >> 16
    }
    fn range(&mut self, from: i32, to: i32) -> i32 {
        from + (self.next() as i32) % (to - from).max(1)
    }
}

fn rgb(c: [u8; 3]) -> Color {
    Color::from_rgba(c[0], c[1], c[2], 255)
}

fn fill(img: &mut Image, x: i32, y: i32, w: i32, h: i32, c: Color) {
    for py in y.max(0)..(y + h).min(img.height() as i32) {
        for px in x.max(0)..(x + w).min(img.width() as i32) {
            img.set_pixel(px as u32, py as u32, c);
        }
    }
}

fn texture(img: &Image) -> Texture2D {
    crate::perf::count_texture();
    let t = Texture2D::from_image(img);
    t.set_filter(FilterMode::Nearest);
    t
}

/// 可以重複鋪的深色木板，每 16 像素一條板縫。
pub fn planks() -> Texture2D {
    const SIDE: i32 = 128;
    let mut img = Image::gen_image_color(SIDE as u16, SIDE as u16, rgb([43, 29, 22]));
    let mut r = Rng(7);
    for _ in 0..44 {
        let (x, y, w) = (r.range(0, SIDE), r.range(0, SIDE), r.range(5, 19));
        fill(&mut img, x, y, w, 1, rgb([50, 34, 25]));
    }
    for y in (15..SIDE).step_by(16) {
        fill(&mut img, 0, y, SIDE, 1, rgb([34, 22, 17]));
    }
    texture(&img)
}

/// 九宮格木框，中間透明；studs 是四角的金色鉚釘。
pub fn frame(studs: bool) -> Texture2D {
    texture(&frame_image(studs))
}

fn frame_image(studs: bool) -> Image {
    let side = CORNER as i32 * 2 + 1;
    let mut img = Image::gen_image_color(side as u16, side as u16, BLANK);
    let out = rgb([17, 10, 8]);
    for y in 0..side {
        for x in 0..side {
            let depth = x.min(y).min(side - 1 - x).min(side - 1 - y);
            let lit = x == 1 || y == 1;
            let c = match depth {
                0 => out,
                1 if lit => rgb([158, 106, 58]),
                1 => rgb([63, 38, 22]),
                2 | 3 => rgb([107, 66, 38]),
                4 => rgb([201, 152, 63]),
                _ => continue,
            };
            img.set_pixel(x as u32, y as u32, c);
        }
    }
    for (x, y) in [(0, 0), (side - 1, 0), (0, side - 1), (side - 1, side - 1)] {
        img.set_pixel(x as u32, y as u32, BLANK);
    }
    if studs {
        for x in [1, side - 7] {
            for y in [1, side - 7] {
                fill(&mut img, x, y, 6, 6, out);
                fill(&mut img, x + 1, y + 1, 4, 4, rgb([214, 166, 74]));
                fill(&mut img, x + 1, y + 1, 2, 2, rgb([255, 226, 142]));
            }
        }
    }
    img
}

/// 標題背景的遠景：夕陽、山、森林。草地、大樹與角色用專案的圖塊另外畫在上面。
pub fn dusk() -> Texture2D {
    texture(&dusk_image())
}

fn dusk_image() -> Image {
    const SKY: [[f32; 3]; 7] = [
        [24.0, 28.0, 58.0],
        [38.0, 40.0, 78.0],
        [66.0, 54.0, 98.0],
        [112.0, 72.0, 108.0],
        [168.0, 96.0, 104.0],
        [218.0, 136.0, 100.0],
        [244.0, 182.0, 116.0],
    ];
    let mut img = Image::gen_image_color(SCENE_W as u16, SCENE_H as u16, rgb([24, 40, 48]));
    for y in 0..230 {
        let k = y as f32 / 230.0 * (SKY.len() - 1) as f32;
        let i = (k as usize).min(SKY.len() - 2);
        // 色階只分四段，看起來才像像素畫
        let f = ((k - i as f32) * 4.0).round() / 4.0;
        let c = [0, 1, 2].map(|n| (SKY[i][n] + (SKY[i + 1][n] - SKY[i][n]) * f) as u8);
        fill(&mut img, 0, y, SCENE_W, 1, rgb(c));
    }
    let mut r = Rng(8);
    for _ in 0..70 {
        let (x, y) = (r.range(0, SCENE_W), r.range(0, 95));
        let star = [[150, 148, 150], [196, 190, 180], [240, 232, 208]][r.range(0, 3) as usize];
        fill(&mut img, x, y, 1, 1, rgb(star));
    }
    for y in -24i32..=24 {
        let half = ((24 * 24 - y * y) as f32).sqrt() as i32;
        fill(
            &mut img,
            320 - half,
            174 + y,
            half * 2 + 1,
            1,
            rgb([255, 226, 160]),
        );
    }
    ridge(&mut img, 188.0, 26.0, [104, 74, 112], [1.4, 3.3, 2.2]);
    ridge(&mut img, 208.0, 16.0, [70, 58, 92], [3.7, 4.4, 4.8]);
    firs(&mut img, 232, [40, 48, 70], 2, (22, 45), 11);
    firs(&mut img, 256, [24, 40, 48], 9, (26, 53), 15);
    img
}

/// 一道山稜線，phase 決定起伏的位置。
fn ridge(img: &mut Image, base: f32, height: f32, color: [u8; 3], phase: [f32; 3]) {
    for x in (0..SCENE_W).step_by(2) {
        let fx = x as f32;
        let wave = 0.5 * (fx / 70.0 + phase[0]).sin()
            + 0.3 * (fx / 31.0 + phase[1]).sin()
            + 0.2 * (fx / 13.0 + phase[2]).sin();
        let top = (base - height * wave) as i32 / 2 * 2;
        fill(img, x, top, 2, 256 - top, rgb(color));
    }
}

/// 一排杉樹剪影，heights 是樹高範圍，gap 是最小間距。
fn firs(img: &mut Image, base: i32, color: [u8; 3], seed: u32, heights: (i32, i32), gap: i32) {
    let mut r = Rng(seed);
    let mut x = -10;
    while x < SCENE_W + 10 {
        let h = r.range(heights.0, heights.1);
        for i in 0..h {
            // 每 9 像素一層枝葉，越下面越寬
            let half = (((i % 9) as f32 + i as f32 * 0.32) * 0.75) as i32;
            fill(img, x - half, base - h + i, half * 2 + 1, 1, rgb(color));
        }
        x += r.range(gap, gap + 10);
    }
    fill(img, 0, base - 2, SCENE_W, 260 - base, rgb(color));
}

/// 像素標題字：把字的遮罩加上漸層、深色描邊與陰影。(w, h, mask) 來自 Glyphs::mask。
pub fn title_art((w, h, mask): (usize, usize, Vec<bool>), top: Color, bottom: Color) -> Texture2D {
    texture(&title_image(w, h, &mask, top, bottom))
}

fn title_image(w: usize, h: usize, mask: &[bool], top: Color, bottom: Color) -> Image {
    /// 描邊的粗細；四周要多留這麼多，下面再多留給陰影。
    const EDGE: usize = 2;
    let (iw, ih) = (w + EDGE * 2, h + EDGE * 3);
    let mut img = Image::gen_image_color(iw as u16, ih as u16, BLANK);
    let ink: Vec<(usize, usize)> = (0..w * h)
        .filter(|i| mask[*i])
        .map(|i| (i % w, i / w))
        .collect();
    let layers = [
        (EDGE as i32, Color::new(0.0, 0.0, 0.0, 0.5)),
        (0, rgb([66, 28, 24])),
    ];
    for (dy, c) in layers {
        for &(x, y) in &ink {
            fill(&mut img, x as i32, y as i32 + dy, 5, 5, c);
        }
    }
    for (x, y) in ink {
        let k = (y as f32 / h.max(1) as f32 * 6.0).round() / 6.0;
        let c = Color::new(
            top.r + (bottom.r - top.r) * k,
            top.g + (bottom.g - top.g) * k,
            top.b + (bottom.b - top.b) * k,
            1.0,
        );
        img.set_pixel((x + EDGE) as u32, (y + EDGE) as u32, c);
    }
    img
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_center_is_transparent_and_edges_are_solid() {
        for studs in [false, true] {
            let img = frame_image(studs);
            let mid = CORNER as u32;
            assert_eq!(img.get_pixel(mid, mid).a, 0.0);
            assert_eq!(img.get_pixel(mid, 0).a, 1.0);
            assert_eq!(img.get_pixel(0, mid).a, 1.0);
        }
    }

    #[test]
    fn title_image_has_room_for_outline_and_shadow() {
        let img = title_image(1, 1, &[true], WHITE, WHITE);
        assert_eq!((img.width(), img.height()), (5, 7));
        assert_eq!(img.get_pixel(2, 2), WHITE);
        // 空白標題也不能當掉
        title_image(0, 0, &[], WHITE, WHITE);
    }
}
