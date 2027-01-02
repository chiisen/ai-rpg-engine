//! 遊戲主迴圈：輸入、熱重載、畫面。

use std::collections::HashMap;
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;

use macroquad::prelude::*;
use rpg_core::battle::{battle_items, COMMANDS};
use rpg_core::{BattlePhase, Engine, Facing, Input, Mode, ShopTab};
use rpg_schema::model::QuestState;
use rpg_schema::{compile, template_project, validate, InstanceKind, Project};

use crate::assets::{Assets, Sprite, FONT_BYTES};

/// 邏輯解析度。
const VW: f32 = 640.0;
const VH: f32 = 360.0;
/// 網頁版設定（語言）的 localStorage 鍵。
#[cfg(target_arch = "wasm32")]
const WEB_SETTINGS_KEY: &str = "ai-rpg-engine:settings";
/// 一格的邏輯大小（16 px 像素圖放大 2 倍）。
const T: f32 = 32.0;
const MOVE_SECONDS: f32 = 0.13;

/// 走一格的時間：衝刺時快將近一倍（issue #62）。
fn step_seconds(dashing: bool) -> f32 {
    if dashing {
        MOVE_SECONDS * 0.55
    } else {
        MOVE_SECONDS
    }
}

pub enum Source {
    #[cfg(not(target_arch = "wasm32"))]
    Dir(PathBuf),
    /// 打包檔：專案與附帶的圖片。
    #[cfg(not(target_arch = "wasm32"))]
    Bundle(Box<Project>, std::collections::BTreeMap<String, Vec<u8>>),
    #[cfg(not(target_arch = "wasm32"))]
    Builtin,
    #[cfg(target_arch = "wasm32")]
    Web,
}

// ───────────────────────── 畫面座標換算與繪圖工具 ─────────────────────────

struct Ui {
    /// 字型與自己管理的文字貼圖（見 glyphs.rs）。
    glyphs: crate::glyphs::Glyphs,
    /// 目前字型裡有外框的字（字型瘦身用；專案出現新字時重建）。
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    font_chars: std::collections::BTreeSet<char>,
    /// 顯示前翻譯（原文語言時什麼都不做）。
    tr: rpg_schema::i18n::Translator,
    scale: f32,
    ox: f32,
    oy: f32,
    /// 直式畫面（手機直拿）：遊戲貼在上方，下方空白放觸控按鍵。
    portrait: bool,
    /// 直式時遊戲畫面下方的空白高度（邏輯座標）。
    below: f32,
    /// 介面圖（面板、游標、血條）。
    skin: crate::assets::Skin,
    /// 秒數，給游標晃動等小動畫用。
    time: f32,
    /// project.json 的 ui 設定（顏色、字級、位置）。
    theme: Theme,
    /// 滑鼠位置（邏輯座標）與有沒有按著，給按鈕變亮、壓下用；觸控沒有「指到」，是 None。
    pointer: Option<(Vec2, bool)>,
}

/// 介面外觀（issue #41）：把預設的顏色換成專案指定的顏色、放大文字、對話框與狀態框的位置。
#[derive(Clone)]
struct Theme {
    /// （預設色，專案指定的顏色）。
    colors: Vec<(Color, Color)>,
    panel: Option<Color>,
    font_scale: f32,
    dialogue_top: bool,
    dialogue_font: f32,
    /// 逐字顯示每秒幾個字（無限大＝一次顯示）。
    text_cps: f32,
    hud_show: bool,
    hud_bottom: bool,
    quest: bool,
    hints: bool,
}

impl Default for Theme {
    fn default() -> Self {
        Theme::from_config(&Default::default())
    }
}

impl Theme {
    fn from_config(c: &rpg_schema::model::UiConfig) -> Theme {
        use rpg_schema::model::{parse_color, VPos};
        let col = |v: &Option<String>| {
            v.as_deref()
                .and_then(parse_color)
                .map(|[r, g, b, a]| Color::new(r, g, b, a))
        };
        let pairs = [
            (INK, &c.colors.text),
            (DIM, &c.colors.dim),
            (GOLD, &c.colors.accent),
            (GREEN, &c.colors.hp),
            (BLUE_MP, &c.colors.mp),
            (RED, &c.colors.enemy_hp),
            (EXP_COLOR, &c.colors.exp),
        ];
        Theme {
            colors: pairs
                .iter()
                .filter_map(|(d, v)| col(v).map(|c| (*d, c)))
                .collect(),
            panel: col(&c.colors.panel),
            font_scale: c.font_scale.unwrap_or(1.0).clamp(0.8, 1.3),
            dialogue_top: c.dialogue.position == Some(VPos::Top),
            dialogue_font: c.dialogue.font_size.unwrap_or(17.0).clamp(12.0, 24.0),
            text_cps: c
                .dialogue
                .text_speed
                .as_deref()
                .and_then(rpg_schema::richtext::speed_cps)
                .unwrap_or(40.0),
            hud_show: c.hud.show.unwrap_or(true),
            hud_bottom: c.hud.position == Some(VPos::Bottom),
            quest: c.hud.quest.unwrap_or(true),
            hints: c.hud.hints.unwrap_or(true),
        }
    }

    /// 預設色換成專案指定的顏色（透明度相乘）；其他顏色不變。
    fn color(&self, c: Color) -> Color {
        let opaque = Color::new(c.r, c.g, c.b, 1.0);
        match self.colors.iter().find(|(d, _)| *d == opaque) {
            Some((_, n)) => Color::new(n.r, n.g, n.b, n.a * c.a),
            None => c,
        }
    }
}

const INK: Color = Color::new(0.96, 0.92, 0.82, 1.0);
const DIM: Color = Color::new(0.77, 0.68, 0.54, 1.0);
const GOLD: Color = Color::new(0.96, 0.78, 0.38, 1.0);
const RED: Color = Color::new(0.85, 0.27, 0.33, 1.0);
const GREEN: Color = Color::new(0.45, 0.85, 0.45, 1.0);
const BLUE_MP: Color = Color::new(0.55, 0.75, 1.0, 1.0);
const EXP_COLOR: Color = Color::new(0.95, 0.78, 0.35, 1.0);
/// 選單標題下面的分隔線。
const RULE: Color = Color::new(0.79, 0.60, 0.25, 0.8);
/// 戰鬥畫面隊伍狀態的第一列與每列高度。
const PARTY_Y: f32 = 214.0;
const PARTY_ROW: f32 = 20.0;

impl Ui {
    fn begin(&mut self) {
        let (sw, sh) = (screen_width(), screen_height());
        self.scale = (sw / VW).min(sh / VH);
        self.ox = (sw - VW * self.scale) / 2.0;
        // 畫面置中；直式時上下的黑邊各一半，下方那半用來寫提示
        let spare = (sh - VH * self.scale) / self.scale;
        self.portrait = spare > 160.0;
        self.oy = (sh - VH * self.scale) / 2.0;
        self.below = if self.portrait { spare / 2.0 } else { 0.0 };
        self.glyphs.begin_frame(self.px(16.0));
    }
    fn sx(&self, x: f32) -> f32 {
        self.ox + x * self.scale
    }
    fn sy(&self, y: f32) -> f32 {
        self.oy + y * self.scale
    }
    fn to_logical(&self, p: Vec2) -> Vec2 {
        vec2((p.x - self.ox) / self.scale, (p.y - self.oy) / self.scale)
    }
    fn rect(&self, x: f32, y: f32, w: f32, h: f32, c: Color) {
        crate::perf::count_draw();
        draw_rectangle(self.sx(x), self.sy(y), w * self.scale, h * self.scale, c);
    }
    /// 面板：預設是深色木板；專案指定了面板顏色就照那個顏色畫，不套木紋。
    fn frame(&self, x: f32, y: f32, w: f32, h: f32) {
        if let Some(p) = self.theme.panel {
            let tint = Color::new(
                (p.r * 2.2 + 0.08).min(1.0),
                (p.g * 2.2 + 0.08).min(1.0),
                (p.b * 2.2 + 0.08).min(1.0),
                p.a,
            );
            // 先鋪一層底，避免面板圖半透明時看到後面的地圖
            self.rect(x + 2.0, y + 2.0, w - 4.0, h - 4.0, p);
            self.nine_patch(&self.skin.panel, 14.0, 7.0, (x, y, w, h), tint);
            return;
        }
        self.rect(x + 2.0, y + 3.0, w, h, Color::new(0.0, 0.0, 0.0, 0.35));
        // 木板圖重複鋪滿框內
        let side = self.skin.planks.width();
        let (iw, ih) = (w - 8.0, h - 8.0);
        let mut ty = 0.0;
        while ty < ih {
            let mut tx = 0.0;
            while tx < iw {
                let (pw, ph) = (side.min(iw - tx), side.min(ih - ty));
                crate::perf::count_draw();
                draw_texture_ex(
                    &self.skin.planks,
                    self.sx(x + 4.0 + tx),
                    self.sy(y + 4.0 + ty),
                    WHITE,
                    DrawTextureParams {
                        dest_size: Some(vec2(pw * self.scale, ph * self.scale)),
                        source: Some(Rect::new(0.0, 0.0, pw, ph)),
                        ..Default::default()
                    },
                );
                tx += side;
            }
            ty += side;
        }
        // 名牌、狀態框這類小框不釘鉚釘，才不會擠到字
        let border = if h >= 80.0 {
            &self.skin.frame_studs
        } else {
            &self.skin.frame
        };
        let corner = crate::wood::CORNER;
        self.nine_patch(border, corner, corner, (x, y, w, h), WHITE);
    }
    /// 九宮格：四角不變形，邊與中間拉伸。m 是來源圖的角落大小，d 是畫面上的角落大小。
    fn nine_patch(
        &self,
        t: &Texture2D,
        m: f32,
        d: f32,
        (x, y, w, h): (f32, f32, f32, f32),
        tint: Color,
    ) {
        let (tw, th) = (t.width(), t.height());
        let d = d.min(w / 2.0).min(h / 2.0);
        let xs = [x, x + d, x + w - d, x + w];
        let ys = [y, y + d, y + h - d, y + h];
        let us = [0.0, m, tw - m, tw];
        let vs = [0.0, m, th - m, th];
        for j in 0..3 {
            for i in 0..3 {
                let (dx0, dx1, dy0, dy1) = (xs[i], xs[i + 1], ys[j], ys[j + 1]);
                if dx1 <= dx0 || dy1 <= dy0 {
                    continue;
                }
                draw_texture_ex(
                    t,
                    self.sx(dx0),
                    self.sy(dy0),
                    tint,
                    DrawTextureParams {
                        dest_size: Some(vec2((dx1 - dx0) * self.scale, (dy1 - dy0) * self.scale)),
                        source: Some(Rect::new(
                            us[i],
                            vs[j],
                            us[i + 1] - us[i],
                            vs[j + 1] - vs[j],
                        )),
                        ..Default::default()
                    },
                );
            }
        }
    }
    /// 列表裡選到的那一列的底色。
    fn select(&self, x: f32, y: f32, w: f32, h: f32) {
        self.rect(x, y, w, h, Color::new(1.0, 0.7, 0.35, 0.2));
    }
    /// 一行字：cy 是字的中線；align 0 靠左、0.5 置中、1 靠右。
    fn text_mid(&self, s: &str, x: f32, cy: f32, size: f32, c: Color, align: f32) {
        let x = x - self.measure(s, size) * align;
        // 基線在字級的 0.82，中文字的中線約在 0.43
        self.text(s, x, cy - size * self.theme.font_scale * 0.43, size, c);
    }
    /// 太寬就縮小字級，讓字不超出 max_w。
    fn fit(&self, s: &str, size: f32, max_w: f32) -> f32 {
        size * (max_w / self.measure(s, size).max(1.0)).min(1.0)
    }
    /// 選項游標：金色箭頭，左右輕輕晃動。
    fn cursor(&self, x: f32, y: f32, size: f32) {
        let s = size * 0.85;
        let bob = (self.time * 6.0).sin() * 1.5;
        draw_texture_ex(
            &self.skin.cursor,
            self.sx(x + bob),
            self.sy(y + size * 0.12),
            GOLD,
            DrawTextureParams {
                dest_size: Some(vec2(s * self.scale, s * self.scale)),
                ..Default::default()
            },
        );
    }
    /// 向下的金色箭頭（選目標時指著怪物），x 是中心。
    fn cursor_down(&self, x: f32, y: f32, size: f32) {
        let s = size * 0.85;
        draw_texture_ex(
            &self.skin.cursor,
            self.sx(x - s / 2.0),
            self.sy(y),
            GOLD,
            DrawTextureParams {
                dest_size: Some(vec2(s * self.scale, s * self.scale)),
                rotation: std::f32::consts::FRAC_PI_2,
                ..Default::default()
            },
        );
    }
    /// 「還有下一句」的提示：向下的小三角，上下跳動。
    fn more(&self, x: f32, y: f32, size: f32) {
        let s = size * 0.8;
        let bob = (self.time * 5.0).sin().abs() * 3.0;
        draw_texture_ex(
            &self.skin.cursor,
            self.sx(x),
            self.sy(y + bob),
            DIM,
            DrawTextureParams {
                dest_size: Some(vec2(s * self.scale, s * self.scale)),
                rotation: std::f32::consts::FRAC_PI_2,
                ..Default::default()
            },
        );
    }
    fn line(&self, x0: f32, y0: f32, x1: f32, y1: f32, w: f32, c: Color) {
        crate::perf::count_draw();
        draw_line(
            self.sx(x0),
            self.sy(y0),
            self.sx(x1),
            self.sy(y1),
            w * self.scale,
            c,
        );
    }
    fn circle(&self, x: f32, y: f32, r: f32, c: Color) {
        draw_circle(self.sx(x), self.sy(y), r * self.scale, c);
    }
    fn px(&self, size: f32) -> u16 {
        (size * self.scale).round().clamp(6.0, 200.0) as u16
    }
    /// 字型快取只用四種點陣大小（12、16、20、32），其他字級從最接近的一級縮放畫。
    /// 每多一種大小，每個字就要多畫一張貼圖放進快取。
    fn font_bucket(size: f32) -> f32 {
        if size <= 12.0 {
            12.0
        } else if size <= 16.0 {
            16.0
        } else if size <= 22.0 {
            20.0
        } else {
            // 標題、演出這類大字：用大一級的點陣，不要放大太多變糊
            32.0
        }
    }
    /// y 是文字頂端。
    fn text(&self, s: &str, x: f32, y: f32, size: f32, c: Color) {
        self.text_raw(&self.tr.t(s), x, y, size, c);
    }
    /// 畫已經翻譯好的文字。
    fn text_raw(&self, s: &str, x: f32, y: f32, size: f32, c: Color) {
        crate::perf::count_draw();
        let size = size * self.theme.font_scale;
        let c = self.theme.color(c);
        let b = Self::font_bucket(size);
        let px = self.px(b);
        let scale = size / b;
        self.glyphs.draw(
            s,
            self.sx(x).round(),
            (self.sy(y) + px as f32 * scale * 0.82).round(),
            px,
            scale,
            c,
        );
    }
    fn text_shadow(&self, s: &str, x: f32, y: f32, size: f32, c: Color) {
        self.text(
            s,
            x + 1.0,
            y + 1.0,
            size,
            Color::new(0.0, 0.0, 0.0, 0.7 * c.a),
        );
        self.text(s, x, y, size, c);
    }
    fn measure(&self, s: &str, size: f32) -> f32 {
        self.measure_raw(&self.tr.t(s), size)
    }
    /// 量已經翻譯好的文字。
    fn measure_raw(&self, s: &str, size: f32) -> f32 {
        let size = size * self.theme.font_scale;
        let b = Self::font_bucket(size);
        self.glyphs.measure(s, self.px(b), size / b) / self.scale
    }
    fn text_center(&self, s: &str, cx: f32, y: f32, size: f32, c: Color) {
        let w = self.measure(s, size);
        self.text_shadow(s, cx - w / 2.0, y, size, c);
    }
    /// 依寬度換行：中文逐字換行，英文等有空白的文字在單字之間換行。
    fn wrap(&self, s: &str, size: f32, max_w: f32) -> Vec<String> {
        let s = &self.tr.t(s);
        let mut lines = Vec::new();
        for para in s.split('\n') {
            let mut cur = String::new();
            for ch in para.chars() {
                cur.push(ch);
                if self.measure_raw(&cur, size) > max_w {
                    cur.pop();
                    let word_char = ch.is_ascii_alphanumeric() || ch.is_ascii_punctuation();
                    match cur.rfind(' ').filter(|&sp| word_char && sp > 0) {
                        Some(sp) => {
                            let rest = cur[sp + 1..].to_string();
                            cur.truncate(sp);
                            lines.push(std::mem::take(&mut cur));
                            cur = rest;
                            cur.push(ch);
                        }
                        None => {
                            lines.push(std::mem::take(&mut cur));
                            if ch != ' ' {
                                cur.push(ch);
                            }
                        }
                    }
                }
            }
            lines.push(cur);
        }
        lines
    }
    fn sprite(&self, s: &Sprite, x: f32, y: f32, w: f32, h: f32, tint: Color) {
        crate::perf::count_draw();
        match s {
            // 64×64 一格的走路圖，人物只佔中間一半：放大兩倍、底部對齊，看起來才跟框一樣大
            Sprite::Sheet(t, f, _) if f.x == f.y => {
                self.sheet_frame(t, *f, 0, 0, x - w / 2.0, y + h, w * 2.0, h * 2.0, tint, 1.0)
            }
            Sprite::Sheet(t, f, _) => self.sheet_frame(t, *f, 0, 0, x, y + h, w, h, tint, 1.0),
            Sprite::Texture(t, _) => draw_texture_ex(
                t,
                self.sx(x).floor(),
                self.sy(y).floor(),
                tint,
                DrawTextureParams {
                    dest_size: Some(vec2((w * self.scale).ceil(), (h * self.scale).ceil())),
                    ..Default::default()
                },
            ),
            Sprite::Placeholder(c, label) => {
                let inset = w * 0.08;
                self.rect(x + inset, y + inset, w - inset * 2.0, h - inset * 2.0, *c);
                let size = (h * 0.38).max(8.0);
                let tw = self.measure(label, size);
                self.text(
                    label,
                    x + (w - tw) / 2.0,
                    y + (h - size) / 2.0 - 1.0,
                    size,
                    INK,
                );
            }
        }
    }
    /// 角色腳下的橢圓陰影。
    fn shadow(&self, cx: f32, cy: f32, rx: f32) {
        draw_ellipse(
            self.sx(cx),
            self.sy(cy),
            rx * self.scale,
            rx * 0.38 * self.scale,
            0.0,
            Color::new(0.0, 0.0, 0.0, 0.34),
        );
    }
    /// 可以左右鏡像、以腳底為基準上下伸縮的圖。
    #[allow(clippy::too_many_arguments)]
    fn sprite_ex(
        &self,
        s: &Sprite,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        tint: Color,
        flip: bool,
        sy: f32,
    ) {
        match s {
            Sprite::Sheet(t, f, _) if f.x == f.y => {
                self.sheet_frame(t, *f, 0, 0, x - w / 2.0, y + h, w * 2.0, h * 2.0, tint, sy)
            }
            Sprite::Sheet(t, f, _) => self.sheet_frame(t, *f, 0, 0, x, y + h, w, h * 2.0, tint, sy),
            Sprite::Texture(t, _) => {
                let hh = h * sy;
                draw_texture_ex(
                    t,
                    self.sx(x).floor(),
                    self.sy(y + h - hh).floor(),
                    tint,
                    DrawTextureParams {
                        dest_size: Some(vec2((w * self.scale).ceil(), (hh * self.scale).ceil())),
                        flip_x: flip,
                        ..Default::default()
                    },
                )
            }
            Sprite::Placeholder(..) => self.sprite(s, x, y, w, h, tint),
        }
    }
    /// 用接邊圖集（6×12 個四分之一格）拼一格。
    fn quarters(&self, t: &Texture2D, q: &[(u32, u32); 4], x: f32, y: f32) {
        let k = t.width() / 6.0;
        for (i, (sx, sy)) in q.iter().enumerate() {
            crate::perf::count_draw();
            let (ox, oy) = ((i % 2) as f32 * T / 2.0, (i / 2) as f32 * T / 2.0);
            let half = (T / 2.0 * self.scale).ceil();
            draw_texture_ex(
                t,
                self.sx(x + ox).floor(),
                self.sy(y + oy).floor(),
                WHITE,
                DrawTextureParams {
                    dest_size: Some(vec2(half, half)),
                    source: Some(Rect::new(*sx as f32 * k, *sy as f32 * k, k, k)),
                    ..Default::default()
                },
            );
        }
    }
    /// 畫走路圖的一格（row：0 下、1 右、2 上、3 左；col：0～3），底部對齊 bottom。
    #[allow(clippy::too_many_arguments)]
    fn sheet_frame(
        &self,
        t: &Texture2D,
        frame: Vec2,
        row: usize,
        col: usize,
        x: f32,
        bottom: f32,
        w: f32,
        h: f32,
        tint: Color,
        sy: f32,
    ) {
        crate::perf::count_draw();
        // 平滑放大過的貼圖比原圖大，用倍率換算回原圖座標
        let k = t.width() / (frame.x * 4.0);
        let src = Rect::new(
            col as f32 * frame.x * k,
            row as f32 * frame.y * k,
            frame.x * k,
            frame.y * k,
        );
        let hh = h * sy;
        draw_texture_ex(
            t,
            self.sx(x).floor(),
            self.sy(bottom - hh).floor(),
            tint,
            DrawTextureParams {
                dest_size: Some(vec2((w * self.scale).ceil(), (hh * self.scale).ceil())),
                source: Some(src),
                ..Default::default()
            },
        );
    }
    /// 像素風長條：深色外框，上緣亮、下緣暗。
    fn bar(&self, x: f32, y: f32, w: f32, h: f32, frac: f32, c: Color) {
        let c = self.theme.color(c);
        self.rect(x, y, w, h, Color::new(0.07, 0.04, 0.03, 1.0));
        self.rect(
            x + 1.0,
            y + 1.0,
            w - 2.0,
            h - 2.0,
            Color::new(0.14, 0.10, 0.09, 1.0),
        );
        let fill = (w - 2.0) * frac.clamp(0.0, 1.0);
        if fill <= 0.5 {
            return;
        }
        self.rect(x + 1.0, y + 1.0, fill, h - 2.0, c);
        if h > 5.0 {
            let light = Color::new(1.0, 1.0, 1.0, 0.3);
            let dark = Color::new(0.0, 0.0, 0.0, 0.3);
            self.rect(x + 1.0, y + 1.0, fill, 1.0, light);
            self.rect(x + 1.0, y + h - 2.0, fill, 1.0, dark);
        }
    }
}

// ───────────────────────── 輸入 ─────────────────────────

/// 有沒有用過觸控：畫面提示要寫「點」還是寫按鍵。
/// 以前畫在畫面上的方向鍵和 A／B 按鈕拿掉了，手機全部用點的（點地面走路、點人物對話、點選項）。
#[derive(Default)]
struct Pad {
    seen_touch: bool,
}

const PAD_INPUTS: [Input; 6] = [
    Input::Up,
    Input::Down,
    Input::Left,
    Input::Right,
    Input::Confirm,
    Input::Cancel,
];

impl Pad {
    fn update(&mut self) {
        if !touches().is_empty() {
            self.seen_touch = true;
        }
    }
}

fn shift_down() -> bool {
    is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift)
}

fn key_pressed(keys: &[KeyCode]) -> bool {
    keys.iter().any(|k| is_key_pressed(*k))
}
fn key_down(keys: &[KeyCode]) -> bool {
    keys.iter().any(|k| is_key_down(*k))
}

const KEYS: [&[KeyCode]; 6] = [
    &[KeyCode::Up, KeyCode::W],
    &[KeyCode::Down, KeyCode::S],
    &[KeyCode::Left, KeyCode::A],
    &[KeyCode::Right, KeyCode::D],
    &[KeyCode::Space, KeyCode::Enter, KeyCode::Z, KeyCode::KpEnter],
    &[KeyCode::Escape, KeyCode::X, KeyCode::Backspace],
];

// ───────────────────────── App ─────────────────────────

/// 地圖上要依腳底排序的東西（角色、大樹）。
struct Drawable {
    bottom: f32,
    sprite: Sprite,
    x: f32,
    w: f32,
    h: f32,
    kind: DrawKind,
}

#[derive(Clone, Copy)]
enum DrawKind {
    Plain,
    Breathing { breath: f32 },
    Walker { row: usize, col: usize, breath: f32 },
    Hopping { hop: f32, squash: f32, flip: bool },
}

/// 畫面外判定用的邊距（邏輯像素）：畫圖時會 floor／ceil 取整，留一點避免邊緣少畫。
const CULL_MARGIN: f32 = 2.0;

/// 畫圖範圍（邏輯座標）。
#[derive(Clone, Copy, Debug, PartialEq)]
struct ScreenBox {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

impl ScreenBox {
    fn new(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        ScreenBox {
            left,
            top,
            right,
            bottom,
        }
    }
    fn around(cx: f32, cy: f32, rx: f32, ry: f32) -> Self {
        ScreenBox::new(cx - rx, cy - ry, cx + rx, cy + ry)
    }
    fn union(self, other: ScreenBox) -> ScreenBox {
        ScreenBox {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }
    /// 有一部分碰到畫面就回傳 true；完全在畫面外才不畫。
    fn on_screen(self) -> bool {
        self.right > -CULL_MARGIN
            && self.left < VW + CULL_MARGIN
            && self.bottom > -CULL_MARGIN
            && self.top < VH + CULL_MARGIN
    }
}

/// 一般畫圖（UI::sprite）的範圍。square_sheet：64×64 走路圖會放大兩倍。
fn plain_sprite_box(x: f32, y: f32, w: f32, h: f32, square_sheet: bool) -> ScreenBox {
    if square_sheet {
        ScreenBox::new(x - w / 2.0, y - h, x + w * 1.5, y + h)
    } else {
        ScreenBox::new(x, y, x + w, y + h)
    }
}

/// 可伸縮畫圖（UI::sprite_ex）的範圍：bottom 是腳底，sy 是垂直伸縮倍率。
fn scaled_sprite_box(
    x: f32,
    bottom: f32,
    w: f32,
    h: f32,
    sheet: bool,
    square_sheet: bool,
    sy: f32,
) -> ScreenBox {
    let width = if square_sheet { w * 2.0 } else { w };
    let height = if sheet { h * 2.0 * sy } else { h * sy };
    let left = if square_sheet { x - w / 2.0 } else { x };
    ScreenBox::new(left, bottom - height, left + width, bottom)
}

/// 走路圖一格的實際範圍；frame 是每格原始像素大小，ts 是專案格子大小。
fn walker_box(x: f32, bottom: f32, frame: Vec2, ts: f32, breath: f32) -> ScreenBox {
    if frame.x <= 16.0 {
        // 16×32 的圖填滿一格寬、兩格高，腳底比格子下緣低 2
        let b = bottom + 2.0;
        ScreenBox::new(x, b - 2.0 * T * breath, x + T, b)
    } else {
        let (w, h): (f32, f32) = (frame / ts * T).into();
        let b = bottom + h * 2.0 / 64.0 - 4.0;
        let left = x + (T - w) / 2.0;
        ScreenBox::new(left, b - h * breath, left + w, b)
    }
}

/// 頭上記號（圓底加文字）的範圍：中心 x、圖的上緣 top。
fn head_mark_box(cx: f32, top: f32) -> ScreenBox {
    ScreenBox::new(cx - 12.0, top - 24.0, cx + 12.0, top + 4.0)
}

impl Drawable {
    /// 影子：(中心 x、中心 y、半寬)。Plain 不畫影子。
    fn shadow(&self) -> Option<(f32, f32, f32)> {
        match self.kind {
            DrawKind::Plain => None,
            DrawKind::Breathing { .. } | DrawKind::Hopping { .. } => {
                Some((self.x + T / 2.0, self.bottom - 3.0, T * 0.34))
            }
            DrawKind::Walker { .. } => Some((self.x + T / 2.0, self.bottom - 4.0, T * 0.36)),
        }
    }

    /// 實際會畫到的範圍（含放大、呼吸、跳動、影子）。
    fn bounds(&self, ts: f32) -> ScreenBox {
        let mut b = match (self.kind, &self.sprite) {
            (DrawKind::Plain, Sprite::Sheet(_, f, _)) => {
                plain_sprite_box(self.x, self.bottom - self.h, self.w, self.h, f.x == f.y)
            }
            (DrawKind::Plain, _) => {
                ScreenBox::new(self.x, self.bottom - self.h, self.x + self.w, self.bottom)
            }
            (DrawKind::Breathing { .. }, Sprite::Placeholder(..)) => {
                plain_sprite_box(self.x, self.bottom - self.h, self.w, self.h, false)
            }
            (DrawKind::Breathing { breath }, Sprite::Sheet(_, f, _)) => scaled_sprite_box(
                self.x,
                self.bottom,
                self.w,
                self.h,
                true,
                f.x == f.y,
                breath,
            ),
            (DrawKind::Breathing { breath }, _) => {
                scaled_sprite_box(self.x, self.bottom, self.w, self.h, false, false, breath)
            }
            (DrawKind::Hopping { hop, .. }, Sprite::Placeholder(..)) => ScreenBox::new(
                self.x,
                self.bottom + hop - self.h,
                self.x + self.w,
                self.bottom + hop,
            ),
            (DrawKind::Hopping { hop, squash, .. }, Sprite::Sheet(_, f, _)) => scaled_sprite_box(
                self.x,
                self.bottom + hop,
                self.w,
                self.h,
                true,
                f.x == f.y,
                squash,
            ),
            (DrawKind::Hopping { hop, squash, .. }, _) => scaled_sprite_box(
                self.x,
                self.bottom + hop,
                self.w,
                self.h,
                false,
                false,
                squash,
            ),
            (DrawKind::Walker { breath, .. }, Sprite::Sheet(_, f, _)) => {
                walker_box(self.x, self.bottom, *f, ts, breath)
            }
            (DrawKind::Walker { .. }, _) => {
                ScreenBox::new(self.x, self.bottom - self.h, self.x + self.w, self.bottom)
            }
        };
        if let Some((cx, cy, rx)) = self.shadow() {
            b = b.union(ScreenBox::around(cx, cy, rx, rx * 0.38));
        }
        b
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum DrawPass {
    Shadow,
    Body,
}

/// 先畫所有影子，再照原本的前後順序畫本體。
fn draw_passes(tall: &[Drawable]) -> impl Iterator<Item = (DrawPass, &Drawable)> + '_ {
    let shadows = tall
        .iter()
        .filter(|d| d.shadow().is_some())
        .map(|d| (DrawPass::Shadow, d));
    let bodies = tall.iter().map(|d| (DrawPass::Body, d));
    shadows.chain(bodies)
}

/// 自動遊玩：方向鍵按住一段時間，偶爾按確認或取消。
struct Autoplay {
    rng: rpg_core::Rng,
    frames: u64,
    held: Option<usize>,
    hold_left: u32,
}

impl Autoplay {
    fn from_env() -> Option<Self> {
        let frames: u64 = std::env::var("RPG_AUTOPLAY").ok()?.parse().ok()?;
        let seed = std::env::var("RPG_AUTOPLAY_SEED")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(1);
        Some(Autoplay {
            rng: rpg_core::Rng::new(seed),
            frames,
            held: None,
            hold_left: 0,
        })
    }

    /// 回傳這一幀按下的鍵與按住的方向（0 上、1 下、2 左、3 右）。
    fn next(&mut self, title: bool) -> (Vec<Input>, Option<usize>) {
        if title {
            return (vec![Input::Confirm], None);
        }
        if self.hold_left > 0 {
            self.hold_left -= 1;
            return (Vec::new(), self.held);
        }
        self.held = None;
        match self.rng.range(10) {
            0..=6 => {
                self.held = Some(self.rng.range(4));
                self.hold_left = 8 + self.rng.range(30) as u32;
                (Vec::new(), self.held)
            }
            7 | 8 => {
                self.hold_left = 4;
                (vec![Input::Confirm], None)
            }
            _ => {
                self.hold_left = 4;
                (vec![Input::Cancel], None)
            }
        }
    }
}

struct Anim {
    from: Vec2,
    to: Vec2,
    t: f32,
}

/// 滑鼠點擊移動：要走到哪一格，到了之後要不要面向某格並調查（NPC、寶箱、告示牌）。
struct WalkTarget {
    map: String,
    dest: (i32, i32),
    face: Option<(i32, i32)>,
    /// 走到 dest 後再往這個方向走一步，走出地圖邊緣到相鄰地圖。
    exit: Option<Input>,
}

/// 從 (x, y) 往 dir 走一步的格子。
fn step_toward(x: i32, y: i32, dir: Input) -> (i32, i32) {
    match dir {
        Input::Up => (x, y - 1),
        Input::Down => (x, y + 1),
        Input::Left => (x - 1, y),
        _ => (x + 1, y),
    }
}

impl WalkTarget {
    /// 點了地圖上的 (tx, ty)：能走就走過去；是 NPC、寶箱這類東西就走到最近的旁邊格子。
    /// 點在地圖外或地圖邊上、那一邊接著別張地圖：走到邊上再走出去。
    fn plan(e: &Engine, tx: i32, ty: i32) -> Option<WalkTarget> {
        if let Some(w) = Self::plan_exit(e, tx, ty) {
            return Some(w);
        }
        let m = e.map();
        if !m.in_bounds(tx, ty) {
            return None;
        }
        let here = (e.state.x, e.state.y);
        if (tx, ty) == here || e.passable(tx, ty) {
            return Some(WalkTarget {
                map: e.state.map.clone(),
                dest: (tx, ty),
                face: None,
                exit: None,
            });
        }
        // 擋路的東西：只有實例（NPC、寶箱、告示牌、商店……）才走過去調查，牆和水不理
        e.instances_at(m, tx, ty).first()?;
        let dest = [(0, -1), (0, 1), (-1, 0), (1, 0)]
            .iter()
            .map(|(dx, dy)| (tx + dx, ty + dy))
            .filter_map(|n| {
                if n == here {
                    Some((0, n))
                } else if m.in_bounds(n.0, n.1) && e.passable(n.0, n.1) {
                    e.path_to(n.0, n.1).map(|p| (p.len(), n))
                } else {
                    None
                }
            })
            .min()?
            .1;
        Some(WalkTarget {
            map: e.state.map.clone(),
            dest,
            face: Some((tx, ty)),
            exit: None,
        })
    }

    /// 點在地圖外，或點在地圖邊上而那一邊有相鄰地圖：找邊上最近、走得到、走出去有路的格子。
    fn plan_exit(e: &Engine, tx: i32, ty: i32) -> Option<WalkTarget> {
        let m = e.map();
        let (w, h) = (m.width, m.height);
        let dir = if tx < 0 || (tx == 0 && (0..h).contains(&ty)) {
            Input::Left
        } else if tx >= w || (tx == w - 1 && (0..h).contains(&ty)) {
            Input::Right
        } else if ty <= 0 {
            Input::Up
        } else if ty >= h - 1 {
            Input::Down
        } else {
            return None;
        };
        let horizontal = matches!(dir, Input::Left | Input::Right);
        let inside = !(tx < 0 || ty < 0 || tx >= w || ty >= h);
        let (cx, cy) = (tx.clamp(0, w - 1), ty.clamp(0, h - 1));
        let here = (e.state.x, e.state.y);
        let usable = |x: i32, y: i32| {
            let (ox, oy) = step_toward(x, y, dir);
            e.neighbor_target(&e.state.map, ox, oy).is_some()
                && ((x, y) == here || (e.passable(x, y) && e.path_to(x, y).is_some()))
        };
        // 點在地圖裡的邊上：只看那一格（不要點邊上一格就跑去別處）
        let best = if inside {
            usable(cx, cy).then_some((cx, cy))
        } else {
            let span = if horizontal { h } else { w };
            (0..span)
                .map(|k| if horizontal { (cx, k) } else { (k, cy) })
                .filter(|&(x, y)| usable(x, y))
                .min_by_key(|&(x, y)| (x - cx).abs() + (y - cy).abs())
        }?;
        Some(WalkTarget {
            map: e.state.map.clone(),
            dest: best,
            face: None,
            exit: Some(dir),
        })
    }

    /// 這一幀要送的輸入與是不是最後一步；回傳 None 表示走完或走不下去了。
    fn step(&self, e: &Engine) -> Option<(Vec<Input>, bool)> {
        if e.state.map != self.map {
            return None;
        }
        let here = (e.state.x, e.state.y);
        if here == self.dest {
            if let Some(d) = self.exit {
                return Some((vec![d], true));
            }
            let (fx, fy) = self.face?;
            let dir = match (fx - here.0, fy - here.1) {
                (0, -1) => Input::Up,
                (0, 1) => Input::Down,
                (-1, 0) => Input::Left,
                _ => Input::Right,
            };
            return Some((vec![dir, Input::Confirm], true));
        }
        let path = e.path_to(self.dest.0, self.dest.1)?;
        path.first().map(|d| (vec![*d], false))
    }
}

enum Screen {
    Title {
        cursor: usize,
    },
    Playing,
    /// 全滅且專案設定 game_over（issue #58）。
    GameOver {
        cursor: usize,
    },
    /// 結局的製作人員名單（issue #58）：（文字, 是不是標題）, 經過秒數。
    Ending {
        lines: Vec<(String, bool)>,
        t: f32,
    },
}

/// 結局名單捲動速度（邏輯像素／秒）與行高。
const CREDIT_SPEED: f32 = 32.0;
const CREDIT_ROW: f32 = 26.0;

/// 系統選單的項目。
#[derive(Clone, Copy, PartialEq)]
enum SystemItem {
    Save,
    Load,
    Sfx,
    Music,
    Smooth,
    Lighting,
    Perf,
    Snapshot,
    Help,
    Close,
}

fn system_items() -> Vec<SystemItem> {
    use SystemItem::*;
    let mut v = vec![Save, Load, Sfx, Music, Smooth, Lighting, Perf];
    if cfg!(not(target_arch = "wasm32")) {
        v.push(Snapshot);
    }
    v.extend([Help, Close]);
    v
}

/// 右上角「設定」按鈕的位置（邏輯座標）。
const SETTINGS_BUTTON: (f32, f32, f32, f32) = (VW - 52.0, 6.0, 46.0, 22.0);
const SYSTEM_TOP: f32 = 40.0;
const SYSTEM_ROW: f32 = 24.0;

/// 選單開著時「設定」改放在右下角「關閉」的左邊，才不會蓋住道具面板。
const SETTINGS_BUTTON_IN_MENU: (f32, f32, f32, f32) =
    (MENU_CLOSE.0 - 8.0 - 46.0, MENU_CLOSE.1, 46.0, MENU_CLOSE.3);

fn settings_button(mode: Option<&Mode>) -> (f32, f32, f32, f32) {
    match mode {
        Some(Mode::Menu(_)) => SETTINGS_BUTTON_IN_MENU,
        _ => SETTINGS_BUTTON,
    }
}

/// 右上角「選單」按鈕（在「設定」左邊）：滑鼠、手機打開 Esc 選單。
const MENU_BUTTON: (f32, f32, f32, f32) = (VW - 104.0, 6.0, 46.0, 22.0);

fn in_rect(p: Vec2, (x, y, w, h): (f32, f32, f32, f32)) -> bool {
    p.x >= x && p.x <= x + w && p.y >= y && p.y <= y + h
}

/// 從 (x, y) 開始、每列 row 高的第幾列（文字畫在列的上緣往下 4 的地方）。
fn row_at(p: Vec2, x: f32, w: f32, top: f32, row: f32, n: usize) -> Option<usize> {
    if p.x < x || p.x > x + w {
        return None;
    }
    let i = ((p.y - top + 4.0) / row).floor();
    (i >= 0.0 && (i as usize) < n).then_some(i as usize)
}

/// 游標從 from 往下（或往右）繞圈走到 to 要按幾下。
fn cycle_to(from: usize, to: usize, n: usize, key: Input) -> Vec<Input> {
    let n = n.max(1);
    vec![key; (to % n + n - from % n) % n]
}

/// 對話與訊息的選項框 (x, y, w, h)：第 i 個選項畫在 y + 8 + 26i。
/// msg 是訊息框的 (y, h)，below 表示選項框放在訊息框下面。
fn choice_box(u: &Ui, labels: &[&str], msg: (f32, f32), below: bool) -> (f32, f32, f32, f32) {
    let cw = labels
        .iter()
        .map(|l| u.measure(l, 16.0))
        .fold(0.0, f32::max)
        + 48.0;
    let ch = labels.len() as f32 * 26.0 + 14.0;
    let cy = if below {
        msg.0 + msg.1 + 8.0
    } else {
        msg.0 - ch - 8.0
    };
    (VW - cw - 20.0, cy, cw, ch)
}

/// 「是／否」確認框的位置與兩個按鈕的左上角。
fn confirm_layout(
    u: &Ui,
    c: &rpg_core::ConfirmBox,
) -> ((f32, f32, f32, f32), Vec<String>, [Vec2; 2]) {
    let w = 380.0;
    let text = u.tr.t(&c.text);
    let lines = u.wrap(&text, 16.0, w - 32.0);
    let h = 24.0 + lines.len() as f32 * 22.0 + 40.0;
    let (x, y) = ((VW - w) / 2.0, (VH - h) / 2.0);
    let cy = y + h - 34.0;
    let b = |i: f32| vec2(x + w / 2.0 - 70.0 + i * 90.0, cy);
    ((x, y, w, h), lines, [b(0.0), b(1.0)])
}

/// 點確認框：點「是」確定，點「否」取消；點框外不理。
fn confirm_click(u: &Ui, c: &rpg_core::ConfirmBox, p: Vec2) -> Vec<Input> {
    let (_, _, buttons) = confirm_layout(u, c);
    for (i, b) in buttons.iter().enumerate() {
        if in_rect(p, (b.x - 6.0, b.y - 8.0, 80.0, 30.0)) {
            return if i == 1 {
                vec![Input::Cancel]
            } else if c.cursor == 0 {
                vec![Input::Confirm]
            } else {
                vec![Input::Right, Input::Confirm]
            };
        }
    }
    Vec::new()
}

/// 數字輸入框 (x, y, w, h)。
fn number_box(digits: usize) -> (f32, f32, f32, f32) {
    let w = (60.0 + digits as f32 * 34.0).max(220.0);
    ((VW - w) / 2.0, 110.0, w, 144.0)
}

/// 數字輸入框下方的「確定」「取消」按鈕。
fn number_buttons(digits: usize) -> [(f32, f32, f32, f32); 2] {
    let (_, y, _, h) = number_box(digits);
    [
        (VW / 2.0 - 70.0, y + h - 34.0, 64.0, 24.0),
        (VW / 2.0 + 6.0, y + h - 34.0, 64.0, 24.0),
    ]
}

/// 商店框與「離開」按鈕。
const SHOP_PANEL: (f32, f32, f32, f32) = (60.0, 40.0, VW - 120.0, 270.0);
const SHOP_CLOSE: (f32, f32, f32, f32) = (VW - 60.0 - 64.0, 40.0 + 270.0 + 6.0, 64.0, 24.0);
/// 選單（狀態、道具、任務三個框）的「關閉」按鈕。
const MENU_CLOSE: (f32, f32, f32, f32) = (VW - 20.0 - 64.0, 332.0, 64.0, 24.0);
/// 選單的三個框：狀態、道具、任務。
const MENU_PANELS: [(f32, f32, f32, f32); 3] = [
    (20.0, 20.0, 200.0, 190.0),
    (232.0, 20.0, 388.0, 190.0),
    (20.0, 220.0, 600.0, 110.0),
];

/// 實例頭上的記號：金色「!」有任務可接、綠色「?」可以回報、藍色「!」告示牌還沒看過。
fn draw_head_mark(u: &Ui, cx: f32, top: f32, mark: rpg_core::HeadMark, t: f32) {
    use rpg_core::HeadMark;
    let (bg, label) = match mark {
        HeadMark::QuestOffer => (GOLD, "!"),
        HeadMark::QuestReady => (GREEN, "?"),
        HeadMark::Unread => (Color::new(0.55, 0.8, 1.0, 1.0), "!"),
    };
    let y = top - 10.0 + (t * 3.0).sin() * 2.0;
    u.circle(cx, y, 9.0, Color::new(0.08, 0.08, 0.14, 0.85));
    u.circle(cx, y, 7.5, bg);
    u.text_center(label, cx, y - 8.0, 14.0, Color::new(0.1, 0.08, 0.15, 1.0));
}

/// 存檔欄位視窗右上角的「取消」按鈕。
fn slot_cancel_button(n: usize) -> (f32, f32, f32, f32) {
    let (x, y0, w, _) = slot_layout(n);
    (x + w - 60.0, y0 - 30.0, 60.0, 22.0)
}

/// 木頭按鈕：滑鼠指到會變亮，按著會壓下去。
fn draw_button(u: &Ui, r: (f32, f32, f32, f32), label: &str) {
    draw_button_sized(u, r, label, 12.0, false);
}

/// selected：鍵盤游標停在這顆按鈕上。
fn draw_button_sized(u: &Ui, r: (f32, f32, f32, f32), label: &str, max_size: f32, selected: bool) {
    let (x, y, w, h) = r;
    let hover = u.pointer.is_some_and(|(p, _)| in_rect(p, r));
    let pressed = hover && u.pointer.is_some_and(|(_, down)| down);
    let bright = hover || selected;
    let base = if bright {
        Color::new(0.46, 0.28, 0.16, 1.0)
    } else {
        Color::new(0.38, 0.23, 0.13, 1.0)
    };
    let light = Color::new(0.55, 0.35, 0.20, 1.0);
    let dark = Color::new(0.22, 0.13, 0.08, 1.0);
    let (top, bottom) = if pressed {
        (dark, light)
    } else {
        (light, dark)
    };
    u.rect(x, y, w, h, Color::new(0.07, 0.04, 0.03, 1.0));
    u.rect(x + 1.0, y + 1.0, w - 2.0, h - 2.0, base);
    u.rect(x + 1.0, y + 1.0, w - 2.0, 1.0, top);
    u.rect(x + 1.0, y + h - 3.0, w - 2.0, 2.0, bottom);
    if bright {
        let gold = Color::new(0.89, 0.69, 0.31, 1.0);
        u.rect(x + 2.0, y + 2.0, w - 4.0, 1.0, gold);
        u.rect(x + 2.0, y + h - 4.0, w - 4.0, 1.0, gold);
        u.rect(x + 2.0, y + 2.0, 1.0, h - 5.0, gold);
        u.rect(x + w - 3.0, y + 2.0, 1.0, h - 5.0, gold);
    }
    let size = u.fit(label, max_size, w - 10.0);
    let cy = y + h / 2.0 - if pressed { 0.0 } else { 1.0 };
    let color = if bright { GOLD } else { INK };
    u.text_mid(label, x + w / 2.0, cy, size, color, 0.5);
}

/// 標題畫面第 i 個選項的按鈕，畫面與點擊判定共用。
fn title_button(i: usize) -> (f32, f32, f32, f32) {
    (246.0, 216.0 + i as f32 * 30.0, 148.0, 26.0)
}

/// 選單的一行「名稱　內容」拆成兩段（翻譯後中間可能是兩個半形空白）。
fn split_label(row: &str) -> (&str, &str) {
    let (label, value) = row
        .split_once('\u{3000}')
        .or_else(|| row.split_once("  "))
        .unwrap_or((row, ""));
    (label, value.trim())
}

fn system_panel(n: usize) -> (f32, f32, f32, f32) {
    let (w, h) = (280.0, SYSTEM_TOP + n as f32 * SYSTEM_ROW + 36.0);
    ((VW - w) / 2.0, (VH - h) / 2.0, w, h)
}

fn system_panel_hit(p: Vec2, n: usize) -> bool {
    let (x, y, w, h) = system_panel(n);
    p.x >= x && p.x <= x + w && p.y >= y && p.y <= y + h
}

fn system_row_hit(p: Vec2, n: usize) -> Option<usize> {
    let (x, y, w, _) = system_panel(n);
    if p.x < x || p.x > x + w {
        return None;
    }
    let i = ((p.y - y - SYSTEM_TOP + 4.0) / SYSTEM_ROW).floor();
    (i >= 0.0 && (i as usize) < n).then_some(i as usize)
}

const HELP_LINES: [&str; 11] = [
    "方向鍵／WASD：移動（按住 Shift 衝刺）",
    "滑鼠或手機點一下：走過去、調查、選選項；點地圖邊走到下一區",
    "Space／Enter／Z：調查、確定",
    "Esc／X／右鍵或右上角「選單」：選單、取消",
    "Tab 或右上角「設定」：系統選單（存檔、音效）",
    "F5／F9：存檔、讀檔（Windows 版）",
    "M：靜音",
    "Shift+F2：平滑畫面　Shift+F3：效能面板",
    "Shift+F12：存除錯快照",
    "手把：十字鍵／左類比移動，A／× 確定，B／○ 取消",
    "手把：Start／Options 系統選單，按住 X／□ 或 RT／R2 衝刺",
];

/// F5 存檔、F9 讀檔前的確認。
#[derive(Clone, Copy)]
enum Pending {
    Save,
    Load,
}

/// 存檔欄位數（issue #57）；0 號是自動存檔。
const SLOTS: usize = 10;

/// 選存檔欄位的畫面。
struct SlotPick {
    saving: bool,
    cursor: usize,
}

impl SlotPick {
    /// 列出的欄位：讀檔時第一列是自動存檔。
    fn entries(&self) -> Vec<usize> {
        if self.saving {
            (1..=SLOTS).collect()
        } else {
            (0..=SLOTS).collect()
        }
    }
}

struct App {
    /// 目前用的存檔欄位（issue #57）；1～10，0 是自動存檔。
    slot: usize,
    slot_pick: Option<SlotPick>,
    /// 上一幀所在的地圖（換地圖時自動存檔）。
    autosave_map: String,
    /// F5／F9 等待「是／否」確認中。
    pending: Option<(rpg_core::ConfirmBox, Pending)>,
    /// 上一幀所在的地圖（換地圖時清圖片快取用）。
    last_map: Option<String>,
    /// 目前語言代碼（rpg_schema::i18n::LANGUAGES）。
    lang: String,
    audio: crate::audio::Audio,
    ui: Ui,
    assets: Assets,
    engine: Option<Engine>,
    project: Option<Project>,
    screen: Screen,
    /// 標題畫面的夕陽遠景（只有在標題畫面才留著）。
    title_scene: Option<Texture2D>,
    /// 像素標題字：(標題與顏色、字級組成的鍵, 貼圖)。
    title_art: Option<(String, Texture2D)>,
    anim: Option<Anim>,
    /// 夥伴跟在主角後面：主角走過的格子（最新的在前）與移動前的樣子（補間用）。
    trail: Vec<(i32, i32)>,
    trail_prev: Vec<(i32, i32)>,
    move_cooldown: f32,
    /// 手把（issue #62）。
    gp: crate::gamepad::Gamepad,
    /// 這一幀在衝刺（按住 Shift 或手把衝刺鍵，地圖沒有禁止）。
    dashing: bool,
    /// 光影效果（issue #70，系統選單可以關）。
    lighting: bool,
    /// 目前地圖的光源（地圖 ID, 光源），換地圖或重新載入時重算。
    light_cache: std::cell::RefCell<Option<(String, Vec<Light>)>>,
    /// 補間中按下的方向，補間結束後執行（避免快速點按被吃掉）。
    queued_dir: Option<Input>,
    /// 滑鼠點擊移動的目標。
    walk: Option<WalkTarget>,
    /// 系統選單開著時的游標（存讀檔、音效、音樂、按鍵說明……）。
    system: Option<usize>,
    /// 按鍵說明開著。
    help: bool,
    /// 網頁版背景下載的圖片：下載好的放進來，每幀取走交給 assets；第二個數字是總張數。
    #[cfg(target_arch = "wasm32")]
    image_inbox: Option<(ImageInbox, usize)>,
    #[cfg(target_arch = "wasm32")]
    images_loaded: usize,
    /// 網頁版背景下載的音檔（issue #61）。
    #[cfg(target_arch = "wasm32")]
    audio_inbox: Option<ImageInbox>,
    /// 任務完成演出與開始時間。
    celebrate: Option<(rpg_core::Celebration, f32)>,
    /// 過場播放（走位、鏡頭、淡入淡出）。
    cut: CutPlay,
    /// 剛換地圖，等方向鍵全部放開才能再走。
    warp_hold: bool,
    /// 換地圖的淡入（秒）。
    fade: f32,
    banner: Vec<String>,
    pad: Pad,
    enemy_flash: f32,
    /// 每步檢查遊戲狀態有沒有壞掉。
    watcher: rpg_core::invariants::Watcher,
    /// 效能統計（F3）。
    perf: crate::perf::Perf,
    /// 環境變數 RPG_AUTOPLAY=幀數 時自動遊玩，跑完寫出效能統計後結束。
    autoplay: Option<Autoplay>,
    /// 這次執行已經回報過的違反代碼（每種只自動存一次快照）。
    violation_codes: std::collections::BTreeSet<String>,
    /// 戰鬥中跳出的數字：(文字, x, y, 經過秒數, 顏色)。
    pops: Vec<(String, f32, f32, f32, Color)>,
    player_flash: f32,
    /// 剛被打的隊員是第幾列。
    hurt_row: usize,
    /// 正在播的技能特效與開始時間；fx_seen 是看過的特效序號。
    fx: Option<(rpg_core::battle::SkillFx, f32)>,
    /// 對話逐字顯示：（哪一句、開始時間、按過確認全部顯示）。
    typing: (String, f32, bool),
    /// NPC 自主移動的補間：ID →（起點、終點、開始時間）。
    npc_tween: HashMap<String, (Vec2, Vec2, f32)>,
    fx_seen: u32,
    time: f32,
    #[cfg(not(target_arch = "wasm32"))]
    dir: Option<PathBuf>,
    #[cfg(not(target_arch = "wasm32"))]
    watch: Option<crate::watch::Watch>,
    #[cfg(not(target_arch = "wasm32"))]
    reload_at: Option<f32>,
    #[cfg(not(target_arch = "wasm32"))]
    save_path: PathBuf,
}

/// 存檔前檢查狀態，正常才用原子寫入＋備份輪替寫入。
#[cfg(not(target_arch = "wasm32"))]
fn write_save(path: &std::path::Path, e: &Engine) -> Result<(), String> {
    let bad = rpg_core::invariants::check(e);
    if !bad.is_empty() {
        for b in &bad {
            crate::log::line(&format!("狀態異常，拒絕存檔：{}：{}", b.code, b.message));
        }
        return Err("遊戲狀態異常，為了保護存檔沒有寫入（見記錄檔，可按 F12 回報）".into());
    }
    rpg_core::savefile::write(path, &e.state).map_err(|e| e.to_string())
}

fn seed() -> u64 {
    (macroquad::miniquad::date::now() * 1000.0) as u64
}

impl App {
    fn start_new(&mut self) {
        if let Some(p) = &self.project {
            crate::log::line("新遊戲");
            self.engine = Some(Engine::new(compile(p), seed()));
            self.autosave_map.clear();
            self.watcher.reset();
            self.anim = None;
            self.screen = Screen::Playing;
            if let Some(e) = &mut self.engine {
                let name = e.map().name.clone();
                e.toast(name);
            }
        }
    }

    /// 預先把常用字放進字型快取，避免第一次顯示時卡頓。
    fn warm_font_cache(&mut self) {
        if let Some(p) = self.project.take() {
            self.warm_font_cache_with(&p);
            self.project = Some(p);
        }
    }

    fn warm_font_cache_with(&mut self, _p: &Project) {
        // 只預先畫數字和標點；對話的字第一次出現時才畫（一次幾十個字，不會卡）。
        // 以前一開始就畫全部對話，字一多就把字型快取撐大四倍。
        let warm = "0123456789/：，。！？▶▼▲◀";
        self.ui.measure_raw(warm, 16.0);
    }

    /// 換語言：重建翻譯器；remember 為 true 時記到設定。
    fn set_language(&mut self, lang: &str, remember: bool) {
        self.lang = lang.to_string();
        self.ui.tr = rpg_schema::i18n::Translator::new(self.project.as_ref(), lang);
        self.ui.theme = self
            .project
            .as_ref()
            .map(|p| Theme::from_config(&p.config.ui))
            .unwrap_or_default();
        crate::log::line(&format!("語言：{lang}"));
        if remember {
            self.save_settings();
        }
    }

    /// 玩家設定（語言、音效、音樂、平滑畫面）：桌面版寫 settings.json，網頁版寫 localStorage。
    fn save_settings(&self) {
        let text = serde_json::json!({
            "language": self.lang,
            "sfx": self.audio.sfx_on,
            "music": self.audio.music_on,
            "smooth": self.assets.smooth,
            "lighting": self.lighting,
        })
        .to_string();
        #[cfg(not(target_arch = "wasm32"))]
        let _ = std::fs::write(self.save_path.with_file_name("settings.json"), text);
        #[cfg(target_arch = "wasm32")]
        crate::storage::set(WEB_SETTINGS_KEY, &text);
    }

    fn read_settings(&self) -> Option<serde_json::Value> {
        #[cfg(not(target_arch = "wasm32"))]
        let text = std::fs::read_to_string(self.save_path.with_file_name("settings.json")).ok()?;
        #[cfg(target_arch = "wasm32")]
        let text = crate::storage::get(WEB_SETTINGS_KEY)?;
        serde_json::from_str(&text).ok()
    }

    /// 套用記住的音效、音樂、平滑畫面設定。
    fn apply_saved_settings(&mut self) {
        let Some(v) = self.read_settings() else {
            return;
        };
        if let Some(b) = v.get("sfx").and_then(|b| b.as_bool()) {
            self.audio.sfx_on = b;
        }
        if let Some(b) = v.get("music").and_then(|b| b.as_bool()) {
            self.audio.music_on = b;
        }
        if let Some(b) = v.get("smooth").and_then(|b| b.as_bool()) {
            self.assets.smooth = b;
        }
        if let Some(b) = v.get("lighting").and_then(|b| b.as_bool()) {
            self.lighting = b;
        }
    }

    /// 玩家上次選的語言。
    fn saved_language(&self) -> Option<String> {
        let v = self.read_settings()?;
        let l = v.get("language")?.as_str()?;
        rpg_schema::i18n::LANGUAGES
            .iter()
            .any(|(c, _)| *c == l)
            .then(|| l.to_string())
    }

    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    /// 網頁送來的專案（issue #74、#75）：先驗證，有錯就回報、遊戲照舊；沒錯才換上。
    /// edit 保留目前位置，load 換成新專案並回到標題畫面。
    #[cfg(target_arch = "wasm32")]
    fn apply_inbox(&mut self, text: &str) {
        use serde_json::json;
        let issues = |list: &[rpg_schema::Issue]| -> serde_json::Value {
            serde_json::to_value(list).unwrap_or_default()
        };
        let inbox: crate::bridge::Inbox = match serde_json::from_str(text) {
            Ok(x) => x,
            Err(e) => {
                crate::bridge::report(&json!({
                    "kind": "result",
                    "ok": false,
                    "errors": [{"code": "parse_error", "path": "inbox", "message": format!("資料格式錯誤：{e}")}],
                }));
                return;
            }
        };
        if inbox.mode == "tool" {
            let Some(mut p) = self.project.clone() else {
                return;
            };
            let res = rpg_mcp::mem::call(&mut p, &inbox.tool, inbox.args);
            let (ok, result, changed) = match res {
                Ok((v, changed)) => (true, v, changed),
                Err(v) => (false, v, false),
            };
            let files = if changed {
                let f = p.to_files();
                self.set_project(p);
                Some(f)
            } else {
                None
            };
            crate::bridge::report(&json!({
                "kind": "tool",
                "tool": inbox.tool,
                "ok": ok,
                "result": result,
                "files": files,
            }));
            return;
        }
        if inbox.mode == "dump" {
            let files = self
                .project
                .as_ref()
                .map(|p| p.to_files())
                .unwrap_or_default();
            crate::bridge::report(&json!({"kind": "files", "files": files}));
            return;
        }
        let p = match Project::parse_files(&inbox.files) {
            Ok(p) => p,
            Err(errors) => {
                crate::bridge::report(
                    &json!({"kind": "result", "ok": false, "errors": issues(&errors), "warnings": []}),
                );
                return;
            }
        };
        let r = validate(&p);
        if !r.ok() {
            crate::bridge::report(&json!({
                "kind": "result",
                "ok": false,
                "errors": issues(&r.errors),
                "warnings": issues(&r.warnings),
            }));
            return;
        }
        let images: Vec<(String, Vec<u8>)> = inbox
            .files
            .iter()
            .filter_map(|(k, v)| {
                let name = k.strip_prefix("images/")?.strip_suffix(".png")?;
                Some((name.to_string(), rpg_schema::b64::decode(v)?))
            })
            .collect();
        let title = p.config.title.clone();
        let maps = p.maps.len();
        if inbox.mode == "load" {
            self.engine = None;
            self.screen = Screen::Title { cursor: 0 };
            self.slot = 1;
            self.autosave_map.clear();
            self.assets.set_embedded(images);
            self.audio.set_project(&p);
        } else if !images.is_empty() {
            self.assets.add_embedded(images);
        }
        self.set_project(p);
        crate::bridge::report(&json!({
            "kind": "result",
            "ok": true,
            "mode": inbox.mode,
            "title": title,
            "maps": maps,
            "warnings": issues(&r.warnings),
        }));
    }

    fn set_project(&mut self, p: Project) {
        *self.light_cache.borrow_mut() = None;
        let report = validate(&p);
        crate::log::line(&format!(
            "重新載入：{} 個錯誤、{} 個警告",
            report.errors.len(),
            report.warnings.len()
        ));
        for e in &report.errors {
            crate::log::line(&format!("  [{}] {}：{}", e.code, e.path, e.message));
        }
        if report.ok() {
            self.banner.clear();
            // 專案出現字型裡沒有的字：重建瘦身字型
            let need = needed_chars(Some(&p), &[]);
            if !need.is_subset(&self.ui.font_chars) {
                let mut all = need;
                all.extend(self.ui.font_chars.iter().copied());
                let (glyphs, chars) = build_font(&all);
                self.ui.glyphs = glyphs;
                self.ui.font_chars = chars;
                crate::log::line(&format!("字型重建：保留 {} 個字", self.ui.font_chars.len()));
                self.warm_font_cache_with(&p);
            }
            self.assets.set_characters(&p.config.characters);
            self.assets.set_generated(&p.config);
            self.assets.set_tile_size(p.config.tile_size());
            if let Some(e) = &mut self.engine {
                e.reload(compile(&p));
                e.toast("已套用變更");
            }
            self.project = Some(p);
            let lang = self.lang.clone();
            self.set_language(&lang, false);
        } else {
            self.banner = issues_to_lines(&report.errors);
        }
    }

    /// 讀專案的音檔（issue #61）：專案的 assets/audio，或匯出遊戲旁邊的 audio 資料夾。
    #[cfg(not(target_arch = "wasm32"))]
    fn load_audio_files(&mut self) {
        let mut dirs: Vec<PathBuf> = Vec::new();
        match self.dir.as_ref().and_then(|d| d.parent()) {
            Some(root) => dirs.push(root.join("assets").join("audio")),
            None => {
                if let Some(d) = std::env::current_exe()
                    .ok()
                    .and_then(|x| x.parent().map(PathBuf::from))
                {
                    dirs.push(d.join("audio"));
                }
                dirs.push(PathBuf::from("audio"));
            }
        }
        let mut files = std::collections::HashMap::new();
        for d in dirs {
            let Ok(rd) = std::fs::read_dir(&d) else {
                continue;
            };
            for e in rd.flatten() {
                let path = e.path();
                let ext = path
                    .extension()
                    .and_then(|x| x.to_str())
                    .map(|x| x.to_ascii_lowercase())
                    .unwrap_or_default();
                if !rpg_schema::assets::AUDIO_EXTS.contains(&ext.as_str()) {
                    continue;
                }
                if let (Some(stem), Ok(bytes)) = (
                    path.file_stem().and_then(|s| s.to_str()),
                    std::fs::read(&path),
                ) {
                    files.entry(stem.to_string()).or_insert(bytes);
                }
            }
        }
        self.audio.set_files(files);
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn reload_from_disk(&mut self) {
        self.load_audio_files();
        let Some(dir) = self.dir.clone() else {
            return;
        };
        match Project::load_dir(&dir) {
            Ok(p) => self.set_project(p),
            Err(errors) => {
                for e in &errors {
                    crate::log::line(&format!("讀取失敗 [{}] {}：{}", e.code, e.path, e.message));
                }
                self.banner = issues_to_lines(&errors);
            }
        }
    }

    /// 有沒有任何一格存檔（標題畫面的「繼續遊戲」）。
    fn save_exists(&self) -> bool {
        (0..=SLOTS).any(|s| self.slot_exists(s))
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn slot_path(&self, slot: usize) -> PathBuf {
        let name = match slot {
            0 => "save_auto.json".to_string(),
            n => format!("save_{n}.json"),
        };
        self.save_path.with_file_name(name)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn slot_exists(&self, slot: usize) -> bool {
        self.slot_path(slot).is_file()
    }
    #[cfg(target_arch = "wasm32")]
    fn slot_exists(&self, slot: usize) -> bool {
        crate::storage::get(&self.web_key(slot)).is_some()
    }

    /// 某一格存檔的內容（顯示地點、等級、時間用）。
    fn slot_meta(&self, slot: usize) -> Option<rpg_core::SaveState> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            rpg_core::savefile::read(&self.slot_path(slot))
                .ok()
                .map(|r| r.0)
        }
        #[cfg(target_arch = "wasm32")]
        {
            crate::storage::get(&self.web_key(slot))
                .and_then(|t| rpg_core::savefile::decode(&t).ok())
        }
    }

    /// 網頁版存檔的 localStorage 鍵：依專案標題分開，不同遊戲不會互蓋；1 號沿用舊的鍵。
    #[cfg(target_arch = "wasm32")]
    fn web_key(&self, slot: usize) -> String {
        let title = self
            .project
            .as_ref()
            .map(|p| p.config.title.clone())
            .unwrap_or_default();
        match slot {
            1 => format!("ai-rpg-engine:save:{title}"),
            0 => format!("ai-rpg-engine:save:{title}:auto"),
            n => format!("ai-rpg-engine:save:{title}:{n}"),
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn web_save_key(&self) -> String {
        self.web_key(self.slot)
    }

    /// 換地圖時自動存到自動存檔欄位（project.json 的 autosave 設成 false 就關掉）。
    fn autosave_on_map_change(&mut self) {
        let Some(e) = &self.engine else {
            return;
        };
        let map = e.state.map.clone();
        if map == self.autosave_map {
            return;
        }
        let first = self.autosave_map.is_empty();
        self.autosave_map = map;
        let enabled = e.game.project.config.autosave != Some(false);
        if first || !enabled || !matches!(e.mode, Mode::Explore) {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let path = self.slot_path(0);
            if let Err(err) = write_save(&path, e) {
                crate::log::line(&format!("自動存檔失敗：{err}"));
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            if rpg_core::invariants::check(e).is_empty() {
                crate::storage::set(&self.web_key(0), &rpg_core::savefile::encode(&e.state));
            }
        }
    }

    /// 打開選存檔欄位的畫面。
    fn open_slots(&mut self, saving: bool) {
        let pick = SlotPick { saving, cursor: 0 };
        let entries = pick.entries();
        let cursor = if saving {
            entries
                .iter()
                .position(|&s| s == self.slot.max(1))
                .unwrap_or(0)
        } else {
            // 讀檔：游標放在最新的存檔
            entries
                .iter()
                .enumerate()
                .filter_map(|(i, &s)| self.slot_meta(s).map(|m| (i, m.play_seconds)))
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .map(|x| x.0)
                .unwrap_or(0)
        };
        self.slot_pick = Some(SlotPick { saving, cursor });
    }

    /// 選了某一格：存檔時已有存檔先確認、讀檔時遊戲中先確認。
    fn pick_slot(&mut self, slot: usize, saving: bool) {
        self.slot_pick = None;
        if saving {
            self.slot = slot;
            if self.slot_exists(slot) {
                self.pending = Some((
                    rpg_core::ConfirmBox::new(format!("要覆蓋存檔 {slot} 嗎？")),
                    Pending::Save,
                ));
            } else {
                self.save();
            }
        } else {
            if !self.slot_exists(slot) {
                if let Some(e) = &mut self.engine {
                    e.toast("這一格沒有存檔");
                } else {
                    self.banner = vec!["這一格沒有存檔".into()];
                }
                return;
            }
            self.slot = slot;
            if self.engine.is_some() && matches!(self.screen, Screen::Playing) {
                self.pending = Some((
                    rpg_core::ConfirmBox::new("要讀取存檔嗎？還沒存檔的進度會不見。".into()),
                    Pending::Load,
                ));
            } else {
                self.load();
            }
        }
    }

    /// 標題畫面的「繼續遊戲」：只有一格存檔就直接讀，否則選欄位。
    fn continue_game(&mut self) {
        let have: Vec<usize> = (0..=SLOTS).filter(|&s| self.slot_exists(s)).collect();
        if let [only] = have[..] {
            self.slot = only;
            if !self.load() {
                self.start_new();
            }
        } else {
            self.open_slots(false);
        }
    }

    /// 選存檔欄位畫面的按鍵與點擊；有處理回傳 true。
    fn slot_input(&mut self, pressed: &[Input], click: Option<Vec2>) -> bool {
        let Some(pick) = &mut self.slot_pick else {
            return false;
        };
        let entries = pick.entries();
        let n = entries.len();
        let mut chosen = None;
        for inp in pressed {
            match inp {
                Input::Up => pick.cursor = (pick.cursor + n - 1) % n,
                Input::Down => pick.cursor = (pick.cursor + 1) % n,
                Input::Confirm => chosen = Some(entries[pick.cursor]),
                Input::Cancel => {
                    self.slot_pick = None;
                    return true;
                }
                _ => {}
            }
        }
        if let Some(p) = click {
            let (x, y0, w, row) = slot_layout(n);
            let panel = (x - 12.0, y0 - 34.0, w + 24.0, row * n as f32 + 46.0);
            // 點「取消」或框外：關掉
            if in_rect(p, slot_cancel_button(n)) || !in_rect(p, panel) {
                self.slot_pick = None;
                return true;
            }
            if p.x >= x && p.x < x + w && p.y >= y0 {
                let i = ((p.y - y0) / row) as usize;
                if i < n {
                    pick.cursor = i;
                    chosen = Some(entries[i]);
                }
            }
        }
        let saving = pick.saving;
        if let Some(s) = chosen {
            self.pick_slot(s, saving);
        }
        true
    }

    fn draw_slots(&self) {
        let Some(pick) = &self.slot_pick else {
            return;
        };
        let entries = pick.entries();
        let (x, y0, w, row) = slot_layout(entries.len());
        let u = &self.ui;
        u.rect(0.0, 0.0, VW, VH, Color::new(0.0, 0.0, 0.0, 0.55));
        u.frame(
            x - 12.0,
            y0 - 34.0,
            w + 24.0,
            row * entries.len() as f32 + 46.0,
        );
        let title = if pick.saving {
            "選擇要存檔的欄位"
        } else {
            "選擇要讀取的存檔"
        };
        u.text(title, x, y0 - 26.0, 14.0, GOLD);
        draw_button(u, slot_cancel_button(entries.len()), "取消");
        let maps = self.project.as_ref().map(|p| &p.maps);
        for (i, &s) in entries.iter().enumerate() {
            let y = y0 + i as f32 * row;
            let sel = i == pick.cursor;
            if sel {
                u.select(x - 4.0, y - 2.0, w + 8.0, row - 1.0);
                u.cursor(x, y + 1.0, 12.0);
            }
            let label = if s == 0 {
                "自動存檔".to_string()
            } else {
                format!("存檔 {s}")
            };
            let col = if sel { GOLD } else { INK };
            u.text(&label, x + 16.0, y, 13.0, col);
            let meta = match self.slot_meta(s) {
                Some(m) => {
                    let place = maps
                        .and_then(|ms| ms.get(&m.map))
                        .and_then(|d| d.name.clone())
                        .unwrap_or(m.map.clone());
                    let place = u.tr.t(&place);
                    let secs = m.play_seconds as u64;
                    format!(
                        "{}　Lv {}　{:02}:{:02}:{:02}",
                        place,
                        m.player.level,
                        secs / 3600,
                        secs / 60 % 60,
                        secs % 60
                    )
                }
                None => "（空）".into(),
            };
            let meta = if meta == "（空）" {
                u.tr.t(&meta)
            } else {
                meta
            };
            u.text_raw(&meta, x + 110.0, y, 13.0, if sel { INK } else { DIM });
        }
    }

    /// 網頁版存檔：先檢查狀態，舊的存檔留一份備份（.bak1）。
    #[cfg(target_arch = "wasm32")]
    fn web_write_save(&self, e: &Engine) -> Result<(), String> {
        let bad = rpg_core::invariants::check(e);
        if !bad.is_empty() {
            for b in &bad {
                crate::log::line(&format!("狀態異常，拒絕存檔：{}：{}", b.code, b.message));
            }
            return Err("遊戲狀態異常，為了保護存檔沒有寫入（可按 F12 回報）".into());
        }
        let key = self.web_save_key();
        if let Some(old) = crate::storage::get(&key) {
            crate::storage::set(&format!("{key}.bak1"), &old);
        }
        crate::storage::set(&key, &rpg_core::savefile::encode(&e.state));
        // 寫完讀回來確認（瀏覽器空間滿或被封鎖時 setItem 會失敗）
        match crate::storage::get(&key) {
            Some(t) if rpg_core::savefile::decode(&t).is_ok() => Ok(()),
            _ => Err("瀏覽器不讓網頁存資料（可能是無痕模式或空間不足）".into()),
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn save(&mut self) {
        let Some(e) = &self.engine else {
            return;
        };
        if !matches!(e.mode, Mode::Explore) {
            if let Some(e) = &mut self.engine {
                e.toast("現在不能存檔");
            }
            return;
        }
        let r = self.web_write_save(e);
        if let Some(e) = &mut self.engine {
            match r {
                Ok(_) => e.toast("已存檔（存在這個瀏覽器，F9 讀檔）"),
                Err(err) => e.toast(format!("存檔失敗：{err}")),
            }
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn load(&mut self) -> bool {
        let Some(p) = &self.project else {
            return false;
        };
        let key = self.web_save_key();
        let mut used_backup = false;
        let state = match crate::storage::get(&key).map(|t| rpg_core::savefile::decode(&t)) {
            Some(Ok(s)) => Some(s),
            _ => {
                used_backup = true;
                crate::storage::get(&format!("{key}.bak1"))
                    .and_then(|t| rpg_core::savefile::decode(&t).ok())
            }
        };
        let Some(s) = state else {
            self.banner = vec!["找不到存檔".into()];
            return false;
        };
        let mut e = Engine::from_save(compile(p), s, seed());
        let fixes = rpg_core::savefile::repair(&mut e);
        e.toast(if used_backup {
            "最新存檔壞了，已讀取備份"
        } else if !fixes.is_empty() {
            "已讀取存檔（自動修正了一些地方）"
        } else {
            "已讀取存檔"
        });
        self.engine = Some(e);
        self.watcher.reset();
        self.anim = None;
        self.autosave_map.clear();
        self.screen = Screen::Playing;
        true
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn save(&mut self) {
        let Some(e) = &mut self.engine else {
            return;
        };
        if !matches!(e.mode, Mode::Explore) {
            e.toast("現在不能存檔");
            return;
        }
        let path = self.slot_path(self.slot);
        let slot = self.slot;
        let Some(e) = &mut self.engine else {
            return;
        };
        match write_save(&path, e) {
            Ok(_) => e.toast(format!("已存到存檔 {slot}")),
            Err(err) => e.toast(format!("存檔失敗：{err}")),
        }
    }

    /// F12：把目前的遊戲狀態、最近的輸入、專案資料和記錄檔寫成一個除錯快照。
    #[cfg(not(target_arch = "wasm32"))]
    fn debug_snapshot(&mut self) {
        let (Some(e), Some(p)) = (&mut self.engine, &self.project) else {
            return;
        };
        let now = macroquad::miniquad::date::now() as u64;
        let mut report = rpg_core::debug::make_report(
            e,
            rpg_schema::bundle(p),
            crate::log::tail(),
            env!("CARGO_PKG_VERSION"),
            now,
        );
        report.perf = serde_json::to_value(self.perf.summary()).ok();
        let name = format!("debug_report_{now}.json");
        let mut dirs: Vec<PathBuf> = Vec::new();
        if let Some(d) = std::env::current_exe()
            .ok()
            .and_then(|x| x.parent().map(PathBuf::from))
        {
            dirs.push(d);
        }
        dirs.push(std::env::temp_dir());
        let text = serde_json::to_string_pretty(&report).unwrap_or_default();
        for d in dirs {
            let path = d.join(&name);
            if std::fs::write(&path, &text).is_ok() {
                crate::log::line(&format!(
                    "除錯快照：{}（{} 個輸入，可重播：{}）",
                    path.display(),
                    report.inputs.len(),
                    report.replayable
                ));
                e.toast(format!("已存除錯快照：{name}"));
                return;
            }
        }
        e.toast("除錯快照寫入失敗");
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn load(&mut self) -> bool {
        let Some(p) = &self.project else {
            return false;
        };
        match rpg_core::savefile::read(&self.slot_path(self.slot)) {
            Ok((s, from, errors)) => {
                for err in &errors {
                    crate::log::line(&format!("存檔讀取失敗，改用備份：{err}"));
                }
                let mut e = Engine::from_save(compile(p), s, seed());
                let fixes = rpg_core::savefile::repair(&mut e);
                for f in &fixes {
                    crate::log::line(&format!("讀檔修正：{f}"));
                }
                if !errors.is_empty() {
                    e.toast(format!(
                        "最新存檔壞了，已讀取備份 {}",
                        from.file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default()
                    ));
                } else if !fixes.is_empty() {
                    e.toast(format!(
                        "已讀取存檔（自動修正 {} 處，見記錄檔）",
                        fixes.len()
                    ));
                } else {
                    e.toast("已讀取存檔");
                }
                self.engine = Some(e);
                self.watcher.reset();
                self.anim = None;
                self.autosave_map.clear();
                self.screen = Screen::Playing;
                true
            }
            Err(errors) => {
                for err in &errors {
                    crate::log::line(&format!("讀檔失敗：{err}"));
                }
                self.banner = errors;
                false
            }
        }
    }

    fn update(&mut self) {
        #[cfg(target_arch = "wasm32")]
        self.receive_images();
        #[cfg(target_arch = "wasm32")]
        if let Some(inbox) = &self.audio_inbox {
            let got: Vec<_> = inbox
                .lock()
                .map(|mut v| v.drain(..).collect())
                .unwrap_or_default();
            for (name, bytes) in got {
                self.audio.add_file(name, bytes);
            }
        }
        let dt = get_frame_time().min(0.1);
        self.time += dt;
        self.ui.time = self.time;
        SIDE_VIEW.with(|c| {
            c.set(self.engine.as_ref().is_some_and(|e| {
                e.game.project.config.battle_view == Some(rpg_schema::model::BattleView::Side)
            }))
        });
        self.pad.update();
        self.enemy_flash = (self.enemy_flash - dt).max(0.0);
        self.player_flash = (self.player_flash - dt).max(0.0);
        for p in &mut self.pops {
            p.3 += dt;
        }
        self.pops.retain(|p| p.3 < 1.0);
        self.move_cooldown = (self.move_cooldown - dt).max(0.0);
        self.fade = (self.fade - dt).max(0.0);

        #[cfg(not(target_arch = "wasm32"))]
        {
            if let Some(w) = &self.watch {
                let (any, png) = w.poll();
                if png {
                    self.assets.clear();
                }
                if any {
                    self.reload_at = Some(self.time + 0.2);
                }
            }
            if self.reload_at.is_some_and(|t| self.time >= t) {
                self.reload_at = None;
                self.reload_from_disk();
            }
            if shift_down() && is_key_pressed(KeyCode::F12) {
                self.debug_snapshot();
            }
            // 桌面版保留 F5／F9（網頁版在瀏覽器裡是重新整理，改從系統選單存讀檔）
            if is_key_pressed(KeyCode::F5) && self.pending.is_none() {
                self.ask_save();
            }
            if is_key_pressed(KeyCode::F9) && self.pending.is_none() {
                self.ask_load();
            }
        }
        // 網頁遊樂場改了檔案、或拖進另一個專案（issue #74、#75）
        #[cfg(target_arch = "wasm32")]
        if let Some(text) = crate::bridge::take() {
            self.apply_inbox(&text);
        }

        // 開發用熱鍵要按住 Shift，避免誤按
        if shift_down() && is_key_pressed(KeyCode::F3) {
            self.perf.show = !self.perf.show;
        }
        if shift_down() && is_key_pressed(KeyCode::F2) {
            self.toggle_smooth();
        }
        self.gp.poll();
        self.dashing = (key_down(&[KeyCode::LeftShift, KeyCode::RightShift]) || self.gp.dash())
            && self.engine.as_ref().is_some_and(|e| {
                matches!(e.mode, Mode::Explore)
                    && !self
                        .project
                        .as_ref()
                        .and_then(|p| p.maps.get(&e.state.map))
                        .is_some_and(|m| m.no_dash)
            });
        if (is_key_pressed(KeyCode::Tab) || self.gp.menu_pressed())
            && matches!(self.screen, Screen::Playing)
            && self.pending.is_none()
        {
            self.system = if self.system.is_some() { None } else { Some(0) };
            self.help = false;
        }

        let mut pressed: Vec<Input> = (0..6)
            .filter(|i| key_pressed(KEYS[*i]) || self.gp.pressed(*i))
            .map(|i| PAD_INPUTS[i])
            .collect();
        // 輸入名字（issue #59）：鍵盤直接打字，只留方向鍵、Enter、Esc 當指令
        let typed: Vec<char> = std::iter::from_fn(get_char_pressed).collect();
        if let Some(e) = self.engine.as_mut() {
            if matches!(e.mode, Mode::NameInput(_)) {
                pressed = [
                    (KeyCode::Up, Input::Up),
                    (KeyCode::Down, Input::Down),
                    (KeyCode::Left, Input::Left),
                    (KeyCode::Right, Input::Right),
                    (KeyCode::Enter, Input::Confirm),
                    (KeyCode::KpEnter, Input::Confirm),
                    (KeyCode::Escape, Input::Cancel),
                ]
                .iter()
                .filter(|(k, _)| is_key_pressed(*k))
                .map(|(_, i)| *i)
                .collect();
                for c in typed {
                    if !c.is_control() {
                        e.name_input_type(c);
                    }
                }
                if is_key_pressed(KeyCode::Backspace) {
                    e.name_input_backspace();
                }
            }
        }
        // 自動遊玩（效能與長時間測試用）：用固定種子產生輸入
        let mut auto_held: Option<usize> = None;
        if let Some(a) = &mut self.autoplay {
            let (p, h) = a.next(matches!(self.screen, Screen::Title { .. }));
            pressed = p;
            auto_held = h;
        }

        // 滑鼠或觸控點擊（避開觸控按鍵）：換成地圖座標
        let click = if is_mouse_button_pressed(MouseButton::Left) && self.autoplay.is_none() {
            let p = self.ui.to_logical(mouse_position().into());
            let inside = p.x >= 0.0 && p.y >= 0.0 && p.x < VW && p.y < VH;
            inside.then_some(p)
        } else {
            None
        };

        // 右上角「設定」按鈕
        if let Some(p) = click {
            if matches!(self.screen, Screen::Playing)
                && self.pending.is_none()
                && self.system.is_none()
                && self.slot_pick.is_none()
                && in_rect(p, settings_button(self.engine.as_ref().map(|e| &e.mode)))
            {
                self.system = Some(0);
                self.help = false;
                return;
            }
        }

        // 任務完成演出：半秒後按任意鍵或點一下關閉
        if let Some((_, t0)) = &self.celebrate {
            if self.time - t0 > 0.5 && (!pressed.is_empty() || click.is_some()) {
                self.celebrate = None;
            }
            return;
        }

        // 過場：播放畫面事件，按任意鍵或點一下就快轉
        self.cut.fx.tick(dt);
        if let Some(e) = self.engine.as_mut() {
            self.cut.pull(e);
        }
        if let Some(e) = &self.engine {
            if !self.cut.playing() {
                self.cut.fx.sync(e);
            }
        }
        if let Some(e) = &self.engine {
            let player = vec2(e.state.x as f32, e.state.y as f32);
            let skip = self.cut.playing() && (!pressed.is_empty() || click.is_some());
            let was = self.cut.playing();
            self.cut.advance(dt, e, player, skip);
            if was {
                self.walk = None;
                return;
            }
        }

        // 系統選單與按鍵說明：吃掉這一幀的按鍵
        if self.help {
            if pressed.contains(&Input::Confirm)
                || pressed.contains(&Input::Cancel)
                || click.is_some()
            {
                self.help = false;
            }
            return;
        }
        if self.pending.is_none() {
            if let Some(mut cur) = self.system {
                let items = system_items();
                let n = items.len();
                let mut act = None;
                for inp in &pressed {
                    match inp {
                        Input::Up => cur = (cur + n - 1) % n,
                        Input::Down => cur = (cur + 1) % n,
                        Input::Confirm | Input::Left | Input::Right => act = Some(cur),
                        Input::Cancel => {
                            self.system = None;
                            return;
                        }
                    }
                }
                if let Some(p) = click {
                    match system_row_hit(p, n) {
                        Some(i) => {
                            cur = i;
                            act = Some(i);
                        }
                        None if !system_panel_hit(p, n) => {
                            self.system = None;
                            return;
                        }
                        None => {}
                    }
                }
                self.system = Some(cur);
                if let Some(i) = act {
                    self.system_activate(items[i]);
                }
                return;
            }
        }

        // 選存檔欄位：吃掉這一幀的按鍵
        if self.pending.is_none() && self.slot_input(&pressed, click) {
            return;
        }
        // F5／F9 的確認框：吃掉這一幀的按鍵
        let pending_clicks = match (&self.pending, click) {
            (Some((c, _)), Some(p)) => confirm_click(&self.ui, c, p),
            _ => Vec::new(),
        };
        if let Some((c, act)) = &mut self.pending {
            let mut result = None;
            for inp in pressed.iter().chain(&pending_clicks) {
                match inp {
                    Input::Confirm => result = Some(c.cursor == 0),
                    Input::Cancel => result = Some(false),
                    _ => c.cursor = 1 - c.cursor,
                }
                if result.is_some() {
                    break;
                }
            }
            if let Some(yes) = result {
                let act = *act;
                self.pending = None;
                if yes {
                    match act {
                        Pending::Save => self.save(),
                        Pending::Load => {
                            self.load();
                        }
                    }
                }
            }
            return;
        }

        // 遊戲結束：讀取存檔／回到標題
        let n_over = if self.save_exists() { 2 } else { 1 };
        if let Screen::GameOver { cursor } = &mut self.screen {
            let n = n_over;
            let mut choose = None;
            for inp in &pressed {
                match inp {
                    Input::Up => *cursor = (*cursor + n - 1) % n,
                    Input::Down => *cursor = (*cursor + 1) % n,
                    Input::Confirm => choose = Some(*cursor),
                    _ => {}
                }
            }
            if let Some(p) = click {
                for i in 0..n {
                    let y = 220.0 + i as f32 * 30.0;
                    if (p.x - VW / 2.0).abs() < 140.0 && p.y >= y - 4.0 && p.y < y + 26.0 {
                        choose = Some(i);
                    }
                }
            }
            match choose {
                Some(0) if n == 2 => self.open_slots(false),
                Some(_) => self.back_to_title(),
                None => {}
            }
            return;
        }
        // 結局名單：播完或按取消回標題；按住確定加速
        if let Screen::Ending { lines, t } = &mut self.screen {
            let fast = key_down(&[KeyCode::Enter, KeyCode::Space])
                || is_mouse_button_down(MouseButton::Left);
            *t += dt * if fast { 4.0 } else { 1.0 };
            let total = (VH + lines.len() as f32 * CREDIT_ROW + 40.0) / CREDIT_SPEED;
            if *t > total + 2.0 || pressed.contains(&Input::Cancel) {
                self.back_to_title();
            }
            return;
        }
        // 選項：新遊戲、（繼續遊戲）、語言
        let n = if self.save_exists() { 3 } else { 2 };
        if let Screen::Title { cursor } = &mut self.screen {
            let mut choose = None;
            let mut lang_step = 0i32;
            for inp in &pressed {
                match inp {
                    Input::Up => *cursor = (*cursor + n - 1) % n,
                    Input::Down => *cursor = (*cursor + 1) % n,
                    Input::Left if *cursor == n - 1 => lang_step -= 1,
                    Input::Right if *cursor == n - 1 => lang_step += 1,
                    Input::Confirm if *cursor == n - 1 => lang_step += 1,
                    Input::Confirm => choose = Some(*cursor),
                    _ => {}
                }
            }
            // 滑鼠或手機點選項
            if let Some(i) = click.and_then(|p| (0..n).find(|&i| in_rect(p, title_button(i)))) {
                *cursor = i;
                if i == n - 1 {
                    lang_step += 1;
                } else {
                    choose = Some(i);
                }
            }
            if lang_step != 0 {
                let langs = rpg_schema::i18n::LANGUAGES;
                let i = langs.iter().position(|(c, _)| *c == self.lang).unwrap_or(0) as i32;
                let next = (i + lang_step).rem_euclid(langs.len() as i32) as usize;
                self.set_language(langs[next].0, true);
            }
            match choose {
                Some(0) => self.start_new(),
                Some(1) => self.continue_game(),
                _ => {}
            }
            return;
        }

        // 移動補間
        if let Some(a) = &mut self.anim {
            a.t += dt / step_seconds(self.dashing);
            if a.t >= 1.0 {
                self.anim = None;
            }
        }

        let cam = self.engine.as_ref().map(|e| self.camera(e));
        let ui_clicks = match (click, &self.engine) {
            (Some(p), Some(e)) => self.mode_click(e, p),
            _ => Vec::new(),
        };

        let Some(e) = &mut self.engine else {
            return;
        };
        e.tick(dt);
        for st in std::mem::take(&mut e.npc_steps) {
            let f = vec2(st.from.0 as f32, st.from.1 as f32);
            let t = vec2(st.to.0 as f32, st.to.1 as f32);
            self.npc_tween.insert(st.id, (f, t, self.time));
        }
        self.npc_tween
            .retain(|_, v| self.time - v.2 < MOVE_SECONDS * 2.0);
        let exploring = matches!(e.mode, Mode::Explore);
        let mut inputs = pressed.clone();
        let any_dir_held = (0..4).any(|i| key_down(KEYS[i]) || self.gp.held(i));
        // 按了任何鍵就取消點擊移動
        if !inputs.is_empty() || any_dir_held || !exploring {
            self.walk = None;
        }
        if let (Some(p), Some(cam)) = (click, cam) {
            match &e.mode {
                // 右上角「選單」按鈕：打開 Esc 選單
                Mode::Explore if in_rect(p, MENU_BUTTON) => inputs.push(Input::Cancel),
                Mode::Explore => {
                    let tx = ((p.x + cam.x) / T).floor() as i32;
                    let ty = ((p.y + cam.y) / T).floor() as i32;
                    self.walk = WalkTarget::plan(e, tx, ty);
                }
                // 戰鬥訊息：點一下換下一句
                Mode::Battle(b) if b.phase == BattlePhase::Message => inputs.push(Input::Confirm),
                // 戰鬥選單、目標與戰術戰場的格子：換成移動游標再確定的按鍵
                Mode::Battle(b) => {
                    if let Some(c) = battle_hit(e, b, p) {
                        inputs.extend(rpg_core::battle::click_inputs(e, c));
                    }
                }
                // 對話、訊息、商店、選單、輸入畫面
                _ => inputs.extend(ui_clicks),
            }
        }
        // 按右鍵：返回（等同 Esc；走路時打開選單）
        if is_mouse_button_pressed(MouseButton::Right) && self.autoplay.is_none() {
            inputs.push(Input::Cancel);
        }
        if self.warp_hold && !any_dir_held {
            self.warp_hold = false;
        }
        if exploring && self.warp_hold {
            // 剛穿過門：方向鍵放開前不移動，避免一落地就踩回對面的門
            inputs.retain(|i| i.facing().is_none());
            self.queued_dir = None;
        } else if exploring {
            if let Some(d) = inputs.iter().copied().find(|i| i.facing().is_some()) {
                self.queued_dir = Some(d);
            }
            inputs.retain(|i| i.facing().is_none());
            if self.anim.is_none() {
                let held =
                    auto_held.or_else(|| (0..4).find(|i| key_down(KEYS[*i]) || self.gp.held(*i)));
                let dir = match (self.queued_dir.take(), held) {
                    (Some(d), _) => Some(d),
                    (None, Some(i)) if self.move_cooldown <= 0.0 => Some(PAD_INPUTS[i]),
                    _ => None,
                };
                if let Some(d) = dir {
                    inputs.insert(0, d);
                } else if let Some(w) = &self.walk {
                    // 點擊移動：每次走一格（每步重新找路，NPC 走動也不會卡住）
                    match w.step(e) {
                        Some((steps, last)) => {
                            if last {
                                self.walk = None;
                            }
                            inputs.extend(steps);
                        }
                        None => self.walk = None,
                    }
                }
            }
        } else {
            self.queued_dir = None;
        }
        let mut new_violation = false;
        if !inputs.is_empty() && std::env::var("RPG_DEBUG").is_ok() {
            eprintln!(
                "inputs {:?} map {} pos {:?} anim {}",
                inputs,
                e.state.map,
                (e.state.x, e.state.y),
                self.anim.is_some()
            );
        }
        // 對話逐字顯示中：確認或取消先把整句顯示出來，不換下一句
        if let Mode::Dialogue(v) = &e.mode {
            let key = format!("{}#{}", v.dialogue, v.line);
            if key != self.typing.0 {
                self.typing = (key, self.time, false);
            }
            let text = e.dialogue_line().map(|(_, t)| t).unwrap_or_default();
            let units = rich_units(&self.ui.tr.t(&text));
            let done = revealed(
                &units,
                self.time - self.typing.1,
                self.typing.2,
                self.ui.theme.text_cps,
            ) >= units.len();
            if !done
                && inputs
                    .iter()
                    .any(|i| matches!(i, Input::Confirm | Input::Cancel))
            {
                self.typing.2 = true;
                inputs.retain(|i| !matches!(i, Input::Confirm | Input::Cancel));
            }
        } else {
            self.typing.0.clear();
        }
        for inp in inputs {
            let party_hp: Vec<i64> = (0..e.member_count()).map(|i| e.member(i).hp).collect();
            let before_flash = match &e.mode {
                Mode::Battle(b) => (
                    b.enemies.iter().map(|f| f.hp).collect::<Vec<i64>>(),
                    party_hp,
                ),
                _ => (Vec::new(), party_hp),
            };
            let pos_before = (e.state.x, e.state.y);
            let was_battle = matches!(e.mode, Mode::Battle(_));
            let toasts_before = e.toasts.len();
            e.press(inp);
            for bad in self.watcher.after_press(e) {
                if self.violation_codes.insert(bad.code.to_string()) {
                    crate::log::line(&format!("不變量違反 {}：{}", bad.code, bad.message));
                    new_violation = true;
                }
            }
            let is_battle = matches!(e.mode, Mode::Battle(_));
            if was_battle != is_battle {
                crate::log::line(&format!(
                    "{}（HP {}/{}，地圖 {}）",
                    if is_battle {
                        "進入戰鬥"
                    } else {
                        "戰鬥結束"
                    },
                    e.state.player.hp,
                    e.state.player.max_hp,
                    e.state.map
                ));
            }
            if e.toasts.len() > toasts_before {
                if let Some(t) = e.toasts.last() {
                    crate::log::line(&format!("提示：{}", t.text));
                }
            }
            if let Mode::Battle(b) = &e.mode {
                if b.fx_seq != self.fx_seen {
                    self.fx_seen = b.fx_seq;
                    if let Some(f) = &b.fx {
                        self.fx = Some((f.clone(), self.time));
                    }
                }
                // 自訂特效的音效（issue #66）
                if let Some(snd) =
                    b.fx.as_ref()
                        .filter(|_| self.fx.as_ref().is_some_and(|x| x.1 == self.time))
                        .and_then(|f| e.game.project.config.effects.get(&f.style))
                        .and_then(|s| s.sound.clone())
                {
                    e.sounds.push(snd);
                }
            } else {
                self.fx_seen = 0;
            }
            if let Mode::Battle(b) = &e.mode {
                let nf = b.enemies.len();
                for (k, f) in b.enemies.iter().enumerate() {
                    let hp0 = before_flash.0.get(k).copied().unwrap_or(f.hp);
                    if f.hp < hp0 {
                        self.enemy_flash = 0.35;
                        let (cx, size) = foe_slot(nf, k);
                        let (px, py) = match &b.grid {
                            Some(g) => {
                                let (x, y, c) = field_cell(g, g.foes[k]);
                                (x + c * 0.6, y)
                            }
                            None => (cx + 30.0, 212.0 - size * 0.8),
                        };
                        self.pops.push((
                            format!("{}", hp0 - f.hp),
                            px,
                            py,
                            0.0,
                            Color::new(1.0, 0.95, 0.6, 1.0),
                        ));
                    }
                }
                // 每位隊員一列：受傷往上飄紅字並震動那一列，回復飄綠字
                for (i, &hp0) in before_flash.1.iter().enumerate() {
                    if i >= e.member_count() {
                        break;
                    }
                    let hp = e.member(i).hp;
                    let y = PARTY_Y + 4.0 + i as f32 * PARTY_ROW;
                    if hp < hp0 {
                        self.player_flash = 0.35;
                        self.hurt_row = i;
                        self.pops.push((
                            format!("{}", hp0 - hp),
                            250.0,
                            y,
                            0.0,
                            Color::new(1.0, 0.45, 0.45, 1.0),
                        ));
                    } else if hp > hp0 {
                        self.pops
                            .push((format!("+{}", hp - hp0), 250.0, y, 0.0, GREEN));
                    }
                }
            }
            if let Some(m) = e.last_move.take() {
                if m.seamless {
                    // 走出邊緣進到相鄰地圖：短暫淡入，方向鍵按著可以繼續走
                    self.anim = None;
                    self.trail.clear();
                    self.trail_prev.clear();
                    self.fade = 0.2;
                    // 沒有補間動畫，用冷卻維持一步的節奏，免得按住方向鍵一落地就多走一格
                    self.move_cooldown = step_seconds(self.dashing);
                    crate::log::line(&format!(
                        "走到相鄰地圖：{} ({}, {})",
                        e.state.map, e.state.x, e.state.y
                    ));
                    break;
                } else if !m.warped {
                    self.anim = Some(Anim {
                        from: vec2(m.from.0 as f32, m.from.1 as f32),
                        to: vec2(m.to.0 as f32, m.to.1 as f32),
                        t: 0.0,
                    });
                    self.trail_prev = self.trail.clone();
                    self.trail.insert(0, m.from);
                    self.trail.truncate(e.state.party.len());
                } else {
                    self.anim = None;
                    self.trail.clear();
                    self.trail_prev.clear();
                    self.warp_hold = true;
                    self.queued_dir = None;
                    self.fade = 0.35;
                    crate::log::line(&format!(
                        "換地圖：{} ({}, {})",
                        e.state.map, e.state.x, e.state.y
                    ));
                    break;
                }
            } else if inp.facing().is_some()
                && matches!(e.mode, Mode::Explore)
                && pos_before == (e.state.x, e.state.y)
            {
                self.move_cooldown = 0.12;
            }
        }
        // 第一次遇到某種狀態錯誤：自動存一份除錯快照，玩家不用自己按 F12
        #[cfg(not(target_arch = "wasm32"))]
        if new_violation {
            self.debug_snapshot();
        }
        #[cfg(target_arch = "wasm32")]
        let _ = new_violation;
        self.handle_save_point();
        self.autosave_on_map_change();
        self.check_end_screens();
        if let Some(e) = &mut self.engine {
            if let Some(c) = e.celebration.take() {
                self.celebrate = Some((c, self.time));
            }
        }
    }

    /// 取走引擎這一格要播的音效，決定背景音樂。
    async fn sync_audio(&mut self) {
        if is_key_pressed(KeyCode::M) {
            let on = !(self.audio.sfx_on || self.audio.music_on);
            self.audio.sfx_on = on;
            self.audio.music_on = on;
            self.save_settings();
            if let Some(e) = &mut self.engine {
                e.toast(if on {
                    "已開啟聲音"
                } else {
                    "已靜音（M 恢復）"
                });
            }
        }
        if let Some(p) = &self.project {
            self.audio.set_project(p);
        }
        let (sounds, want) = match (&self.screen, &mut self.engine) {
            (Screen::Playing, Some(e)) => {
                let want = if matches!(e.mode, Mode::Battle(_)) {
                    Some("battle".to_string())
                } else {
                    self.project
                        .as_ref()
                        .and_then(|p| p.maps.get(&e.state.map))
                        .and_then(|m| m.music.clone())
                };
                (std::mem::take(&mut e.sounds), want)
            }
            (Screen::Ending { .. }, _) => (Vec::new(), Some("ending".to_string())),
            (Screen::GameOver { .. }, _) => (
                Vec::new(),
                self.audio
                    .has_music("game_over")
                    .then(|| "game_over".to_string()),
            ),
            _ => (
                Vec::new(),
                self.audio.has_music("title").then(|| "title".to_string()),
            ),
        };
        self.audio.sync(sounds, want).await;
        let ambient = match (&self.screen, &self.engine) {
            (Screen::Playing, Some(e)) if !matches!(e.mode, Mode::Battle(_)) => self
                .project
                .as_ref()
                .and_then(|p| p.maps.get(&e.state.map))
                .and_then(|m| m.ambient.clone()),
            _ => None,
        };
        self.audio.sync_ambient(ambient).await;
    }

    /// 存檔點：打開選存檔欄位的畫面（issue #57）。
    fn handle_save_point(&mut self) {
        let Some(e) = &mut self.engine else {
            return;
        };
        if !e.save_requested {
            return;
        }
        e.save_requested = false;
        self.open_slots(true);
    }

    /// 測試用：環境變數 RPG_FONT_STRESS 有設定時，每幀用三種字級畫 8 個還沒畫過的字（透明），
    /// 很快把字型裡的每個字都畫一遍，檢查字型快取不會一直長大（CI 效能測試用）。
    #[cfg(not(target_arch = "wasm32"))]
    fn font_stress(&mut self) {
        if std::env::var_os("RPG_FONT_STRESS").is_none() {
            return;
        }
        let n = self.ui.font_chars.len().max(1);
        let start = (self.perf.frame_count() as usize * 8) % n;
        let chunk: String = self
            .ui
            .font_chars
            .iter()
            .cycle()
            .skip(start)
            .take(8)
            .collect();

        let clear = Color::new(0.0, 0.0, 0.0, 0.0);
        for size in [12.0, 16.0, 20.0] {
            self.ui.text(&chunk, 0.0, 0.0, size, clear);
        }
    }

    // ───────────────────────── 繪圖 ─────────────────────────

    fn draw(&mut self) {
        clear_background(BLACK);
        self.ui.begin();
        let mouse = self.ui.to_logical(mouse_position().into());
        self.ui.pointer = (!self.pad.seen_touch && self.autoplay.is_none())
            .then(|| (mouse, is_mouse_button_down(MouseButton::Left)));
        if !matches!(self.screen, Screen::Title { .. }) {
            // 離開標題就放掉標題用的大圖
            self.title_scene = None;
            self.title_art = None;
        }
        self.ui
            .rect(0.0, 0.0, VW, VH, Color::new(0.07, 0.07, 0.12, 1.0));
        match self.screen {
            Screen::Title { cursor } => self.draw_title(cursor),
            Screen::GameOver { cursor } => self.draw_game_over(cursor),
            Screen::Ending { .. } => self.draw_ending(),
            Screen::Playing => {
                if self.engine.is_some() {
                    let battle =
                        matches!(self.engine.as_ref().map(|e| &e.mode), Some(Mode::Battle(_)));
                    if battle {
                        self.draw_battle();
                        self.draw_skill_fx();
                        self.draw_pops();
                    } else {
                        self.draw_world();
                        self.draw_weather();
                        self.perf.mark(1);
                        if self.cut.dark > 0.0 {
                            self.ui.rect(
                                0.0,
                                0.0,
                                VW,
                                VH,
                                Color::new(0.0, 0.0, 0.0, self.cut.dark.min(1.0)),
                            );
                        }
                        // 圖片畫在淡出的黑幕上面：標題卡就是黑底大字
                        self.draw_pictures();
                        let cut = self.cut.playing()
                            || self
                                .engine
                                .as_ref()
                                .is_some_and(|e| !e.cut_events.is_empty());
                        if !cut {
                            self.draw_hud();
                            self.draw_dialogue();
                        }
                        self.draw_message();
                        self.draw_shop();
                        self.draw_menu();
                        self.draw_inputs();
                    }
                    self.draw_toasts();
                }
            }
        }
        if self.fade > 0.0 {
            self.ui.rect(
                0.0,
                0.0,
                VW,
                VH,
                Color::new(0.0, 0.0, 0.0, self.fade / 0.35),
            );
        }
        self.draw_banner();
        #[cfg(target_arch = "wasm32")]
        if let Some((_, total)) = &self.image_inbox {
            let msg = format!("圖片下載中 {}/{}", self.images_loaded, total);
            self.ui.text(&msg, 8.0, VH - 16.0, 11.0, DIM);
        }
        if matches!(self.screen, Screen::Playing)
            && self.system.is_none()
            && self.celebrate.is_none()
            && self.slot_pick.is_none()
            && self.pending.is_none()
            && !self.help
        {
            self.draw_settings_button();
            if self
                .engine
                .as_ref()
                .is_some_and(|e| matches!(e.mode, Mode::Explore))
            {
                draw_button(&self.ui, MENU_BUTTON, "選單");
            }
        }
        if let Some((c, t0)) = &self.celebrate {
            self.draw_celebration(c, self.time - t0);
        }
        if let Some(cur) = self.system {
            self.draw_system(cur);
        }
        if self.help {
            self.draw_help();
        }
        self.draw_slots();
        if let Some((c, _)) = &self.pending {
            self.draw_confirm(c);
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.font_stress();
        self.fx_stress();
        if self.perf.show {
            let lines = self.perf.panel_lines();
            let h = 12.0 + lines.len() as f32 * 15.0;
            self.ui
                .rect(VW - 318.0, 6.0, 312.0, h, Color::new(0.0, 0.0, 0.0, 0.72));
            for (i, l) in lines.iter().enumerate() {
                self.ui
                    .text(l, VW - 310.0, 10.0 + i as f32 * 15.0, 12.0, WHITE);
            }
        }
        // 黑邊外蓋，避免地圖畫出邏輯畫面
        let (sw, sh) = (screen_width(), screen_height());
        let u = &self.ui;
        draw_rectangle(0.0, 0.0, u.ox, sh, BLACK);
        draw_rectangle(sw - u.ox, 0.0, u.ox + 1.0, sh, BLACK);
        draw_rectangle(0.0, 0.0, sw, u.oy, BLACK);
        let bottom = u.sy(VH);
        draw_rectangle(0.0, bottom, sw, sh - bottom + 1.0, BLACK);
        // 直式：下方黑邊提示橫拿畫面會更大
        if u.portrait {
            u.text_center(
                "橫拿手機畫面會更大",
                VW / 2.0,
                VH + u.below * 0.5 - 8.0,
                14.0,
                DIM,
            );
        }
    }

    /// 引擎說遊戲結束或跑到結局指令時換畫面（issue #58）。
    fn check_end_screens(&mut self) {
        let Some(e) = &mut self.engine else {
            return;
        };
        if !matches!(self.screen, Screen::Playing) {
            return;
        }
        if let Some(extra) = e.ending.take() {
            crate::log::line("結局：播放製作人員名單");
            let lines = self.credit_lines(extra);
            self.screen = Screen::Ending { lines, t: 0.0 };
        } else if e.game_over {
            crate::log::line("全滅：遊戲結束");
            self.screen = Screen::GameOver { cursor: 0 };
        }
    }

    fn back_to_title(&mut self) {
        self.engine = None;
        self.anim = None;
        self.walk = None;
        self.slot_pick = None;
        self.screen = Screen::Title { cursor: 0 };
    }

    /// 結局名單：指令給的幾行、遊戲標題、製作人員、素材作者、字型、引擎。
    fn credit_lines(&self, extra: Vec<String>) -> Vec<(String, bool)> {
        let mut v: Vec<(String, bool)> = extra.into_iter().map(|l| (l, false)).collect();
        if !v.is_empty() {
            v.push((String::new(), false));
        }
        let Some(p) = &self.project else {
            return v;
        };
        v.push((p.config.title.clone(), true));
        v.push((String::new(), false));
        if !p.config.credits.is_empty() {
            v.push(("製作".into(), true));
            v.extend(p.config.credits.iter().map(|c| (c.clone(), false)));
            v.push((String::new(), false));
        }
        v.push(("素材".into(), true));
        v.push(("Kenney（CC0）".into(), false));
        v.push((
            "ArMM1998「Zelda-like tilesets and sprites」（CC0）".into(),
            false,
        ));
        if p.config.tile_size() >= 32 {
            v.push(("LPC Revised（OGA-BY 3.0，作者見素材作者檔）".into(), false));
        }
        v.push(("字型：Noto Sans TC（SIL OFL 1.1）".into(), false));
        v.push((String::new(), false));
        v.push(("引擎".into(), true));
        v.push((
            format!("AI RPG Engine v{}", env!("CARGO_PKG_VERSION")),
            false,
        ));
        v.push((String::new(), false));
        v.push((String::new(), false));
        v.push(("謝謝遊玩".into(), true));
        v
    }

    fn draw_game_over(&mut self, cursor: usize) {
        let u = &self.ui;
        u.rect(0.0, 0.0, VW, VH, Color::new(0.05, 0.0, 0.0, 1.0));
        u.text_center(
            "遊戲結束",
            VW / 2.0,
            110.0,
            44.0,
            Color::new(0.85, 0.2, 0.2, 1.0),
        );
        let mut opts = Vec::new();
        if self.save_exists() {
            opts.push("讀取存檔");
        }
        opts.push("回到標題");
        for (i, o) in opts.iter().enumerate() {
            let y = 220.0 + i as f32 * 30.0;
            let sel = i == cursor;
            let label = if sel {
                format!("▶ {o}")
            } else {
                o.to_string()
            };
            u.text_center(&label, VW / 2.0, y, 20.0, if sel { GOLD } else { INK });
        }
    }

    fn draw_ending(&mut self) {
        let Screen::Ending { lines, t } = &self.screen else {
            return;
        };
        let u = &self.ui;
        u.rect(0.0, 0.0, VW, VH, BLACK);
        let top = VH + 10.0 - t * CREDIT_SPEED;
        for (i, (l, head)) in lines.iter().enumerate() {
            let y = top + i as f32 * CREDIT_ROW;
            if y < -30.0 || y > VH + 10.0 || l.is_empty() {
                continue;
            }
            let (size, col) = if *head { (20.0, GOLD) } else { (16.0, INK) };
            u.text_center(l, VW / 2.0, y, size, col);
        }
    }

    fn draw_title(&mut self, cursor: usize) {
        let ts = self
            .project
            .as_ref()
            .and_then(|p| p.config.title_screen.clone())
            .unwrap_or_default();
        if let Some(bg) = &ts.background {
            // 自訂背景：鋪滿畫面（保持比例、裁掉多的部分）
            let spr = self.assets.get(bg);
            if let Sprite::Texture(tex, _) = &spr {
                let (w, h) = (tex.width(), tex.height());
                let k = (VW / w).max(VH / h);
                let (dw, dh) = (w * k, h * k);
                self.ui
                    .sprite(&spr, (VW - dw) / 2.0, (VH - dh) / 2.0, dw, dh, WHITE);
            }
        } else {
            self.draw_title_field();
        }
        let title = self
            .project
            .as_ref()
            .map(|p| p.config.title.clone())
            .unwrap_or_else(|| "AI RPG Engine".into());
        let bob = (self.time * 2.0).sin() * 3.0;
        let color = ts
            .color
            .as_deref()
            .and_then(rpg_schema::model::parse_tint)
            .flatten()
            .map(|c| Color::new(c[0], c[1], c[2], 1.0));
        self.draw_title_name(&title, color, bob);
        let sub = ts
            .subtitle
            .clone()
            .unwrap_or_else(|| format!("AI 優先 RPG 引擎　v{}", env!("CARGO_PKG_VERSION")));
        self.draw_title_ribbon(&sub);
        if !ts.hide_characters {
            self.draw_title_characters(bob);
        }
        self.draw_title_options(cursor);
    }

    /// 像素風的大標題：字放在一張小圖裡，再用最近點放大。
    fn draw_title_name(&mut self, title: &str, color: Option<Color>, bob: f32) {
        let text = self.ui.tr.t(title);
        let scale = self.ui.theme.font_scale;
        let key = format!("{text}|{color:?}|{scale}");
        if self.title_art.as_ref().map(|(k, _)| k) != Some(&key) {
            // 專案指定了標題字色：同色系漸層；沒有就用夕陽金
            let (top, bottom) = match color {
                Some(c) => (
                    Color::new(
                        c.r + (1.0 - c.r) * 0.4,
                        c.g + (1.0 - c.g) * 0.4,
                        c.b + (1.0 - c.b) * 0.4,
                        1.0,
                    ),
                    Color::new(c.r * 0.85, c.g * 0.85, c.b * 0.85, 1.0),
                ),
                None => (
                    Color::from_rgba(255, 244, 196, 255),
                    Color::from_rgba(236, 150, 58, 255),
                ),
            };
            let mask = self.ui.glyphs.mask(&text, 58.0 * scale, VW - 40.0);
            self.title_art = Some((key, crate::wood::title_art(mask, top, bottom)));
        }
        let Some((_, art)) = &self.title_art else {
            return;
        };
        let u = &self.ui;
        let (w, h) = (art.width(), art.height());
        crate::perf::count_draw();
        draw_texture_ex(
            art,
            u.sx((VW - w) / 2.0).round(),
            u.sy(86.0 - h / 2.0 + bob).round(),
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(w * u.scale, h * u.scale)),
                ..Default::default()
            },
        );
    }

    /// 副標題：米黃色紙條。
    fn draw_title_ribbon(&self, sub: &str) {
        if sub.is_empty() {
            return;
        }
        let u = &self.ui;
        let size = u.fit(sub, 12.0, VW - 120.0);
        let w = u.measure(sub, size) + 92.0;
        let (x, y, h) = ((VW - w) / 2.0, 128.0, 24.0);
        let edge = Color::from_rgba(38, 22, 12, 255);
        let tail = Color::from_rgba(168, 128, 76, 255);
        let line = Color::from_rgba(190, 150, 84, 255);
        u.rect(x - 7.0, y + 5.0, 8.0, h - 8.0, tail);
        u.rect(x + w - 1.0, y + 5.0, 8.0, h - 8.0, tail);
        u.rect(x, y, w, h, edge);
        u.rect(
            x + 1.0,
            y + 1.0,
            w - 2.0,
            h - 2.0,
            Color::from_rgba(236, 218, 176, 255),
        );
        u.rect(x + 3.0, y + 3.0, w - 6.0, 1.0, line);
        u.rect(x + 3.0, y + h - 4.0, w - 6.0, 1.0, line);
        u.text_mid(sub, VW / 2.0, y + h / 2.0, size, edge, 0.5);
    }

    /// 內建標題背景：夕陽遠景，加上用專案圖塊畫的草地與大樹。
    fn draw_title_field(&mut self) {
        let grass = self.assets.get("grass");
        let tree = self.assets.get("tree");
        let scene = self.title_scene.get_or_insert_with(crate::wood::dusk);
        let u = &self.ui;
        crate::perf::count_draw();
        draw_texture_ex(
            scene,
            u.sx(0.0),
            u.sy(0.0),
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(VW * u.scale, VH * u.scale)),
                ..Default::default()
            },
        );
        let dim = Color::new(0.68, 0.62, 0.70, 1.0);
        for y in 0..4 {
            for x in 0..20 {
                u.sprite(&grass, x as f32 * T, 256.0 + y as f32 * T, T, T, dim);
            }
        }
        // 大樹約三格寬；圖比較小的專案也放大到一樣寬，才擋得住畫面兩側
        let (w, h) = match &tree {
            Sprite::Texture(_, size) => (96.0, 96.0 * size.y / size.x),
            _ => (96.0, 96.0),
        };
        // 樹根的位置（中心 x、底部 y），由遠到近
        for (cx, bottom) in [
            (88.0, 277.0),
            (548.0, 279.0),
            (626.0, 303.0),
            (14.0, 305.0),
            (118.0, 349.0),
            (524.0, 351.0),
        ] {
            u.sprite(&tree, cx - w / 2.0, bottom - h, w, h, dim);
        }
    }

    /// 勇者與史萊姆站在按鈕兩側，不擋到字。
    fn draw_title_characters(&mut self, bob: f32) {
        let hero = match self.assets.get("hero") {
            s @ Sprite::Sheet(_, f, _) if f.x == f.y => s,
            _ => self.assets.get("hero_down"),
        };
        let slime = self.assets.get("enemy_slime");
        let u = &self.ui;
        u.shadow(204.0, 300.0, 12.0);
        u.shadow(440.0, 300.0, 12.0);
        u.sprite(&hero, 188.0, 270.0, 32.0, 32.0, WHITE);
        u.sprite(&slime, 424.0, 271.0 - bob.abs(), 32.0, 32.0, WHITE);
    }

    fn draw_title_options(&mut self, cursor: usize) {
        let u = &self.ui;
        let mut opts = vec!["新遊戲".to_string()];
        if self.save_exists() {
            opts.push("繼續遊戲".into());
        }
        let lang_name = rpg_schema::i18n::LANGUAGES
            .iter()
            .find(|(c, _)| *c == self.lang)
            .map(|(_, n)| *n)
            .unwrap_or("?");
        opts.push(format!("語言：{}", lang_name));
        for (i, o) in opts.iter().enumerate() {
            let r = title_button(i);
            draw_button_sized(u, r, o, 14.0, i == cursor);
            if i == cursor {
                u.cursor(r.0 - 20.0, r.1 + 5.0, 16.0);
            }
        }
        let hint = if self.pad.seen_touch {
            "點一下選項"
        } else {
            "方向鍵選擇　Enter／Space 確定（也可以用滑鼠點）"
        };
        u.text_center(hint, VW / 2.0, 334.0, 11.0, INK);
    }

    fn camera(&self, e: &Engine) -> Vec2 {
        self.camera_still(e) + self.cut.fx.shake_offset(self.time)
    }

    fn camera_still(&self, e: &Engine) -> Vec2 {
        let m = e.map();
        let p = self.cut.cam.unwrap_or_else(|| self.player_pos(e));
        let (mw, mh) = (m.width as f32 * T, m.height as f32 * T);
        let cx = if mw <= VW {
            -(VW - mw) / 2.0
        } else {
            (p.x * T + T / 2.0 - VW / 2.0).clamp(0.0, mw - VW)
        };
        let cy = if mh <= VH {
            -(VH - mh) / 2.0
        } else {
            (p.y * T + T / 2.0 - VH / 2.0).clamp(0.0, mh - VH)
        };
        vec2(cx, cy)
    }

    fn player_pos(&self, e: &Engine) -> Vec2 {
        if let Some((p, _)) = self.cut.vis.get("player") {
            return *p;
        }
        match &self.anim {
            Some(a) => a.from.lerp(a.to, a.t.clamp(0.0, 1.0)),
            None => vec2(e.state.x as f32, e.state.y as f32),
        }
    }

    /// 圖片、CG 與標題卡（issue #49），畫在地圖與色調上面、對話框下面。
    fn draw_pictures(&mut self) {
        use rpg_schema::model::PictureFit;
        let pics: Vec<rpg_core::Picture> = self
            .cut
            .fx
            .pictures
            .values()
            .filter_map(|a| a.now())
            .collect();
        for p in pics {
            if p.opacity <= 0.0 {
                continue;
            }
            let white = Color::new(1.0, 1.0, 1.0, p.opacity);
            if let Some(text) = &p.text {
                let size = 30.0 * p.scale;
                self.ui.text_center(
                    text,
                    p.x,
                    p.y - size * 0.6,
                    size,
                    Color::new(1.0, 0.95, 0.8, p.opacity),
                );
                continue;
            }
            let Some(name) = &p.image else { continue };
            let spr = self.assets.get(name);
            let (iw, ih) = match &spr {
                Sprite::Texture(_, size) => (size.x, size.y),
                _ => (64.0, 64.0),
            };
            let s = match p.fit {
                Some(PictureFit::Cover) => (VW / iw).max(VH / ih),
                Some(PictureFit::Contain) => (VW / iw).min(VH / ih),
                _ => p.scale,
            };
            let (w, h) = (iw * s, ih * s);
            self.ui
                .sprite(&spr, p.x - w / 2.0, p.y - h / 2.0, w, h, white);
        }
    }

    /// 天氣粒子、色調與閃光（issue #48）。粒子位置由時間算出來，不配置記憶體。
    fn draw_weather(&self) {
        use rpg_schema::model::WeatherKind;
        let u = &self.ui;
        let t = self.time;
        let hash = |i: u32, k: u32| {
            let mut x = i.wrapping_mul(0x9E37_79B9) ^ k.wrapping_mul(0x85EB_CA6B);
            x ^= x >> 15;
            x = x.wrapping_mul(0x2C1B_3C6D);
            x ^= x >> 12;
            (x & 0xFFFF) as f32 / 65535.0
        };
        match self.cut.fx.weather {
            Some(WeatherKind::Rain) => {
                u.rect(0.0, 0.0, VW, VH, Color::new(0.1, 0.12, 0.2, 0.18));
                for i in 0..140u32 {
                    let speed = 420.0 + hash(i, 1) * 160.0;
                    let x = (hash(i, 2) * (VW + 80.0) + t * 60.0) % (VW + 80.0) - 40.0;
                    let y = (hash(i, 3) * (VH + 40.0) + t * speed) % (VH + 40.0) - 20.0;
                    u.line(
                        x,
                        y,
                        x - 3.0,
                        y + 12.0,
                        1.0,
                        Color::new(0.75, 0.82, 1.0, 0.55),
                    );
                }
            }
            Some(WeatherKind::Snow) => {
                for i in 0..110u32 {
                    let speed = 22.0 + hash(i, 1) * 30.0;
                    let sway =
                        (t * (0.8 + hash(i, 4)) + hash(i, 5) * std::f32::consts::TAU).sin() * 8.0;
                    let x = (hash(i, 2) * VW + sway + VW) % VW;
                    let y = (hash(i, 3) * (VH + 10.0) + t * speed) % (VH + 10.0) - 5.0;
                    let r = 1.0 + hash(i, 6) * 1.6;
                    u.circle(x, y, r, Color::new(1.0, 1.0, 1.0, 0.85));
                }
            }
            Some(WeatherKind::Fog) => {
                for i in 0..5u32 {
                    let w = VW * (0.9 + hash(i, 1) * 0.6);
                    let x = (hash(i, 2) * VW + t * (6.0 + hash(i, 3) * 8.0)) % (VW + w) - w;
                    let y = hash(i, 4) * VH - 40.0;
                    u.rect(
                        x,
                        y,
                        w,
                        90.0 + hash(i, 5) * 60.0,
                        Color::new(0.85, 0.88, 0.92, 0.10),
                    );
                }
                u.rect(0.0, 0.0, VW, VH, Color::new(0.8, 0.83, 0.88, 0.16));
            }
            _ => {}
        }
        if let Some(c) = self.cut.fx.tint() {
            let lights = if self.lighting {
                self.visible_lights()
            } else {
                Vec::new()
            };
            if lights.is_empty() {
                u.rect(0.0, 0.0, VW, VH, Color::new(c[0], c[1], c[2], c[3]));
            } else {
                draw_lit_tint(u, c, &lights);
            }
        }
        if let Some((c, tt, d)) = self.cut.fx.flash {
            let a = (1.0 - tt / d).clamp(0.0, 1.0) * 0.85 * c[3];
            u.rect(0.0, 0.0, VW, VH, Color::new(c[0], c[1], c[2], a));
        }
    }

    /// 畫面上看得到的光源（issue #70）：(螢幕 x, y, 半徑像素, 顏色)。
    fn visible_lights(&self) -> Vec<(f32, f32, f32, [f32; 3])> {
        let Some(e) = &self.engine else {
            return Vec::new();
        };
        if !matches!(e.mode, Mode::Explore | Mode::Dialogue(_) | Mode::Menu(_)) {
            return Vec::new();
        }
        let cam = self.camera(e);
        let mut cache = self.light_cache.borrow_mut();
        if cache.as_ref().is_none_or(|(id, _)| *id != e.state.map) {
            *cache = Some((e.state.map.clone(), self.world_lights()));
        }
        let Some((_, list)) = cache.as_ref() else {
            return Vec::new();
        };
        list.iter()
            .map(|&(x, y, r, c)| (x * T - cam.x, y * T - cam.y, r * T, c))
            .filter(|&(x, y, r, _)| x > -r && y > -r && x < VW + r && y < VH + r)
            .take(256)
            .collect()
    }

    /// 這張地圖的所有光源（格子座標的中心、半徑幾格、顏色）。換地圖或重新載入時才算。
    /// 來源：地圖的 lights、會發光的圖塊、存檔水晶、建築的門口。
    fn world_lights(&self) -> Vec<(f32, f32, f32, [f32; 3])> {
        let (Some(e), Some(p)) = (&self.engine, &self.project) else {
            return Vec::new();
        };
        let m = e.map();
        let mut out = Vec::new();
        let mut push = |x: f32, y: f32, spec: &rpg_schema::model::LightSpec| {
            out.push((x + 0.5, y + 0.5, spec.radius(), spec.rgb()));
        };
        if let Some(def) = p.maps.get(&m.id) {
            for l in &def.lights {
                push(l.x as f32, l.y as f32, &l.spec());
            }
        }
        // 會發光的圖塊：只看畫面附近的格子
        let lit: Vec<(&String, &rpg_schema::model::LightSpec)> = p
            .config
            .tiles
            .iter()
            .filter_map(|(n, t)| t.light.as_ref().map(|l| (n, l)))
            .collect();
        if !lit.is_empty() {
            for y in 0..m.height {
                for x in 0..m.width {
                    let name = &m.cells[m.index(x, y)];
                    if let Some((_, l)) = lit.iter().find(|(n, _)| *n == name) {
                        push(x as f32, y as f32, l);
                    }
                }
            }
        }
        let crystal = rpg_schema::model::LightSpec {
            color: Some("#66ccff".into()),
            radius: Some(2.5),
        };
        for inst in &m.instances {
            if matches!(inst.kind, rpg_schema::InstanceKind::SavePoint(_)) {
                let (x, y) = e.inst_pos(inst);
                push(x as f32, y as f32, &crystal);
            }
        }
        let doorway = rpg_schema::model::LightSpec {
            color: Some("#ffbb66".into()),
            radius: Some(2.8),
        };
        for b in &m.buildings {
            if let Some(d) = b.block.door_x() {
                push((b.x + d) as f32, b.y as f32 - 0.3, &doorway);
            }
        }
        out
    }

    fn draw_world(&mut self) {
        let Some(e) = &self.engine else {
            return;
        };
        let cam = self.camera(e);
        let pp = self.player_pos(e);
        // 只借用，不複製整張地圖（以前每幀複製，F3 面板看得到大量記憶體配置）
        let m = e.map();
        let tiles = &e.game.tiles;
        let assets = &mut self.assets;
        let floor = e
            .game
            .project
            .maps
            .get(&m.id)
            .map(|d| d.floor())
            .unwrap_or("grass");
        let grass_overridden = assets.overridden("grass");
        let ts = assets.tile_size();
        // 32 格子：水邊、草地邊緣用四分之一格拼出來（內建圖集）
        let water_quads = ts >= 32 && !assets.overridden("water") && assets.exists("water_edge");
        let grass_quads = ts >= 32 && !grass_overridden && assets.exists("grass_edge");
        let tree_mix = ts >= 32 && !assets.overridden("tree");
        let mut quads: Vec<QuadTile> = Vec::new();
        // 地面：(x, y, 圖片)
        let mut ground: Vec<(f32, f32, &str)> = Vec::new();
        let mut edges: Vec<(f32, f32, f32, f32, Color)> = Vec::new();
        let mut waters: Vec<(f32, f32, f32)> = Vec::new();
        // 依「腳底的 y」排序後再畫的東西，前面的會被後面的擋住
        let mut tall: Vec<Drawable> = Vec::new();
        let occupied: std::collections::HashSet<(i32, i32)> =
            m.instances.iter().map(|i| e.inst_pos(i)).collect();
        for y in 0..m.height {
            for x in 0..m.width {
                let px = x as f32 * T - cam.x;
                let py = y as f32 * T - cam.y;
                if px < -2.0 * T || py < -T || px > VW + T || py > VH + 2.0 * T {
                    continue;
                }
                let name = m.cells[m.index(x, y)].as_str();
                let info = tiles.get(name);
                let sprite = info.map(|t| t.sprite.as_str()).unwrap_or(name);
                let quad_water = water_quads && sprite == "water";
                if info.is_some_and(|t| t.autotile) && !quad_water {
                    edges.extend(autotile_edges(m, x, y, name, px, py));
                }
                let sprite_at = |dx: i32, dy: i32| {
                    m.tile(x + dx, y + dy)
                        .map(|n| tiles.get(n).map(|t| t.sprite.as_str()).unwrap_or(n))
                };
                if quad_water {
                    let q = rpg_schema::autotile::quarters(|dx, dy| {
                        sprite_at(dx, dy).is_none_or(|n| n.contains("water") || n == "bridge")
                    });
                    if let Some(q) = q {
                        quads.push((px, py, "water_edge", q));
                        continue;
                    }
                }
                // 水面的明暗與反光只畫在整格都是水的地方（岸邊的四分之一格有草）
                if name.contains("water") {
                    waters.push((px, py, (x * 7 + y * 13) as f32));
                }
                if grass_quads && sprite == "grass" {
                    let edge = rpg_schema::assets::GRASS_EDGE_GROUNDS;
                    let q = rpg_schema::autotile::quarters(|dx, dy| {
                        sprite_at(dx, dy).is_none_or(|n| !edge.contains(&n))
                    });
                    if let Some(q) = q {
                        let under = [(0, -1), (0, 1), (-1, 0), (1, 0)]
                            .into_iter()
                            .filter_map(|(dx, dy)| sprite_at(dx, dy))
                            .find(|n| edge.contains(n))
                            .unwrap_or("dirt");
                        ground.push((px, py, under));
                        quads.push((px, py, "grass_edge", q));
                        continue;
                    }
                }
                // 內建草地：加上花紋變化與花草石頭
                if sprite == "grass" && !grass_overridden {
                    let (variant, decor) = rpg_schema::assets::grass_decor(&m.id, x, y);
                    ground.push((px, py, variant.unwrap_or("grass")));
                    if let Some(d) = decor.filter(|_| !occupied.contains(&(x, y))) {
                        ground.push((px, py, d));
                    }
                    continue;
                }
                // 32 格子的內建樹：成片的森林混用大樹、小樹、灌木（issue #72）
                let sprite = if sprite == "tree" && tree_mix {
                    rpg_schema::assets::tree_variant(
                        |tx, ty| sprite_at(tx - x, ty - y) == Some("tree"),
                        &m.id,
                        x,
                        y,
                    )
                } else {
                    sprite
                };
                let sp = assets.get(sprite);
                match &sp {
                    // 比一格大的圖（大樹）：先鋪地面，圖本身底部對齊格子、往上長，跟角色一起排序
                    Sprite::Texture(_, size) if *size != Vec2::splat(assets.tile_px(*size)) => {
                        let under = if floor == "grass" {
                            rpg_schema::assets::grass_decor(&m.id, x, y)
                                .0
                                .unwrap_or("grass")
                        } else {
                            floor
                        };
                        ground.push((px, py, under));
                        let (w, h) = (*size / assets.tile_px(*size) * T).into();
                        tall.push(Drawable {
                            bottom: py + T,
                            sprite: sp.clone(),
                            x: px + (T - w) / 2.0,
                            w,
                            h,
                            kind: DrawKind::Plain,
                        });
                    }
                    _ => {
                        // 灌木是透明背景的一格圖，底下先鋪草地
                        if sprite == "bush" {
                            let under = rpg_schema::assets::grass_decor(&m.id, x, y)
                                .0
                                .unwrap_or("grass");
                            ground.push((px, py, under));
                        }
                        ground.push((px, py, sprite))
                    }
                }
            }
        }
        // 多格建築（issue #73）：底部對齊左下角那一列，跟角色一起依腳底排序
        for b in &m.buildings {
            let (bw, bh) = b.block.size();
            let px = b.x as f32 * T - cam.x;
            let bottom = (b.y + 1) as f32 * T - cam.y;
            let (w, h) = (bw as f32 * T, bh as f32 * T);
            if px > VW || px + w < 0.0 || bottom < 0.0 || bottom - h > VH {
                continue;
            }
            tall.push(Drawable {
                bottom,
                sprite: assets.building(&b.block),
                x: px,
                w,
                h,
                kind: DrawKind::Plain,
            });
        }
        let t = self.time;
        // 頭上的記號（任務可接／可回報、告示牌沒看過）：(中心 x, 圖的上緣, 記號)
        let mut marks: Vec<(f32, f32, rpg_core::HeadMark)> = Vec::new();
        // 實例
        for (i, inst) in m.instances.iter().enumerate() {
            let used = e.state.instances.get(&inst.id).is_some_and(|s| s.used);
            let name = match &inst.kind {
                InstanceKind::Npc(n) if e.npc_hidden(n) => None,
                InstanceKind::Npc(n) => {
                    Some(n.sprite.clone().unwrap_or_else(|| format!("npc_{}", n.npc)))
                }
                InstanceKind::Chest(_) => Some(if used {
                    "chest_open".into()
                } else {
                    "chest_closed".into()
                }),
                InstanceKind::Door(d) => Some(d.sprite.clone().unwrap_or_else(|| "door".into())),
                InstanceKind::Gate(g) => {
                    if e.check(&g.open_when) {
                        None
                    } else {
                        Some(g.sprite.clone().unwrap_or_else(|| "gate_closed".into()))
                    }
                }
                InstanceKind::Script(s) => {
                    if s.once && used {
                        None
                    } else {
                        s.sprite.clone()
                    }
                }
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
            let alive = matches!(
                inst.kind,
                InstanceKind::Npc(_) | InstanceKind::Shop(_) | InstanceKind::Inn(_)
            );
            let Some(n) = name else { continue };
            // NPC 自己走動：在兩格之間補間
            let tween = self.npc_tween.get(&inst.id).and_then(|(f, to, t0)| {
                let k = (self.time - t0) / (MOVE_SECONDS * 1.6);
                (k < 1.0).then(|| *f + (*to - *f) * k)
            });
            let (ipos, iface) = match self.cut.vis.get(&inst.id) {
                Some(v) => *v,
                None => {
                    let (x, y) = e.inst_pos(inst);
                    (
                        tween.unwrap_or(vec2(x as f32, y as f32)),
                        e.inst_face(&inst.id).unwrap_or(Facing::Down),
                    )
                }
            };
            let moving = self.cut.walking.as_deref() == Some(inst.id.as_str()) || tween.is_some();
            // 坐著的載具跟著主角
            let riding = e.state.riding.as_deref() == Some(inst.id.as_str());
            let ipos = if riding { pp } else { ipos };
            let (px, py) = (ipos.x * T - cam.x, ipos.y * T - cam.y);
            let sp = assets.get(&n);
            // 呼吸：腳不動，身體上下伸縮一點點
            let breath = 1.0 + 0.03 * (t * 2.4 + i as f32 * 1.7).sin();
            let kind = match &sp {
                Sprite::Sheet(..) => DrawKind::Walker {
                    row: facing_row(iface),
                    col: if moving { ((t * 8.0) as usize) % 4 } else { 0 },
                    breath: if moving { 1.0 } else { breath },
                },
                _ if alive => DrawKind::Breathing { breath },
                _ => DrawKind::Plain,
            };
            // 比一格大的圖（門、柵欄）：照原圖比例，底部對齊格子、左右置中
            let (w, h) = match &sp {
                Sprite::Texture(_, size) => (*size / assets.tile_px(*size) * T).into(),
                _ => (T, T),
            };
            if let Some(mark) = e.head_mark(inst) {
                let body = if matches!(sp, Sprite::Sheet(..)) {
                    2.0 * T
                } else {
                    h
                };
                let (cx, top) = (px + T / 2.0, py + T - body);
                if head_mark_box(cx, top).on_screen() {
                    marks.push((cx, top, mark));
                }
            }
            tall.push(Drawable {
                // 坐著的載具畫在主角前面，蓋住腳，看起來像坐在船裡
                bottom: py + T + if riding { 0.5 } else { 0.0 },
                sprite: sp,
                x: px + (T - w) / 2.0,
                w,
                h,
                kind,
            });
        }
        // 主角
        let pface = self.cut.face_of("player", e);
        let (row, facing) = match pface {
            Facing::Down => (0, "down"),
            Facing::Right => (1, "right"),
            Facing::Up => (2, "up"),
            Facing::Left => (3, "left"),
        };
        let base = e.state.player.sprite.as_str();
        let mut sp = assets.get(base);
        if !matches!(sp, Sprite::Sheet(..)) {
            let directional = format!("{base}_{facing}");
            if assets.exists(&directional) {
                sp = assets.get(&directional);
            }
        }
        let (px, py) = (pp.x * T - cam.x, pp.y * T - cam.y);
        let kind = match (&sp, &self.anim) {
            // 走路圖：每一步換兩格，四格一個循環
            (Sprite::Sheet(..), Some(a)) => DrawKind::Walker {
                row,
                col: ((e.state.steps as usize % 2) * 2 + usize::from(a.t > 0.5)) % 4,
                breath: 1.0,
            },
            (Sprite::Sheet(..), None) => DrawKind::Walker {
                row,
                col: 0,
                breath: 1.0 + 0.02 * (t * 2.2).sin(),
            },
            // 單張圖：每一步上下跳一下、身體壓扁再彈回；面向上下時左右腳交替（左右鏡像）
            (_, Some(a)) => {
                let s = (a.t * std::f32::consts::PI).sin();
                let vertical = matches!(e.state.facing, Facing::Up | Facing::Down);
                DrawKind::Hopping {
                    hop: -3.0 * s,
                    squash: 1.0 - 0.06 * s,
                    flip: vertical && e.state.steps % 2 == 1,
                }
            }
            (_, None) => DrawKind::Hopping {
                hop: 0.0,
                squash: 1.0 + 0.025 * (t * 2.2).sin(),
                flip: false,
            },
        };
        tall.push(Drawable {
            bottom: py + T,
            sprite: sp,
            x: px,
            w: T,
            h: T,
            kind,
        });

        // 夥伴：跟在主角走過的格子上，沒有足跡時站在主角身上（被主角擋住）
        let here = (e.state.x, e.state.y);
        let t_anim = self.anim.as_ref().map(|a| a.t.clamp(0.0, 1.0));
        for (k, member) in e.state.party.iter().enumerate() {
            let to = self.trail.get(k).copied().unwrap_or(here);
            let from = self.trail_prev.get(k).copied().unwrap_or(to);
            let pos = match t_anim {
                Some(t) => {
                    vec2(from.0 as f32, from.1 as f32).lerp(vec2(to.0 as f32, to.1 as f32), t)
                }
                None => vec2(to.0 as f32, to.1 as f32),
            };
            // 面向：從上一格走到這一格的方向；沒動就看主角下一步的方向
            let next = if k == 0 {
                here
            } else {
                self.trail.get(k - 1).copied().unwrap_or(here)
            };
            let (dx, dy) = if from != to {
                (to.0 - from.0, to.1 - from.1)
            } else {
                (next.0 - to.0, next.1 - to.1)
            };
            let frow = match (dx.signum(), dy.signum()) {
                (1, _) => 1,
                (-1, _) => 3,
                (_, -1) => 2,
                (_, 1) => 0,
                _ => row,
            };
            let moving = t_anim.is_some() && from != to;
            let sp = assets.get(&member.stats.sprite);
            let kind = match &sp {
                Sprite::Sheet(..) => DrawKind::Walker {
                    row: frow,
                    col: if moving {
                        ((e.state.steps as usize + k) % 2) * 2 + usize::from(t_anim > Some(0.5))
                    } else {
                        0
                    },
                    breath: 1.0,
                },
                _ => DrawKind::Hopping {
                    hop: 0.0,
                    squash: 1.0,
                    flip: false,
                },
            };
            let (px, py) = (pos.x * T - cam.x, pos.y * T - cam.y);
            // 站在主角同一格時稍微往上排，讓主角畫在前面
            let bottom = if to == here && from == here {
                py + T - 0.5
            } else {
                py + T
            };
            tall.push(Drawable {
                bottom,
                sprite: sp,
                x: px,
                w: T,
                h: T,
                kind,
            });
        }

        // 完全在畫面外的角色與物件不畫（外框含大圖、走路圖放大、呼吸、影子與頭上記號）
        tall.retain(|d| d.bounds(ts as f32).on_screen());
        for (x, y, s) in ground {
            let sp = assets.get(s);
            self.ui.sprite(&sp, x, y, T, T, WHITE);
        }
        for (x, y, atlas, q) in quads {
            if let Sprite::Texture(tex, _) = assets.get(atlas) {
                self.ui.quarters(&tex, &q, x, y);
            }
        }
        // 水面：慢慢明暗起伏，加上會漂移的反光
        for &(x, y, seed) in &waters {
            let a = 0.06 + 0.05 * (t * 1.3 + seed).sin();
            self.ui
                .rect(x, y, T, T, Color::new(0.75, 0.9, 1.0, a.max(0.0)));
            for k in 0..2 {
                let phase = seed * 3.1 + k as f32 * 2.3;
                let sx = ((t * 6.0 + phase * 5.0) % (T + 10.0)) - 6.0;
                let sy = (phase * 7.0) % (T - 6.0) + 3.0;
                let alpha = 0.55 * ((t * 2.0 + phase).sin() * 0.5 + 0.5);
                let w = 6.0f32.min(T - sx).max(0.0);
                if sx >= 0.0 && w > 0.0 {
                    self.ui
                        .rect(x + sx, y + sy, w, 1.5, Color::new(1.0, 1.0, 1.0, alpha));
                }
            }
        }
        for (x, y, w, h, c) in edges {
            self.ui.rect(x, y, w, h, c);
        }
        tall.sort_by(|a, b| a.bottom.total_cmp(&b.bottom));
        for (pass, d) in draw_passes(&tall) {
            if pass == DrawPass::Shadow {
                if let Some((cx, cy, rx)) = d.shadow() {
                    // 腳下的影子：站在哪一格一眼就看得出來；全部集中先畫，不蓋住別的角色
                    self.ui.shadow(cx, cy, rx);
                }
                continue;
            }
            let y = d.bottom - d.h;
            match d.kind {
                DrawKind::Plain => self.ui.sprite(&d.sprite, d.x, y, d.w, d.h, WHITE),
                DrawKind::Breathing { breath } => {
                    self.ui
                        .sprite_ex(&d.sprite, d.x, y, d.w, d.h, WHITE, false, breath);
                }
                DrawKind::Walker { row, col, breath } => {
                    if let Sprite::Sheet(tex, f, _) = &d.sprite {
                        // 16×32 的走路圖填滿一格寬；64×64 的照專案格子大小換算（32 格子是兩格見方）
                        let (w, h, bottom) = if f.x <= 16.0 {
                            // 走路圖本身畫了影子，腳底在格子下緣往上一點
                            (T, 2.0 * T, d.bottom + 2.0)
                        } else {
                            let (w, h) = (*f / ts as f32 * T).into();
                            // LPC 的腳底在格子第 62 列，往上收一點站在格子中間
                            (w, h, d.bottom + h * 2.0 / 64.0 - 4.0)
                        };
                        self.ui.sheet_frame(
                            tex,
                            *f,
                            row,
                            col,
                            d.x + (T - w) / 2.0,
                            bottom,
                            w,
                            h,
                            WHITE,
                            breath,
                        );
                    }
                }
                DrawKind::Hopping { hop, squash, flip } => {
                    self.ui
                        .sprite_ex(&d.sprite, d.x, y + hop, d.w, d.h, WHITE, flip, squash);
                }
            }
            // 草叢（issue #51）：站在草叢格的角色，腳被草蓋住
            if !matches!(d.kind, DrawKind::Plain) {
                let cx = ((d.x + d.w / 2.0 + cam.x) / T).floor() as i32;
                let cy = ((d.bottom - T / 2.0 + cam.y) / T).floor() as i32;
                if let Some(info) = m.tile(cx, cy).and_then(|n| tiles.get(n)).filter(|i| i.bush) {
                    let spr = assets.get(&info.sprite);
                    let (bx, by) = (cx as f32 * T - cam.x, cy as f32 * T - cam.y);
                    self.ui.sprite(
                        &spr,
                        bx,
                        by + T * 0.45,
                        T,
                        T * 0.55,
                        Color::new(1.0, 1.0, 1.0, 0.85),
                    );
                }
            }
        }
        // 上層（issue #50）：屋頂、樹冠、橋畫在角色上面
        if m.overlay.iter().any(Option::is_some) {
            for y in 0..m.height {
                for x in 0..m.width {
                    let Some(name) = &m.overlay[m.index(x, y)] else {
                        continue;
                    };
                    let px = x as f32 * T - cam.x;
                    let py = y as f32 * T - cam.y;
                    if px < -2.0 * T || py < -T || px > VW + T || py > VH + 2.0 * T {
                        continue;
                    }
                    let sprite = tiles.get(name).map(|t| t.sprite.as_str()).unwrap_or(name);
                    let spr = assets.get(sprite);
                    let (w, h) = match &spr {
                        Sprite::Texture(_, size) => (*size / assets.tile_px(*size) * T).into(),
                        _ => (T, T),
                    };
                    self.ui
                        .sprite(&spr, px + (T - w) / 2.0, py + T - h, w, h, WHITE);
                }
            }
        }
        for (cx, top, mark) in marks {
            draw_head_mark(&self.ui, cx, top, mark, t);
        }
    }

    fn draw_hud(&mut self) {
        let Some(e) = &self.engine else {
            return;
        };
        let face = self.assets.get(&e.state.player.sprite);
        let u = &self.ui;
        let p = &e.state.player;
        // 計時器（issue #65）：畫面上方中間，剩 10 秒變紅
        if let Some(left) = e.timer_left() {
            let secs = left.ceil() as u32;
            let label = format!("{:02}:{:02}", secs / 60, secs % 60);
            let col = if left <= 10.0 {
                Color::new(1.0, 0.35, 0.3, 1.0)
            } else {
                INK
            };
            u.frame(VW / 2.0 - 40.0, 6.0, 80.0, 28.0);
            u.text_center(&label, VW / 2.0, 11.0, 16.0, col);
        }
        // 夥伴各佔一小列
        let allies: Vec<String> = e
            .state
            .party
            .iter()
            .map(|m| format!("{} HP {}/{}", m.stats.name, m.stats.hp, m.stats.max_hp))
            .collect();
        // 狀態框：project.json 的 ui.hud 可以關掉或移到下方
        let fh = 56.0 + allies.len() as f32 * 14.0;
        let dy = if u.theme.hud_bottom {
            VH - fh - 12.0
        } else {
            0.0
        };
        if u.theme.hud_show {
            let (left, right) = (46.0, 166.0);
            u.frame(6.0, 6.0 + dy, 168.0, fh);
            u.rect(14.0, 14.0 + dy, 26.0, 26.0, Color::new(0.0, 0.0, 0.0, 0.35));
            draw_portrait(u, &face, true, 15.0, 15.0 + dy, 24.0);
            let gold = format!("金 {}", p.gold);
            let name = format!("{}  Lv {}", p.name, p.level);
            let name_w = right - left - u.measure(&gold, 12.0) - 6.0;
            u.text_mid(&gold, right, 20.0 + dy, 12.0, GOLD, 1.0);
            u.text_mid(&name, left, 20.0 + dy, u.fit(&name, 12.0, name_w), INK, 0.0);
            let mut stats = vec![("HP", p.hp, p.max_hp, GREEN)];
            if p.max_mp > 0 {
                stats.push(("MP", p.mp, p.max_mp, BLUE_MP));
            }
            for (i, (label, now, max, color)) in stats.into_iter().enumerate() {
                let cy = 32.5 + dy + i as f32 * 11.0;
                let line = format!("{label} {now}/{max}");
                u.bar(
                    left,
                    cy - 3.5,
                    58.0,
                    7.0,
                    now as f32 / max.max(1) as f32,
                    color,
                );
                u.text_mid(&line, right, cy, u.fit(&line, 10.0, 58.0), INK, 1.0);
            }
            // 經驗條：離下一級還差多少（數字在選單裡看）
            let next = e.exp_to_next().max(1);
            u.bar(
                14.0,
                51.0 + dy,
                right - 14.0,
                4.0,
                p.exp as f32 / next as f32,
                EXP_COLOR,
            );
            for (i, line) in allies.iter().enumerate() {
                let cy = 63.0 + dy + i as f32 * 14.0;
                u.text_mid(line, 14.0, cy, 11.0, DIM, 0.0);
            }
        }
        // 任務追蹤
        let quests = e.quest_list();
        let active: Vec<_> = quests
            .iter()
            .filter(|(_, s, _)| matches!(s, QuestState::Active | QuestState::Ready))
            .collect();
        if let Some((name, st, prog)) = active.first().filter(|_| u.theme.quest) {
            let line2 = if *st == QuestState::Ready {
                "目標完成，回去回報！".to_string()
            } else {
                prog.clone()
            };
            let w = u.measure(name, 13.0).max(u.measure(&line2, 12.0)) + 20.0;
            u.frame(VW - w - 6.0, 34.0, w, 46.0);
            u.text(name, VW - w + 4.0, 41.0, 13.0, GOLD);
            let c = if *st == QuestState::Ready { GREEN } else { INK };
            u.text(&line2, VW - w + 4.0, 58.0, 12.0, c);
        }
        if matches!(e.mode, Mode::Explore) && u.theme.hints {
            let hint = if self.gp.connected() {
                "十字鍵 移動　A 調查　B 選單　Start 設定　按住 X 衝刺"
            } else if self.pad.seen_touch {
                "點地面走路　點人物對話　右上角 選單／設定"
            } else {
                "方向鍵／滑鼠 移動　Space 調查　Esc 選單　Tab 設定（存檔、音效）"
            };
            let w = u.measure(hint, 11.0) + 16.0;
            u.rect(
                (VW - w) / 2.0,
                VH - 20.0,
                w,
                16.0,
                Color::new(0.0, 0.0, 0.0, 0.45),
            );
            u.text(hint, (VW - w) / 2.0 + 8.0, VH - 19.0, 11.0, DIM);
        }
    }

    fn draw_toasts(&self) {
        let Some(e) = &self.engine else {
            return;
        };
        if matches!(
            e.mode,
            Mode::Battle(_) | Mode::Dialogue(_) | Mode::Message(_)
        ) {
            return;
        }
        let u = &self.ui;
        for (i, t) in e.toasts.iter().enumerate() {
            let a = t.ttl.min(0.4) / 0.4;
            // 提示訊息不顯示控制碼（顏色、圖示只在對話框裡畫）
            let plain = u.tr.t(&t.text);
            let plain = rpg_schema::richtext::plain(&plain);
            let w = u.measure_raw(&plain, 14.0) + 24.0;
            let n = e.toasts.len() as f32;
            let y = VH - 54.0 - (n - i as f32) * 26.0;
            u.rect(
                (VW - w) / 2.0,
                y,
                w,
                22.0,
                Color::new(0.09, 0.06, 0.04, 0.88 * a),
            );
            u.text_raw(
                &plain,
                (VW - w) / 2.0 + 12.0,
                y + 3.0,
                14.0,
                Color::new(1.0, 1.0, 1.0, a),
            );
        }
    }

    fn draw_dialogue(&mut self) {
        let Some(e) = &self.engine else {
            return;
        };
        if !matches!(e.mode, Mode::Dialogue(_)) {
            return;
        }
        let Some((speaker, text)) = e.dialogue_line() else {
            return;
        };
        // 頭像與立繪（issue #40）
        let (portrait, bust) = e.dialogue_art();
        let portrait = portrait.map(|p| match p {
            rpg_core::Portrait::Image(n) => (self.assets.get(&n), false),
            rpg_core::Portrait::Character(n) => (self.assets.get(&n), true),
        });
        let bust = bust.map(|b| self.assets.get(&b));
        // {icon:道具} 用的圖：道具有寫 sprite 就用它，沒有就畫內建的小圖示
        let icon_sprites: HashMap<String, Sprite> = rpg_schema::richtext::parse(&text)
            .into_iter()
            .filter_map(|sp| match sp {
                rpg_schema::richtext::Span::Icon(id) => Some(id),
                _ => None,
            })
            .filter_map(|id| {
                let name = self
                    .engine
                    .as_ref()?
                    .game
                    .project
                    .items
                    .get(&id)?
                    .sprite
                    .clone()?;
                Some((id, self.assets.get(&name)))
            })
            .collect();
        let Some(e) = &self.engine else {
            return;
        };
        let Mode::Dialogue(v) = &e.mode else {
            return;
        };
        let u = &self.ui;
        // project.json 的 ui.dialogue 可以把對話框放到上方、改字級
        let top = u.theme.dialogue_top;
        let (x, y, w, h) = (16.0, if top { 34.0 } else { 254.0 }, VW - 32.0, 96.0);
        if let Some(b) = &bust {
            draw_bust(u, b, x + 8.0, if top { VH - 4.0 } else { y });
        }
        u.frame(x, y, w, h);
        let portrait = portrait.filter(|(sp, _)| !matches!(sp, Sprite::Placeholder(..)));
        let text_x = if let Some((sp, head)) = &portrait {
            u.rect(
                x + 10.0,
                y + 10.0,
                76.0,
                76.0,
                Color::new(0.0, 0.0, 0.0, 0.35),
            );
            draw_portrait(u, sp, *head, x + 12.0, y + 12.0, 72.0);
            x + 96.0
        } else {
            x + 16.0
        };
        let w = w - (text_x - x - 16.0);
        if let Some(s) = speaker {
            let sw = u.measure(&s, 15.0) + 20.0;
            let ly = if top { y + h - 2.0 } else { y - 22.0 };
            u.frame(x + 10.0, ly, sw, 24.0);
            u.text(&s, x + 20.0, ly + 3.0, 15.0, GOLD);
        }
        // 控制碼（issue #60）：顏色、道具圖示；逐字顯示
        let f = u.theme.dialogue_font;
        let units = rich_units(&u.tr.t(&text));
        let shown = revealed(
            &units,
            self.time - self.typing.1,
            self.typing.2,
            u.theme.text_cps,
        );
        let (mut lines, mut size, mut gap) = (rich_layout(u, &units, f, w - 32.0), f, f * 1.47);
        if lines.len() > 3 {
            let small = (f * 0.82).max(12.0);
            (lines, size, gap) = (rich_layout(u, &units, small, w - 32.0), small, small * 1.36);
        }
        for (i, line) in lines.iter().take(4).enumerate() {
            for &(k, ox) in line {
                if k >= shown {
                    break;
                }
                let ly = y + 12.0 + i as f32 * gap;
                match &units[k] {
                    RichUnit::Ch(c, col) => {
                        u.text_raw(c, text_x + ox, ly, size, col.unwrap_or(INK))
                    }
                    RichUnit::Icon(id) => match icon_sprites.get(id) {
                        Some(sp) => u.sprite(sp, text_x + ox, ly + 1.0, size, size, WHITE),
                        None => draw_item_glyph(
                            u,
                            e.game.project.items.get(id),
                            text_x + ox,
                            ly + 1.0,
                            size,
                        ),
                    },
                    _ => {}
                }
            }
        }
        let typing_done = shown >= units.len();
        let w = VW - 32.0;
        if !typing_done {
            // 還在逐字顯示：不畫選項和「下一頁」記號
        } else if e.dialogue_showing_choices() {
            let labels: Vec<&str> = v.choices.iter().map(|c| c.label.as_str()).collect();
            let (cx, cy, cw, ch) = choice_box(u, &labels, (y, h), top);
            u.frame(cx, cy, cw, ch);
            for (i, c) in v.choices.iter().enumerate() {
                let col = if i == v.cursor { GOLD } else { INK };
                if i == v.cursor {
                    u.select(cx + 6.0, cy + 6.0 + i as f32 * 26.0, cw - 12.0, 25.0);
                    u.cursor(cx + 10.0, cy + 8.0 + i as f32 * 26.0, 16.0);
                }
                u.text(&c.label, cx + 30.0, cy + 8.0 + i as f32 * 26.0, 16.0, col);
            }
        } else if (self.time * 3.0).sin() > 0.0 {
            u.more(x + w - 24.0, y + h - 22.0, 13.0);
        }
    }

    fn draw_message(&self) {
        let Some(e) = &self.engine else {
            return;
        };
        let Mode::Message(v) = &e.mode else {
            return;
        };
        let u = &self.ui;
        let (x, y, w, h) = (16.0, 254.0, VW - 32.0, 96.0);
        u.frame(x, y, w, h);
        if let Some(s) = &v.speaker {
            let sw = u.measure(s, 15.0) + 20.0;
            u.frame(x + 10.0, y - 22.0, sw, 24.0);
            u.text(s, x + 20.0, y - 19.0, 15.0, GOLD);
        }
        // 先翻譯整段（翻譯表的原文含換行），再分行；超過三行就縮小字級塞進四行（英文常比中文長）
        let text = u.tr.t(&v.text);
        let split = |size: f32| -> Vec<String> {
            text.split('\n')
                .flat_map(|part| u.wrap(part, size, w - 32.0))
                .collect()
        };
        let (mut lines, mut size, mut gap) = (split(17.0), 17.0, 25.0);
        if lines.len() > 3 {
            (lines, size, gap) = (split(14.0), 14.0, 19.0);
        }
        for (i, line) in lines.iter().take(4).enumerate() {
            u.text(line, x + 16.0, y + 12.0 + i as f32 * gap, size, INK);
        }
        if v.choices.is_empty() {
            if (self.time * 3.0).sin() > 0.0 {
                u.more(x + w - 24.0, y + h - 22.0, 13.0);
            }
            return;
        }
        let labels: Vec<&str> = v.choices.iter().map(|c| c.as_str()).collect();
        let (cx, cy, cw, ch) = choice_box(u, &labels, (y, h), false);
        u.frame(cx, cy, cw, ch);
        for (i, c) in v.choices.iter().enumerate() {
            let col = if i == v.cursor { GOLD } else { INK };
            if i == v.cursor {
                u.select(cx + 6.0, cy + 6.0 + i as f32 * 26.0, cw - 12.0, 25.0);
                u.cursor(cx + 10.0, cy + 8.0 + i as f32 * 26.0, 16.0);
            }
            u.text(c, cx + 30.0, cy + 8.0 + i as f32 * 26.0, 16.0, col);
        }
        if let Some(c) = &v.confirm {
            self.draw_confirm(c);
        }
    }

    /// 輸入名字與數字的畫面（issue #59）。
    fn draw_inputs(&self) {
        let Some(e) = &self.engine else {
            return;
        };
        let u = &self.ui;
        match &e.mode {
            Mode::NameInput(v) => {
                let (x, y, w, h) = (60.0, 40.0, VW - 120.0, 280.0);
                u.frame(x, y, w, h);
                u.text("請輸入名字", x + 20.0, y + 12.0, 15.0, DIM);
                // 目前的名字與底線
                let shown = format!(
                    "{}{}",
                    v.text,
                    if (self.time * 2.0).sin() > 0.0 {
                        "_"
                    } else {
                        " "
                    }
                );
                u.text_raw(&shown, x + 20.0, y + 34.0, 22.0, GOLD);
                u.text(
                    &format!("最多 {} 個字　鍵盤可以直接打字，Backspace 刪字", v.max),
                    x + 20.0,
                    y + 64.0,
                    11.0,
                    DIM,
                );
                let keys = v.keys();
                let ns = v.suggestions.len();
                let mut sx = x + 20.0;
                for (i, k) in keys.iter().enumerate() {
                    let sel = i == v.cursor;
                    let col = if sel { GOLD } else { INK };
                    match k {
                        rpg_core::NameKey::Suggest(name) => {
                            let tw = u.measure_raw(name, 14.0);
                            if sel {
                                u.cursor(sx - 2.0, y + 84.0, 12.0);
                            }
                            u.text_raw(name, sx + 12.0, y + 84.0, 14.0, col);
                            sx += tw + 30.0;
                        }
                        rpg_core::NameKey::Char(c) => {
                            let j = i - ns;
                            let (gx, gy) = (
                                x + 24.0 + (j % rpg_core::NAME_COLS) as f32 * 30.0,
                                y + 110.0 + (j / rpg_core::NAME_COLS) as f32 * 26.0,
                            );
                            if sel {
                                u.rect(
                                    gx - 4.0,
                                    gy - 2.0,
                                    22.0,
                                    22.0,
                                    Color::new(1.0, 0.85, 0.3, 0.3),
                                );
                            }
                            u.text_raw(&c.to_string(), gx, gy, 16.0, col);
                        }
                        rpg_core::NameKey::Delete | rpg_core::NameKey::Done => {
                            let label = if matches!(k, rpg_core::NameKey::Delete) {
                                "刪除"
                            } else {
                                "確定"
                            };
                            let bx = if matches!(k, rpg_core::NameKey::Delete) {
                                x + w - 170.0
                            } else {
                                x + w - 90.0
                            };
                            let by = y + h - 36.0;
                            if sel {
                                u.cursor(bx - 4.0, by, 14.0);
                            }
                            u.text(label, bx + 14.0, by, 16.0, col);
                        }
                    }
                }
            }
            Mode::NumberInput(v) => {
                let (x, y, w, h) = number_box(v.digits.len());
                u.frame(x, y, w, h);
                u.text_center("請輸入數字", VW / 2.0, y + 10.0, 14.0, DIM);
                for (i, d) in v.digits.iter().enumerate() {
                    let dx = x + (w - v.digits.len() as f32 * 34.0) / 2.0 + i as f32 * 34.0;
                    let sel = i == v.cursor;
                    if sel {
                        u.rect(
                            dx - 4.0,
                            y + 38.0,
                            28.0,
                            34.0,
                            Color::new(1.0, 0.85, 0.3, 0.3),
                        );
                        u.text_raw("+", dx + 6.0, y + 24.0, 12.0, GOLD);
                        u.text_raw("-", dx + 7.0, y + 72.0, 12.0, GOLD);
                    }
                    u.text_raw(
                        &d.to_string(),
                        dx + 2.0,
                        y + 40.0,
                        26.0,
                        if sel { GOLD } else { INK },
                    );
                }
                u.text_center(
                    "↑↓／點數字上下半 改數字　←→ 換位",
                    VW / 2.0,
                    y + 90.0,
                    11.0,
                    DIM,
                );
                let [ok, cancel] = number_buttons(v.digits.len());
                draw_button(u, ok, "確定");
                draw_button(u, cancel, "取消");
            }
            _ => {}
        }
    }

    fn draw_shop(&mut self) {
        let icons = self.item_icons();
        let Some(e) = &self.engine else {
            return;
        };
        let Mode::Shop(v) = &e.mode else {
            return;
        };
        let u = &self.ui;
        u.rect(0.0, 0.0, VW, VH, Color::new(0.0, 0.0, 0.0, 0.45));
        let (x, y, w, h) = SHOP_PANEL;
        u.frame(x, y, w, h);
        u.text(&v.name, x + 16.0, y + 10.0, 16.0, GOLD);
        u.text(
            &format!("金 {}", e.state.player.gold),
            x + w - 110.0,
            y + 10.0,
            15.0,
            GOLD,
        );
        // 分頁
        let tabs: &[(&str, ShopTab)] = if v.buys {
            &[("買", ShopTab::Buy), ("賣", ShopTab::Sell)]
        } else {
            &[("買", ShopTab::Buy)]
        };
        for (i, (label, tab)) in tabs.iter().enumerate() {
            let tx = x + 140.0 + i as f32 * 60.0;
            let on = *tab == v.tab;
            if on {
                u.rect(
                    tx - 6.0,
                    y + 8.0,
                    40.0,
                    24.0,
                    Color::new(1.0, 0.85, 0.4, 0.25),
                );
            }
            u.text(label, tx + 6.0, y + 10.0, 16.0, if on { GOLD } else { DIM });
        }
        let list = e.shop_list();
        if list.is_empty() {
            let msg = if v.tab == ShopTab::Sell {
                "沒有可以賣的東西。"
            } else {
                "今天沒有東西可賣。"
            };
            u.text(msg, x + 40.0, y + 52.0, 14.0, DIM);
        }
        let start = v.cursor.saturating_sub(6);
        for (row, (i, (id, name, price, owned))) in
            list.iter().enumerate().skip(start).take(7).enumerate()
        {
            let ry = y + 48.0 + row as f32 * 26.0;
            let affordable = v.tab == ShopTab::Sell || e.state.player.gold >= *price;
            let c = if i == v.cursor {
                GOLD
            } else if affordable {
                INK
            } else {
                DIM
            };
            if i == v.cursor {
                u.select(x + 8.0, ry - 3.0, w - 16.0, 24.0);
                u.cursor(x + 18.0, ry, 15.0);
            }
            draw_item_icon(
                u,
                icons.get(id),
                e.game.project.items.get(id),
                x + 40.0,
                ry,
                17.0,
            );
            u.text(name, x + 64.0, ry, 15.0, c);
            u.text(&format!("{price} 金"), x + w - 200.0, ry, 15.0, c);
            let owned_color = if *owned > 0 { INK } else { DIM };
            u.text(
                &format!("持有 {owned}"),
                x + w - 100.0,
                ry,
                13.0,
                owned_color,
            );
        }
        if let Some((id, _, _, _)) = list.get(v.cursor) {
            if let Some(item) = e.game.project.items.get(id) {
                // 道具自己有說明就直接用，沒有才用數值組一句
                let mut desc = item.description.clone();
                if desc.is_empty() {
                    let mut parts = Vec::new();
                    if item.heal > 0 {
                        parts.push(format!("回復 {} HP", item.heal));
                    }
                    if item.attack > 0 {
                        parts.push(format!("攻擊 +{}", item.attack));
                    }
                    if item.defense > 0 {
                        parts.push(format!("防禦 +{}", item.defense));
                    }
                    desc = parts.join("　");
                }
                u.text(desc.trim(), x + 16.0, y + h - 28.0, 13.0, DIM);
            }
        }
        let hint = if v.buys {
            "↑↓／點一下 選擇　Enter／再點一下 確定　←→ 買／賣"
        } else {
            "↑↓／點一下 選擇　Enter／再點一下 購買"
        };
        u.text(hint, x + 16.0, y + h + 10.0, 12.0, DIM);
        draw_button(u, SHOP_CLOSE, "離開");
        if let Some(c) = &v.confirm {
            self.draw_confirm(c);
        }
    }

    /// 網頁版：images.json 列出的圖片在背景一張一張下載，遊戲不用等。
    #[cfg(target_arch = "wasm32")]
    async fn start_image_download(&mut self) {
        self.start_audio_download().await;
        let Ok(text) = macroquad::file::load_string("images.json").await else {
            return;
        };
        let Ok(names) = serde_json::from_str::<Vec<String>>(&text) else {
            return;
        };
        if names.is_empty() {
            return;
        }
        crate::log::line(&format!("背景下載 {} 張圖片", names.len()));
        let inbox = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let total = names.len();
        let sink = inbox.clone();
        macroquad::experimental::coroutines::start_coroutine(async move {
            for name in names {
                match macroquad::file::load_file(&format!("images/{name}.png")).await {
                    Ok(bytes) => {
                        if let Ok(mut v) = sink.lock() {
                            v.push((name, bytes));
                        }
                    }
                    Err(e) => crate::log::line(&format!("圖片下載失敗 {name}：{e}")),
                }
            }
        });
        self.image_inbox = Some((inbox, total));
    }

    /// 網頁版：audio.json 列出的音檔（檔名）在背景下載，到了就能播（issue #61）。
    #[cfg(target_arch = "wasm32")]
    async fn start_audio_download(&mut self) {
        let Ok(text) = macroquad::file::load_string("audio.json").await else {
            return;
        };
        let Ok(files) = serde_json::from_str::<Vec<String>>(&text) else {
            return;
        };
        if files.is_empty() {
            return;
        }
        crate::log::line(&format!("背景下載 {} 個音檔", files.len()));
        let inbox: ImageInbox = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = inbox.clone();
        macroquad::experimental::coroutines::start_coroutine(async move {
            for file in files {
                let name = file
                    .rsplit_once('.')
                    .map(|x| x.0)
                    .unwrap_or(&file)
                    .to_string();
                match macroquad::file::load_file(&format!("audio/{file}")).await {
                    Ok(bytes) => {
                        if let Ok(mut v) = sink.lock() {
                            v.push((name, bytes));
                        }
                    }
                    Err(e) => crate::log::line(&format!("音檔下載失敗 {file}：{e}")),
                }
            }
        });
        self.audio_inbox = Some(inbox);
    }

    /// 每幀把背景下載好的圖片交給 assets。
    #[cfg(target_arch = "wasm32")]
    fn receive_images(&mut self) {
        let Some((inbox, total)) = &self.image_inbox else {
            return;
        };
        let got: Vec<_> = inbox
            .lock()
            .map(|mut v| v.drain(..).collect())
            .unwrap_or_default();
        let total = *total;
        if !got.is_empty() {
            self.images_loaded += got.len();
            self.assets.add_embedded(got);
        }
        if self.images_loaded >= total {
            self.image_inbox = None;
        }
    }

    /// 存檔：已有存檔先確認。
    fn ask_save(&mut self) {
        if self.engine.is_none() {
            return;
        }
        self.open_slots(true);
    }

    /// 讀檔：遊戲中先確認（會丟掉還沒存的進度）。
    fn ask_load(&mut self) {
        self.open_slots(false);
    }

    fn toggle_smooth(&mut self) {
        self.assets.smooth = !self.assets.smooth;
        self.assets.clear();
        self.save_settings();
        if let Some(e) = &mut self.engine {
            e.toast(if self.assets.smooth {
                "圖片：平滑放大"
            } else {
                "圖片：原始像素"
            });
        }
    }

    fn system_activate(&mut self, item: SystemItem) {
        match item {
            SystemItem::Save => {
                self.system = None;
                self.ask_save();
            }
            SystemItem::Load => {
                self.system = None;
                self.ask_load();
            }
            SystemItem::Sfx => {
                self.audio.sfx_on = !self.audio.sfx_on;
                self.save_settings();
            }
            SystemItem::Music => {
                self.audio.music_on = !self.audio.music_on;
                self.save_settings();
            }
            SystemItem::Smooth => self.toggle_smooth(),
            SystemItem::Lighting => {
                self.lighting = !self.lighting;
                self.save_settings();
            }
            SystemItem::Perf => self.perf.show = !self.perf.show,
            SystemItem::Snapshot => {
                self.system = None;
                #[cfg(not(target_arch = "wasm32"))]
                self.debug_snapshot();
            }
            SystemItem::Help => self.help = true,
            SystemItem::Close => self.system = None,
        }
    }

    /// 右上角的「設定」按鈕（滑鼠、觸控都能按）。
    fn draw_settings_button(&self) {
        let r = settings_button(self.engine.as_ref().map(|e| &e.mode));
        draw_button(&self.ui, r, "設定");
    }

    fn system_label(&self, item: SystemItem) -> String {
        let onoff = |b: bool| if b { "開" } else { "關" };
        let t = |s: &str| self.ui.tr.t(s);
        match item {
            SystemItem::Save => t("存檔"),
            SystemItem::Load => t("讀檔"),
            SystemItem::Sfx => format!("{}　{}", t("音效"), t(onoff(self.audio.sfx_on))),
            SystemItem::Music => format!("{}　{}", t("背景音樂"), t(onoff(self.audio.music_on))),
            SystemItem::Smooth => format!(
                "{}　{}",
                t("畫面"),
                t(if self.assets.smooth {
                    "平滑"
                } else {
                    "像素"
                })
            ),
            SystemItem::Lighting => format!("{}　{}", t("光影效果"), t(onoff(self.lighting))),
            SystemItem::Perf => format!("{}　{}", t("效能面板"), t(onoff(self.perf.show))),
            SystemItem::Snapshot => t("存除錯快照"),
            SystemItem::Help => t("按鍵說明"),
            SystemItem::Close => t("關閉"),
        }
    }

    fn draw_system(&self, cur: usize) {
        let u = &self.ui;
        let items = system_items();
        u.rect(0.0, 0.0, VW, VH, Color::new(0.0, 0.0, 0.0, 0.45));
        let (x, y, w, h) = system_panel(items.len());
        u.frame(x, y, w, h);
        u.text("系統", x + 16.0, y + 10.0, 16.0, GOLD);
        for (i, item) in items.iter().enumerate() {
            let ry = y + SYSTEM_TOP + i as f32 * SYSTEM_ROW;
            let col = if i == cur { GOLD } else { INK };
            if i == cur {
                u.select(x + 8.0, ry - 2.0, w - 16.0, 22.0);
                u.cursor(x + 14.0, ry, 15.0);
            }
            // 已經翻譯好，直接畫（避免再翻一次）
            let label = self.system_label(*item);
            let px = u.px(16.0);
            u.glyphs.draw(
                &label,
                u.sx(x + 36.0).round(),
                (u.sy(ry) + px as f32 * (15.0 / 16.0) * 0.82).round(),
                px,
                15.0 / 16.0,
                col,
            );
        }
        u.text(
            "↑↓ 選擇　Enter／點一下 切換　Esc 關閉",
            x + 16.0,
            y + h - 22.0,
            11.0,
            DIM,
        );
    }

    /// 畫一個資料化的特效（issue #66）：中心 (x, y)，sc 是大小倍率。
    fn draw_custom_fx(
        &self,
        spec: &rpg_schema::effects::EffectSpec,
        t: f32,
        x: f32,
        y: f32,
        sc: f32,
    ) {
        use rpg_schema::effects::ParticleShape;
        let u = &self.ui;
        let fa = spec.flash_alpha(t);
        if fa > 0.0 {
            u.rect(0.0, 0.0, VW, VH, Color::new(1.0, 1.0, 1.0, fa));
        }
        for p in spec.particles(t, sc) {
            let c = Color::new(p.rgba[0], p.rgba[1], p.rgba[2], p.rgba[3]);
            let (px, py) = (x + p.x, y + p.y);
            match p.shape {
                ParticleShape::Circle => u.circle(px, py, p.size, c),
                ParticleShape::Square => {
                    u.rect(px - p.size, py - p.size, p.size * 2.0, p.size * 2.0, c)
                }
                ParticleShape::Spark => {
                    let (dx, dy) = (p.angle.cos() * p.size, p.angle.sin() * p.size);
                    u.line(px - dx, py - dy, px + dx, py + dy, 2.0, c)
                }
                ParticleShape::Ring => {
                    let n = 24;
                    for i in 0..n {
                        let a0 = i as f32 / n as f32 * std::f32::consts::TAU;
                        let a1 = (i + 1) as f32 / n as f32 * std::f32::consts::TAU;
                        u.line(
                            x + a0.cos() * p.size,
                            y + a0.sin() * p.size * 0.7,
                            x + a1.cos() * p.size,
                            y + a1.sin() * p.size * 0.7,
                            2.0,
                            c,
                        );
                    }
                }
            }
        }
    }

    /// 效能測試用：環境變數 RPG_FX_STRESS 有設定時，每幀在畫面中央播 200 顆粒子的特效。
    fn fx_stress(&self) {
        if std::env::var_os("RPG_FX_STRESS").is_none() {
            return;
        }
        let spec: rpg_schema::effects::EffectSpec = serde_json::from_str(
            r##"{"color":"#ff8800","color2":"#66ccff","count":200,"shape":"spark","motion":"spiral","seconds":1.5,"spread":160}"##,
        )
        .expect("固定的特效參數");
        self.draw_custom_fx(&spec, self.time % spec.seconds(), VW / 2.0, VH / 2.0, 1.0);
    }

    /// 技能特效（內建 0.7 秒，自訂的照參數）：依種類畫在敵人或隊員那一列上。
    fn draw_skill_fx(&mut self) {
        let Some((fx, t0)) = &self.fx else {
            return;
        };
        let custom = self
            .project
            .as_ref()
            .and_then(|p| p.config.effects.get(&fx.style))
            .cloned();
        let dur = custom.as_ref().map(|c| c.seconds()).unwrap_or(0.7);
        let t = self.time - t0;
        if t > dur {
            self.fx = None;
            return;
        }
        let k = t / dur;
        let u = &self.ui;
        let (nf, grid) = match self.engine.as_ref().map(|e| &e.mode) {
            Some(Mode::Battle(b)) => (b.enemies.len(), b.grid.clone()),
            _ => (1, None),
        };
        let targets: Vec<(f32, f32, f32)> = if fx.on_enemy {
            let list: Vec<usize> = if fx.members.is_empty() {
                (0..nf).collect()
            } else {
                fx.members.clone()
            };
            list.iter()
                .map(|&k| match &grid {
                    Some(g) => {
                        let (x, y, c) = field_cell(g, g.foes[k]);
                        (x + c / 2.0, y + c / 2.0, c / 80.0)
                    }
                    None => {
                        let (cx, size) = foe_slot(nf, k);
                        (cx, 212.0 - size * 0.5, size / 128.0)
                    }
                })
                .collect()
        } else {
            fx.members
                .iter()
                .map(|&i| {
                    match grid
                        .as_ref()
                        .and_then(|g| g.members.get(i).map(|p| (g, *p)))
                    {
                        Some((g, p)) => {
                            let (x, y, c) = field_cell(g, p);
                            (x + c / 2.0, y + c / 2.0, c / 80.0)
                        }
                        None => (150.0, PARTY_Y + 8.0 + i as f32 * PARTY_ROW, 0.6),
                    }
                })
                .collect()
        };
        let fade = 1.0 - k;
        if let Some(spec) = &custom {
            for (x, y, sc) in targets {
                self.draw_custom_fx(spec, t, x, y, sc);
            }
            return;
        }
        for (x, y, sc) in targets {
            match fx.style.as_str() {
                "fire" => {
                    // 火球爆開：一圈圈擴散的火焰與往上飄的火星
                    for r in 0..3 {
                        let rr = (k * 70.0 + r as f32 * 12.0) * sc;
                        u.circle(
                            x,
                            y,
                            rr,
                            Color::new(1.0, 0.45 + r as f32 * 0.15, 0.1, 0.35 * fade),
                        );
                    }
                    u.circle(
                        x,
                        y,
                        22.0 * sc * (1.0 - k * 0.5),
                        Color::new(1.0, 0.9, 0.5, 0.7 * fade),
                    );
                    for i in 0..16 {
                        let a = i as f32 * 0.39;
                        let px = x + a.cos() * k * 80.0 * sc;
                        let py = y + a.sin() * k * 50.0 * sc - k * 30.0;
                        u.rect(
                            px - 2.0,
                            py - 2.0,
                            4.0,
                            4.0,
                            Color::new(1.0, 0.7, 0.2, fade),
                        );
                    }
                }
                "ice" => {
                    // 冰晶從四周收攏，最後白光一閃
                    for i in 0..12 {
                        let a = i as f32 * 0.52;
                        let d = (1.0 - k) * 70.0 * sc + 6.0;
                        let px = x + a.cos() * d;
                        let py = y + a.sin() * d * 0.7;
                        u.rect(
                            px - 3.0,
                            py - 6.0,
                            6.0,
                            12.0,
                            Color::new(0.7, 0.9, 1.0, 0.9 * fade),
                        );
                    }
                    if k > 0.6 {
                        u.circle(x, y, 40.0 * sc, Color::new(0.9, 0.97, 1.0, (1.0 - k) * 1.5));
                    }
                }
                "thunder" => {
                    // 閃電從上方劈下（鋸齒線），閃兩下
                    let on = (t * 20.0).sin() > -0.2;
                    if on {
                        let mut px = x;
                        let mut py = y - 120.0 * sc;
                        for i in 0..6 {
                            let nx = x + if i % 2 == 0 { 14.0 } else { -14.0 } * sc;
                            let ny = py + 20.0 * sc;
                            u.line(px, py, nx, ny, 3.0, Color::new(1.0, 1.0, 0.5, fade));
                            px = nx;
                            py = ny;
                        }
                        u.circle(x, y, 26.0 * sc, Color::new(1.0, 1.0, 0.7, 0.4 * fade));
                    }
                }
                "poison" => {
                    // 紫色毒粉往上飄散
                    for i in 0..18 {
                        let a = i as f32 * 1.7;
                        let px = x + a.sin() * 50.0 * sc + (t * 6.0 + i as f32).sin() * 6.0;
                        let py = y + 20.0 * sc - ((k + i as f32 * 0.05) % 1.0) * 70.0 * sc;
                        u.circle(
                            px,
                            py,
                            4.0 + (i % 3) as f32,
                            Color::new(0.7, 0.3, 0.9, 0.7 * fade),
                        );
                    }
                }
                "heal" => {
                    // 綠色光點往上升，底下一圈柔光
                    u.circle(x, y, 30.0 * sc, Color::new(0.4, 1.0, 0.5, 0.25 * fade));
                    for i in 0..14 {
                        let px = x + (i as f32 * 2.3).sin() * 40.0 * sc;
                        let py = y + 10.0 - ((k * 1.3 + i as f32 * 0.07) % 1.0) * 60.0;
                        u.rect(
                            px - 2.0,
                            py - 2.0,
                            4.0,
                            4.0,
                            Color::new(0.6, 1.0, 0.6, fade),
                        );
                    }
                }
                _ => {
                    // 斬擊：一道斜向白光劃過
                    let len = 120.0 * sc;
                    let p0 = (x - len / 2.0, y - len / 2.0);
                    let e = (k * 2.0).min(1.0);
                    let p1 = (p0.0 + len * e, p0.1 + len * e);
                    u.line(
                        p0.0,
                        p0.1,
                        p1.0,
                        p1.1,
                        9.0,
                        Color::new(1.0, 0.95, 0.7, 0.5 * fade),
                    );
                    u.line(p0.0, p0.1, p1.0, p1.1, 4.0, Color::new(1.0, 1.0, 1.0, fade));
                    u.line(
                        p0.0 + 8.0,
                        p0.1 - 8.0,
                        p1.0 + 8.0,
                        p1.1 - 8.0,
                        2.0,
                        Color::new(1.0, 0.9, 0.6, fade),
                    );
                    if k < 0.3 {
                        u.circle(
                            x,
                            y,
                            30.0 * sc,
                            Color::new(1.0, 1.0, 1.0, 0.4 * (1.0 - k / 0.3)),
                        );
                    }
                }
            }
        }
    }

    /// 任務完成演出：標題放大彈出、閃光粒子、獎勵一行一行出現。
    fn draw_celebration(&self, c: &rpg_core::Celebration, t: f32) {
        let u = &self.ui;
        u.rect(
            0.0,
            0.0,
            VW,
            VH,
            Color::new(0.0, 0.0, 0.0, (t * 2.0).min(0.55)),
        );
        let (cx, cy) = (VW / 2.0, 120.0);
        // 閃光粒子：從標題往外散開、閃爍淡出
        for i in 0..48 {
            let a = i as f32 * 2.399_963;
            let speed = 50.0 + (i % 7) as f32 * 18.0;
            let life = (t * 0.8 + (i % 5) as f32 * 0.07).fract();
            let r = life * speed * 1.6;
            let x = cx + a.cos() * r * 1.6;
            let y = cy + a.sin() * r * 0.9;
            let alpha = (1.0 - life) * (0.6 + 0.4 * ((t * 12.0 + i as f32).sin()));
            let col = if i % 3 == 0 {
                Color::new(1.0, 1.0, 1.0, alpha)
            } else {
                Color::new(1.0, 0.84, 0.35, alpha)
            };
            let sz = 3.0 + (i % 3) as f32 * 1.5;
            u.rect(x - sz / 2.0, y - sz / 2.0, sz, sz, col);
        }
        // 標題：0.25 秒內從大縮到正常（輕微回彈）
        let k = (t / 0.25).min(1.0);
        let size = 34.0 * (1.0 + (1.0 - k) * 0.8 + (k * std::f32::consts::PI).sin() * 0.08);
        let title = u.tr.t("任務完成！");
        let w = u.measure_raw(&title, size);
        u.text_shadow(&title, cx - w / 2.0, cy - size / 2.0, size, GOLD);
        let name = format!("「{}」", u.tr.t(&c.quest));
        let nw = u.measure_raw(&name, 18.0);
        u.text_shadow(&name, cx - nw / 2.0, cy + 30.0, 18.0, INK);
        // 獎勵：每 0.25 秒出現一行
        let h = 24.0 + c.rewards.len() as f32 * 24.0;
        if !c.rewards.is_empty() {
            let (bw, bx, by) = (260.0, cx - 130.0, cy + 64.0);
            u.frame(bx, by, bw, h);
            for (i, r) in c.rewards.iter().enumerate() {
                if t < 0.3 + i as f32 * 0.25 {
                    break;
                }
                let line = u.tr.t(r);
                let lw = u.measure_raw(&line, 16.0);
                u.text(&line, cx - lw / 2.0, by + 12.0 + i as f32 * 24.0, 16.0, INK);
            }
        }
        if t > 0.5 && (self.time * 3.0).sin() > -0.3 {
            let hint = u.tr.t("按任意鍵繼續");
            let hw = u.measure_raw(&hint, 12.0);
            u.text(&hint, cx - hw / 2.0, VH - 40.0, 12.0, DIM);
        }
    }

    /// 對話這一句是不是已經逐字顯示完了。
    fn dialogue_typed(&self, e: &Engine) -> bool {
        let Mode::Dialogue(v) = &e.mode else {
            return true;
        };
        if format!("{}#{}", v.dialogue, v.line) != self.typing.0 {
            return false;
        }
        let text = e.dialogue_line().map(|(_, t)| t).unwrap_or_default();
        let units = rich_units(&self.ui.tr.t(&text));
        revealed(
            &units,
            self.time - self.typing.1,
            self.typing.2,
            self.ui.theme.text_cps,
        ) >= units.len()
    }

    /// 滑鼠或手機點在對話選項、訊息、商店、選單、輸入畫面上：換成按鍵。
    /// 列表類的第一下只移動游標（看得到說明），點已經選著的那項才確定。
    fn mode_click(&self, e: &Engine, p: Vec2) -> Vec<Input> {
        let u = &self.ui;
        match &e.mode {
            Mode::Dialogue(v) => {
                if !self.dialogue_typed(e) || !e.dialogue_showing_choices() {
                    return vec![Input::Confirm];
                }
                let top = u.theme.dialogue_top;
                let y = if top { 34.0 } else { 254.0 };
                let labels: Vec<&str> = v.choices.iter().map(|c| c.label.as_str()).collect();
                let (cx, cy, cw, _) = choice_box(u, &labels, (y, 96.0), top);
                match row_at(p, cx, cw, cy + 8.0 - 2.0, 26.0, labels.len()) {
                    Some(i) => {
                        let mut v2 = cycle_to(v.cursor, i, labels.len(), Input::Down);
                        v2.push(Input::Confirm);
                        v2
                    }
                    None => Vec::new(),
                }
            }
            Mode::Message(m) => {
                if let Some(c) = &m.confirm {
                    return confirm_click(u, c, p);
                }
                if m.choices.is_empty() {
                    return vec![Input::Confirm];
                }
                let labels: Vec<&str> = m.choices.iter().map(|c| c.as_str()).collect();
                let (cx, cy, cw, _) = choice_box(u, &labels, (254.0, 96.0), false);
                match row_at(p, cx, cw, cy + 8.0 - 2.0, 26.0, labels.len()) {
                    Some(i) => {
                        let mut v2 = cycle_to(m.cursor, i, labels.len(), Input::Down);
                        v2.push(Input::Confirm);
                        v2
                    }
                    None => Vec::new(),
                }
            }
            Mode::Shop(v) => {
                if let Some(c) = &v.confirm {
                    return confirm_click(u, c, p);
                }
                let (x, y, w, _) = SHOP_PANEL;
                if in_rect(p, SHOP_CLOSE) || !in_rect(p, SHOP_PANEL) {
                    return vec![Input::Cancel];
                }
                // 買／賣分頁
                if v.buys {
                    for (i, tab) in [ShopTab::Buy, ShopTab::Sell].iter().enumerate() {
                        let tx = x + 140.0 + i as f32 * 60.0;
                        if in_rect(p, (tx - 8.0, y + 4.0, 48.0, 30.0)) {
                            return if *tab == v.tab {
                                Vec::new()
                            } else {
                                vec![Input::Right]
                            };
                        }
                    }
                }
                let n = e.shop_list().len();
                let start = v.cursor.saturating_sub(6);
                let rows = n.saturating_sub(start).min(7);
                match row_at(p, x, w, y + 48.0 - 2.0, 26.0, rows) {
                    Some(r) if start + r == v.cursor => vec![Input::Confirm],
                    Some(r) => cycle_to(v.cursor, start + r, n, Input::Down),
                    None => Vec::new(),
                }
            }
            Mode::Menu(m) => {
                if let Some(c) = &m.confirm {
                    return confirm_click(u, c, p);
                }
                if in_rect(p, MENU_CLOSE) {
                    return vec![Input::Cancel];
                }
                if !MENU_PANELS.iter().any(|r| in_rect(p, *r)) {
                    return vec![Input::Cancel];
                }
                // 換隊員：點「◀ 1/2 ▶」的左半或右半
                if e.member_count() > 1 && in_rect(p, (140.0, 22.0, 78.0, 28.0)) {
                    return vec![if p.x < 179.0 {
                        Input::Left
                    } else {
                        Input::Right
                    }];
                }
                let n = e.inventory_list_of(m.member).len();
                let start = m.cursor.saturating_sub(5);
                let rows = n.saturating_sub(start).min(6);
                match row_at(p, 232.0, 388.0, 52.0 - 2.0, 24.0, rows) {
                    Some(r) if start + r == m.cursor => vec![Input::Confirm],
                    Some(r) => cycle_to(m.cursor, start + r, n, Input::Down),
                    None => Vec::new(),
                }
            }
            Mode::NameInput(v) => {
                let keys = v.keys();
                let n = keys.len();
                let ns = v.suggestions.len();
                let (x, y, w, h) = (60.0, 40.0, VW - 120.0, 280.0);
                let mut sx = x + 20.0;
                let hit = keys.iter().enumerate().position(|(i, k)| match k {
                    rpg_core::NameKey::Suggest(name) => {
                        let tw = u.measure_raw(name, 14.0);
                        let r = (sx - 4.0, y + 80.0, tw + 20.0, 24.0);
                        sx += tw + 30.0;
                        in_rect(p, r)
                    }
                    rpg_core::NameKey::Char(_) => {
                        let j = i - ns;
                        let gx = x + 24.0 + (j % rpg_core::NAME_COLS) as f32 * 30.0;
                        let gy = y + 110.0 + (j / rpg_core::NAME_COLS) as f32 * 26.0;
                        in_rect(p, (gx - 7.0, gy - 4.0, 30.0, 26.0))
                    }
                    rpg_core::NameKey::Delete => {
                        in_rect(p, (x + w - 176.0, y + h - 42.0, 70.0, 32.0))
                    }
                    rpg_core::NameKey::Done => in_rect(p, (x + w - 96.0, y + h - 42.0, 70.0, 32.0)),
                });
                match hit {
                    Some(i) => {
                        let mut v2 = cycle_to(v.cursor, i, n, Input::Right);
                        v2.push(Input::Confirm);
                        v2
                    }
                    None => Vec::new(),
                }
            }
            Mode::NumberInput(v) => {
                let (bx, by, bw, bh) = number_box(v.digits.len());
                let [ok, cancel] = number_buttons(v.digits.len());
                if in_rect(p, ok) {
                    return vec![Input::Confirm];
                }
                if in_rect(p, cancel) || !in_rect(p, (bx, by, bw, bh)) {
                    return vec![Input::Cancel];
                }
                for i in 0..v.digits.len() {
                    let dx = bx + (bw - v.digits.len() as f32 * 34.0) / 2.0 + i as f32 * 34.0;
                    if p.x >= dx - 5.0 && p.x < dx + 29.0 && p.y >= by + 18.0 && p.y < by + 88.0 {
                        let mut v2 = cycle_to(v.cursor, i, v.digits.len(), Input::Right);
                        // 點數字上半加一、下半減一
                        v2.push(if p.y < by + 55.0 {
                            Input::Up
                        } else {
                            Input::Down
                        });
                        return v2;
                    }
                }
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn draw_help(&self) {
        let u = &self.ui;
        u.rect(0.0, 0.0, VW, VH, Color::new(0.0, 0.0, 0.0, 0.55));
        let (x, y, w, h) = (90.0, 34.0, VW - 180.0, VH - 68.0);
        u.frame(x, y, w, h);
        u.text("按鍵說明", x + 16.0, y + 10.0, 16.0, GOLD);
        for (i, line) in HELP_LINES.iter().enumerate() {
            u.text(line, x + 20.0, y + 38.0 + i as f32 * 20.0, 13.0, INK);
        }
        u.text("按任意鍵關閉", x + 16.0, y + h - 22.0, 11.0, DIM);
    }

    /// 選單與商店動作前的「是／否」確認框（畫在畫面中央）。
    fn draw_confirm(&self, c: &rpg_core::ConfirmBox) {
        let u = &self.ui;
        u.rect(0.0, 0.0, VW, VH, Color::new(0.0, 0.0, 0.0, 0.35));
        let ((x, y, w, h), lines, buttons) = confirm_layout(u, c);
        u.frame(x, y, w, h);
        for (i, l) in lines.iter().enumerate() {
            u.text(l, x + 16.0, y + 14.0 + i as f32 * 22.0, 16.0, INK);
        }
        for (i, label) in rpg_core::CONFIRM_CHOICES.iter().enumerate() {
            let (cx, cy) = (buttons[i].x, buttons[i].y);
            let col = if i == c.cursor { GOLD } else { INK };
            if i == c.cursor {
                u.cursor(cx, cy, 16.0);
            }
            u.text(label, cx + 22.0, cy, 16.0, col);
        }
    }

    /// 選單、商店列表裡道具的小圖示（道具有寫 sprite 就用它，沒有就依種類挑內建圖示）。
    fn item_icons(&mut self) -> HashMap<String, Sprite> {
        let Some(e) = &self.engine else {
            return HashMap::new();
        };
        let ids: Vec<String> = match &e.mode {
            Mode::Menu(m) => e
                .inventory_list_of(m.member)
                .into_iter()
                .map(|x| x.0)
                .collect(),
            Mode::Shop(_) => e.shop_list().into_iter().map(|x| x.0).collect(),
            _ => Vec::new(),
        };
        let names: Vec<(String, String)> = ids
            .into_iter()
            .filter_map(|id| {
                let n = item_icon_name(e.game.project.items.get(&id)?)?;
                Some((id, n))
            })
            .collect();
        names
            .into_iter()
            .map(|(id, n)| (id, self.assets.get(&n)))
            .filter(|(_, sp)| !matches!(sp, Sprite::Placeholder(..)))
            .collect()
    }

    fn draw_menu(&mut self) {
        let icons = self.item_icons();
        let Some(e) = &self.engine else {
            return;
        };
        let Mode::Menu(m) = &e.mode else {
            return;
        };
        let who = m.member.min(e.member_count() - 1);
        let face = self.assets.get(&e.member(who).sprite);
        let u = &self.ui;
        u.rect(0.0, 0.0, VW, VH, Color::new(0.0, 0.0, 0.0, 0.45));
        // 狀態
        u.frame(20.0, 20.0, 200.0, 190.0);
        let count = e.member_count();
        let p = e.member(who);
        u.rect(32.0, 31.0, 34.0, 34.0, Color::new(0.0, 0.0, 0.0, 0.35));
        draw_portrait(u, &face, true, 33.0, 32.0, 32.0);
        let name_w = if count > 1 { 72.0 } else { 130.0 };
        u.text(&p.name, 74.0, 29.0, u.fit(&p.name, 17.0, name_w), GOLD);
        if count > 1 {
            u.text(
                &format!("◀ {}/{} ▶", who + 1, count),
                150.0,
                32.0,
                12.0,
                DIM,
            );
        }
        // 裝備欄位（issue #55）：武器、身體一定顯示，其他欄位專案有用到才顯示
        use rpg_schema::model::EquipSlot;
        let used: std::collections::BTreeSet<EquipSlot> = e
            .game
            .project
            .items
            .values()
            .filter_map(|it| it.equip_slot())
            .collect();
        let gear_rows: Vec<String> = EquipSlot::ALL
            .iter()
            .filter(|s| {
                matches!(s, EquipSlot::Weapon | EquipSlot::Body)
                    || used.contains(s)
                    || e.equipped(who, **s).is_some()
            })
            .map(|&s| {
                let name = e
                    .equipped(who, s)
                    .map(|w| e.game.item_name(w).to_string())
                    .unwrap_or_else(|| "（無）".into());
                let label = match s {
                    EquipSlot::Body => "防具",
                    other => other.label(),
                };
                format!("{label}　{name}")
            })
            .collect();
        let exp_next = e.game.project.config.growth.exp_per_level.max(1) * p.level as i64;
        let mut sub = format!("Lv {}", p.level);
        if let Some(c) = e.class_of(who) {
            sub = format!("{sub}　{}", u.tr.t(&c.name));
        }
        u.text(&sub, 74.0, 51.0, u.fit(&sub, 12.0, 132.0), DIM);
        // HP、MP、經驗：名稱、長條、數字
        let mut stats = vec![("HP", p.hp, p.max_hp, GREEN)];
        if p.max_mp > 0 {
            stats.push(("MP", p.mp, p.max_mp, BLUE_MP));
        }
        stats.push(("EXP", p.exp, exp_next, EXP_COLOR));
        for (i, (label, now, max, color)) in stats.into_iter().enumerate() {
            let cy = 78.0 + i as f32 * 14.0;
            let num = format!("{now}/{max}");
            u.text_mid(label, 34.0, cy, 11.0, DIM, 0.0);
            u.bar(
                62.0,
                cy - 3.5,
                80.0,
                7.0,
                now as f32 / max.max(1) as f32,
                color,
            );
            u.text_mid(&num, 206.0, cy, u.fit(&num, 11.0, 58.0), INK, 1.0);
        }
        u.rect(32.0, 117.0, 176.0, 1.0, RULE);
        // 其他數值：名稱靠左、內容靠右；裝備欄位多就縮小行距與字級，不要超出框
        let mut rows = vec![
            format!("攻擊　{}", e.attack_of(who)),
            format!("防禦　{}", e.defense_of(who)),
        ];
        rows.extend(gear_rows);
        rows.push(format!("金錢　{}", e.state.player.gold));
        let gap = (82.0 / rows.len() as f32).min(15.0);
        let size = (gap - 1.0).min(12.0);
        for (i, r) in rows.iter().enumerate() {
            let cy = 121.0 + (i as f32 + 0.5) * gap;
            let line = u.tr.t(r);
            let (label, value) = split_label(&line);
            u.text_mid(label, 34.0, cy, size, DIM, 0.0);
            let room = 166.0 - u.measure(label, size);
            let color = if i + 1 == rows.len() { GOLD } else { INK };
            u.text_mid(value, 206.0, cy, u.fit(value, size, room), color, 1.0);
        }
        // 道具
        u.frame(232.0, 20.0, 388.0, 190.0);
        u.text("道具", 246.0, 28.0, 15.0, GOLD);
        u.rect(246.0, 47.0, 360.0, 1.0, RULE);
        let list = e.inventory_list_of(who);
        if list.is_empty() {
            u.text("（空）", 262.0, 54.0, 14.0, DIM);
        }
        let start = m.cursor.saturating_sub(5);
        for (row, (i, (id, name, n, equipped))) in
            list.iter().enumerate().skip(start).take(6).enumerate()
        {
            let y = 52.0 + row as f32 * 24.0;
            let c = if i == m.cursor { GOLD } else { INK };
            if i == m.cursor {
                u.select(240.0, y - 3.0, 372.0, 21.0);
                u.cursor(244.0, y, 14.0);
            }
            // 穿在別的隊員身上時，標出是誰
            let tag = if *equipped {
                u.tr.t("【裝備中】")
            } else {
                let names: Vec<String> = e
                    .wearers(id)
                    .into_iter()
                    .map(|i| u.tr.t(&e.member(i).name))
                    .collect();
                if names.is_empty() {
                    String::new()
                } else {
                    u.tr.t(&format!("【{}裝備中】", names.join("、")))
                }
            };
            draw_item_icon(
                u,
                icons.get(id),
                e.game.project.items.get(id),
                262.0,
                y,
                16.0,
            );
            u.text(&format!("{}{tag}", u.tr.t(name)), 284.0, y, 14.0, c);
            u.text(&format!("×{n}"), 560.0, y, 14.0, c);
        }
        if let Some((id, _, _, _)) = list.get(m.cursor) {
            if let Some(item) = e.game.project.items.get(id) {
                if !item.description.is_empty() {
                    u.text(&item.description, 246.0, 186.0, 12.0, DIM);
                }
            }
        }
        // 任務
        u.frame(20.0, 220.0, 600.0, 110.0);
        u.text("任務", 34.0, 228.0, 15.0, GOLD);
        u.rect(34.0, 247.0, 572.0, 1.0, RULE);
        let quests = e.quest_list();
        if quests.is_empty() {
            u.text("目前沒有任務。和村裡的人說說話吧。", 46.0, 252.0, 13.0, DIM);
        }
        let skills = e.skills_of(who);
        let shown = if skills.is_empty() { 3 } else { 2 };
        if !skills.is_empty() {
            let names: Vec<String> = skills
                .iter()
                .map(|(_, s)| format!("{}（MP {}）", u.tr.t(&s.name), s.mp))
                .collect();
            u.text(
                &format!("{}{}", u.tr.t("技能："), names.join("、")),
                46.0,
                300.0,
                13.0,
                BLUE_MP,
            );
        }
        for (i, (name, st, prog)) in quests.iter().take(shown).enumerate() {
            let y = 252.0 + i as f32 * 24.0;
            let c = if *st == QuestState::Done { DIM } else { INK };
            u.text(
                &format!("{name}（{}）　{prog}", st.label()),
                46.0,
                y,
                13.0,
                c,
            );
        }
        let hint = if count > 1 {
            "↑↓ 選擇　Enter 使用／裝備　←→ 換隊員（也可以用點的）"
        } else {
            "↑↓ 選擇　Enter 使用／裝備（也可以用點的）"
        };
        u.text(hint, 24.0, 338.0, 12.0, DIM);
        draw_button(u, MENU_CLOSE, "關閉");
        if let Some(c) = &m.confirm {
            self.draw_confirm(c);
        }
    }

    /// 側視戰鬥的隊伍（issue #52）：站在右邊面向左；輪到的人往前一步，受傷會晃，倒下躺平變淡。
    fn draw_side_party(&mut self, b: &rpg_core::battle::Battle) {
        let Some(e) = &self.engine else {
            return;
        };
        let members: Vec<(String, bool)> = std::iter::once(&e.state.player)
            .chain(e.state.party.iter().map(|m| &m.stats))
            .map(|p| (p.sprite.clone(), p.hp > 0))
            .collect();
        let choosing = matches!(
            b.phase,
            BattlePhase::Command | BattlePhase::Skills | BattlePhase::Items | BattlePhase::Target
        );
        for (i, (sprite, alive)) in members.iter().enumerate() {
            let spr = self.assets.get(sprite);
            let mut x = 500.0 + i as f32 * 26.0;
            let foot = 196.0 + i as f32 * 22.0;
            let acting = b.actor == i && (choosing || self.enemy_flash > 0.0);
            if acting && *alive {
                x -= 22.0;
            }
            if self.player_flash > 0.0 && self.hurt_row == i {
                x += (self.time * 60.0).sin() * 4.0;
            }
            let u = &self.ui;
            draw_ellipse(
                u.sx(x + T / 2.0),
                u.sy(foot - 2.0),
                T * 0.4 * u.scale,
                6.0 * u.scale,
                0.0,
                Color::new(0.0, 0.0, 0.0, 0.3),
            );
            let tint = if *alive {
                WHITE
            } else {
                Color::new(0.6, 0.6, 0.7, 0.5)
            };
            match &spr {
                Sprite::Sheet(tex, f, _) => {
                    let (w, h, bottom) = if f.x <= 16.0 {
                        (T, 2.0 * T, foot + 2.0)
                    } else {
                        let (w, h) = (*f / self.assets.tile_size() as f32 * T).into();
                        (w, h, foot + h * 2.0 / 64.0 - 4.0)
                    };
                    // 倒下：面向下、往下沉一點
                    let (row, sink) = if *alive {
                        (facing_row(Facing::Left), 0.0)
                    } else {
                        (0, 8.0)
                    };
                    let col = if acting && *alive {
                        ((self.time * 8.0) as usize) % 4
                    } else {
                        0
                    };
                    u.sheet_frame(
                        tex,
                        *f,
                        row,
                        col,
                        x + (T - w) / 2.0,
                        bottom + sink,
                        w,
                        h,
                        tint,
                        1.0,
                    );
                }
                other => u.sprite(other, x, foot - T, T, T, tint),
            }
        }
    }

    /// 戰鬥背景：內建五種用圖塊拼出來，其他名稱當成專案圖片鋪滿畫面。
    fn draw_battle_bg(&mut self, kind: &str) {
        let (top, bottom, ground, horizon): (Color, Color, &str, Option<&str>) = match kind {
            "forest" => (
                Color::new(0.10, 0.22, 0.16, 1.0),
                Color::new(0.20, 0.38, 0.26, 1.0),
                "grass",
                Some("tree"),
            ),
            "cave" => (
                Color::new(0.05, 0.05, 0.08, 1.0),
                Color::new(0.16, 0.14, 0.18, 1.0),
                "floor_stone",
                Some("wall"),
            ),
            "shore" => (
                Color::new(0.35, 0.60, 0.85, 1.0),
                Color::new(0.65, 0.82, 0.95, 1.0),
                "sand",
                Some("water"),
            ),
            "town" => (
                Color::new(0.40, 0.62, 0.88, 1.0),
                Color::new(0.75, 0.86, 0.95, 1.0),
                "dirt",
                Some("wall"),
            ),
            "grass" => (
                Color::new(0.38, 0.62, 0.90, 1.0),
                Color::new(0.72, 0.86, 0.96, 1.0),
                "grass",
                None,
            ),
            other => {
                // 專案圖片：等比例鋪滿
                let spr = self.assets.get(other);
                if let Sprite::Texture(_, size) = &spr {
                    let s = (VW / size.x).max(VH / size.y);
                    let (w, h) = (size.x * s, size.y * s);
                    self.ui
                        .sprite(&spr, (VW - w) / 2.0, (VH - h) / 2.0, w, h, WHITE);
                    return;
                }
                return self.draw_battle_bg("grass");
            }
        };
        let u = &self.ui;
        for i in 0..10 {
            let f = i as f32 / 10.0;
            let c = Color::new(
                top.r + (bottom.r - top.r) * f,
                top.g + (bottom.g - top.g) * f,
                top.b + (bottom.b - top.b) * f,
                1.0,
            );
            u.rect(0.0, i as f32 * 20.0, VW, 20.0, c);
        }
        let g = self.assets.get(ground);
        let mut y = 200.0;
        while y < VH {
            let mut x = 0.0;
            while x < VW {
                self.ui.sprite(&g, x, y, T, T, WHITE);
                x += T;
            }
            y += T;
        }
        if let Some(h) = horizon {
            let spr = self.assets.get(h);
            match h {
                "tree" => {
                    let (w, hh): (f32, f32) = match &spr {
                        Sprite::Texture(_, size) => (*size / self.assets.tile_px(*size) * T).into(),
                        _ => (T, T),
                    };
                    let mut x = -w * 0.3;
                    let mut k = 0;
                    while x < VW {
                        let lift = if k % 2 == 0 { 0.0 } else { 14.0 };
                        self.ui.sprite(&spr, x, 206.0 - hh - lift, w, hh, WHITE);
                        x += w * 0.7;
                        k += 1;
                    }
                }
                "water" => {
                    let mut x = 0.0;
                    while x < VW {
                        self.ui.sprite(&spr, x, 168.0, T, T, WHITE);
                        x += T;
                    }
                }
                _ => {
                    // 牆：上半部疊滿（洞窟）或一排（城鎮）
                    let rows = if kind == "cave" { 7 } else { 2 };
                    for r in 0..rows {
                        let mut x = 0.0;
                        while x < VW {
                            self.ui
                                .sprite(&spr, x, 200.0 - T * (r + 1) as f32, T, T, WHITE);
                            x += T;
                        }
                    }
                }
            }
        }
        self.ui
            .rect(0.0, 200.0, VW, 160.0, Color::new(0.0, 0.0, 0.0, 0.18));
    }

    fn draw_battle(&mut self) {
        let Some(e) = &self.engine else {
            return;
        };
        let Mode::Battle(b) = &e.mode else {
            return;
        };
        let b = b.clone();
        let items = battle_items(e);
        // 背景（issue #52）
        let bg = battle_background(e, &b.encounter);
        self.draw_battle_bg(&bg);
        if b.grid.is_none() && side_view() {
            self.draw_side_party(&b);
        }
        // 時間制戰鬥（issue #53）：接下來的行動順序
        if b.time && b.grid.is_none() {
            if let Some(e) = &self.engine {
                let names: Vec<String> = b
                    .time_order(e, 6)
                    .into_iter()
                    .map(|t| match t {
                        rpg_core::battle::Turn::Member(i) => e.member(i).name.clone(),
                        rpg_core::battle::Turn::Foe(k) => b.enemies[k].name.clone(),
                    })
                    .collect();
                let line = format!("行動順序：{}", names.join(" → "));
                let u = &self.ui;
                let w = u.measure_raw(&u.tr.t(&line), 11.0) + 16.0;
                u.rect(8.0, 184.0, w, 18.0, Color::new(0.0, 0.0, 0.0, 0.5));
                u.text(&line, 16.0, 186.0, 11.0, INK);
            }
        }
        let Some(e) = &self.engine else {
            return;
        };
        let u = &self.ui;
        if let Some(g) = &b.grid {
            let flash = (
                self.enemy_flash > 0.0,
                self.player_flash > 0.0,
                self.hurt_row,
            );
            draw_field(u, &mut self.assets, e, &b, g, self.time, flash);
        } else {
            // 敵人：一到四隻並排
            let nf = b.enemies.len().max(1);
            let sprites: Vec<_> = b
                .enemies
                .iter()
                .map(|f| self.assets.get(&f.sprite))
                .collect();
            let u = &self.ui;
            let targeting = b.phase == BattlePhase::Target;
            let picked = if targeting { b.target() } else { None };
            for (k, f) in b.enemies.iter().enumerate() {
                let (cx, size) = foe_slot(nf, k);
                let slot_w = foe_slot_width(nf);
                let alive = f.hp > 0;
                if alive || !b.messages.is_empty() {
                    draw_ellipse(
                        u.sx(cx),
                        u.sy(208.0),
                        size * 0.7 * u.scale,
                        16.0 * u.scale,
                        0.0,
                        Color::new(0.0, 0.0, 0.0, 0.35),
                    );
                }
                let hit = self.enemy_flash > 0.0 && b.enemy_hurt == k;
                let bob = (self.time * 3.0 + k as f32 * 1.3).sin() * 4.0;
                let shake = if hit {
                    (self.time * 60.0).sin() * 5.0
                } else {
                    0.0
                };
                let tint = if hit && (self.time * 30.0).sin() > 0.0 {
                    Color::new(1.0, 1.0, 1.0, 0.35)
                } else {
                    WHITE
                };
                if alive || (!b.messages.is_empty() && b.enemy_hurt == k) {
                    let alpha = if alive { 1.0 } else { 0.4 };
                    u.sprite(
                        &sprites[k],
                        cx - size / 2.0 + shake,
                        212.0 - size + bob,
                        size,
                        size,
                        Color::new(tint.r, tint.g, tint.b, tint.a * alpha),
                    );
                }
                if !alive {
                    continue;
                }
                // 框不要蓋到右上角的「設定」按鈕
                let fw = (slot_w - 8.0).min(220.0);
                u.frame(cx - fw / 2.0, 20.0, fw, 44.0);
                let name_col = if picked == Some(k) { GOLD } else { INK };
                let name_size = if nf > 2 { 13.0 } else { 15.0 };
                u.text_center(&f.name, cx, 27.0, name_size, name_col);
                let tag_x = cx + u.measure(&f.name, name_size) / 2.0 + 4.0;
                draw_status_tags(u, &f.status, tag_x, 28.0);
                u.bar(
                    cx - fw / 2.0 + 20.0,
                    47.0,
                    fw - 40.0,
                    10.0,
                    f.hp as f32 / f.max_hp.max(1) as f32,
                    RED,
                );
                if picked == Some(k) {
                    let y = 212.0 - size * 0.8 - 14.0 + (self.time * 6.0).sin() * 3.0;
                    u.cursor_down(cx, y, 16.0);
                }
                // 下一招預告
                if let Some(it) = &f.intent {
                    let mut notes: Vec<&str> = Vec::new();
                    if it.all {
                        notes.push("全體");
                    }
                    if it.heal {
                        notes.push("回復");
                    }
                    if let Some(s) = it.inflict {
                        notes.push(s.name());
                    }
                    // 弱點與能力增減（issue #54）
                    let weak: Vec<&str> = f
                        .elements
                        .iter()
                        .filter(|(_, m)| **m > 1.0)
                        .map(|(el, _)| rpg_schema::model::element_name(el))
                        .collect();
                    let weak_note =
                        (!weak.is_empty()).then(|| format!("弱點：{}", weak.join("、")));
                    if let Some(w) = &weak_note {
                        notes.push(w.as_str());
                    }
                    for bf in &f.buffs {
                        notes.push(match (bf.stat, bf.rate >= 1.0) {
                            (rpg_schema::model::BuffStat::Attack, true) => "攻↑",
                            (rpg_schema::model::BuffStat::Attack, false) => "攻↓",
                            (rpg_schema::model::BuffStat::Defense, true) => "防↑",
                            (rpg_schema::model::BuffStat::Defense, false) => "防↓",
                        });
                    }
                    let (ts, ns) = if nf > 2 { (11.0, 10.0) } else { (12.0, 11.0) };
                    let main = if nf > 2 {
                        it.label.clone()
                    } else {
                        format!("下一招：{}", it.label)
                    };
                    let mut w = u.measure(&main, ts);
                    for n in &notes {
                        w += 6.0 + u.measure(n, ns) + 6.0;
                    }
                    let x0 = cx - w / 2.0 - 6.0;
                    u.rect(x0, 67.0, w + 12.0, 18.0, Color::new(0.0, 0.0, 0.0, 0.55));
                    let danger = it.all || it.inflict.is_some() || it.skill.is_some();
                    u.text(&main, x0 + 6.0, 69.0, ts, if danger { GOLD } else { WHITE });
                    let mut x = x0 + 6.0 + u.measure(&main, ts) + 6.0;
                    for n in notes {
                        let nw = u.measure(n, ns);
                        u.rect(x, 69.0, nw + 6.0, 14.0, Color::new(0.55, 0.12, 0.10, 0.9));
                        u.text(n, x + 3.0, 70.0, ns, WHITE);
                        x += nw + 12.0;
                    }
                }
            }
        }
        let u = &self.ui;
        // 隊伍狀態：每位隊員一列（名字、等級、HP 條、MP）
        let n = e.member_count();
        u.frame(16.0, PARTY_Y - 8.0, 396.0, 16.0 + n as f32 * PARTY_ROW);
        let choosing = !matches!(b.phase, BattlePhase::Message);
        for i in 0..n {
            let m = e.member(i);
            let shake = if self.player_flash > 0.0 && self.hurt_row == i {
                (self.time * 60.0).sin() * 4.0
            } else {
                0.0
            };
            let y = PARTY_Y + i as f32 * PARTY_ROW;
            let active = choosing && b.actor == i;
            if active {
                u.cursor(24.0 + shake, y + 2.0, 12.0);
            }
            let col = if m.hp == 0 {
                DIM
            } else if active {
                GOLD
            } else {
                INK
            };
            u.text(
                &format!("{}  Lv {}", m.name, m.level),
                38.0 + shake,
                y,
                13.0,
                col,
            );
            draw_status_tags(u, &m.status, 128.0 + shake, y + 1.0);
            if b.guarding(i) {
                u.text("防", 116.0 + shake, y + 1.0, 11.0, BLUE_MP);
            }
            u.bar(
                172.0 + shake,
                y + 3.0,
                98.0,
                10.0,
                m.hp as f32 / m.max_hp.max(1) as f32,
                GREEN,
            );
            u.text(
                &format!("{}/{}", m.hp, m.max_hp),
                276.0 + shake,
                y,
                12.0,
                INK,
            );
            if m.max_mp > 0 {
                u.text(&format!("MP {}", m.mp), 344.0 + shake, y, 12.0, BLUE_MP);
            }
        }
        // 指令或訊息
        let actor = e.member(b.actor.min(n - 1)).clone();
        let skills = e.skills_of(b.actor.min(n - 1));
        match b.phase {
            BattlePhase::Move => {
                u.frame(420.0, PARTY_Y - 8.0, 204.0, 352.0 - PARTY_Y + 8.0);
                u.text(
                    &format!("輪到{}移動", actor.name),
                    436.0,
                    PARTY_Y + 2.0,
                    17.0,
                    GOLD,
                );
                u.text("方向鍵：選格子", 436.0, PARTY_Y + 32.0, 13.0, INK);
                u.text("Enter：走到這裡", 436.0, PARTY_Y + 52.0, 13.0, INK);
                u.text("Esc：回原位", 436.0, PARTY_Y + 72.0, 13.0, INK);
                u.text(
                    "樹林：減傷　藍格：走得到",
                    436.0,
                    PARTY_Y + 100.0,
                    11.0,
                    DIM,
                );
                u.text(
                    "滑鼠：點格子走過去，右鍵返回",
                    436.0,
                    PARTY_Y + 118.0,
                    11.0,
                    DIM,
                );
                u.frame(16.0, 306.0, 396.0, 46.0);
                u.text(
                    &format!(
                        "{}要走到哪裡？（最多 {} 步）",
                        actor.name,
                        rpg_schema::tactics::MEMBER_MOVE
                    ),
                    32.0,
                    318.0,
                    15.0,
                    DIM,
                );
            }
            BattlePhase::Message => {
                u.frame(16.0, 306.0, VW - 32.0, 46.0);
                if let Some(m) = b.messages.front() {
                    u.text(m, 32.0, 318.0, 16.0, INK);
                }
                if (self.time * 3.0).sin() > 0.0 {
                    u.more(VW - 40.0, 330.0, 12.0);
                }
            }
            BattlePhase::Command => {
                u.frame(420.0, PARTY_Y - 8.0, 204.0, 352.0 - PARTY_Y + 8.0);
                for (i, c) in COMMANDS.iter().enumerate() {
                    let y = PARTY_Y + 2.0 + i as f32 * 27.0;
                    let col = if i == b.cursor { GOLD } else { INK };
                    if i == b.cursor {
                        u.select(426.0, y - 3.0, 192.0, 25.0);
                        u.cursor(436.0, y, 17.0);
                    }
                    u.text(c, 462.0, y, 17.0, col);
                }
                u.frame(16.0, 306.0, 396.0, 46.0);
                let prompt = match b.alive_foes().as_slice() {
                    _ if b.grid.is_some() => format!("{}要怎麼做？（Esc 重新移動）", actor.name),
                    [k] => format!("{}要怎麼做？（{}）", actor.name, b.enemies[*k].name),
                    _ => format!("{}要怎麼做？", actor.name),
                };
                u.text(&prompt, 32.0, 318.0, 15.0, DIM);
            }
            BattlePhase::Target => {
                u.frame(16.0, 306.0, VW - 32.0, 46.0);
                let name = b
                    .target()
                    .map(|k| b.enemies[k].name.clone())
                    .unwrap_or_default();
                u.text(&format!("要打哪一隻？　{name}"), 32.0, 312.0, 15.0, GOLD);
                u.text("←→ 選擇　Enter 確定　Esc 返回", 32.0, 332.0, 12.0, DIM);
            }
            BattlePhase::Skills => {
                u.frame(300.0, 150.0, 324.0, 202.0);
                u.text(
                    &format!("{}的技能　MP {}（Esc 返回）", actor.name, actor.mp),
                    314.0,
                    158.0,
                    13.0,
                    GOLD,
                );
                for (i, (_, sk)) in skills.iter().enumerate().take(5) {
                    let y = 180.0 + i as f32 * 24.0;
                    let ok = sk.mp <= actor.mp;
                    let col = if i == b.cursor {
                        GOLD
                    } else if ok {
                        INK
                    } else {
                        DIM
                    };
                    if i == b.cursor {
                        u.select(306.0, y - 3.0, 312.0, 23.0);
                        u.cursor(312.0, y, 15.0);
                    }
                    u.text(&sk.name, 332.0, y, 15.0, col);
                    u.text(&format!("MP {}", sk.mp), 552.0, y, 13.0, col);
                }
                if let Some((_, sk)) = skills.get(b.cursor) {
                    u.text(sk.description.trim(), 314.0, 326.0, 12.0, DIM);
                }
            }
            BattlePhase::Items => {
                u.frame(300.0, 150.0, 324.0, 202.0);
                u.text("道具（Esc 返回）", 314.0, 158.0, 13.0, GOLD);
                for (i, (_, name, n)) in items.iter().enumerate().take(6) {
                    let y = 180.0 + i as f32 * 24.0;
                    let col = if i == b.cursor { GOLD } else { INK };
                    if i == b.cursor {
                        u.select(306.0, y - 3.0, 312.0, 23.0);
                        u.cursor(312.0, y, 15.0);
                    }
                    u.text(&format!("{name}　×{n}"), 332.0, y, 15.0, col);
                }
            }
        }
    }

    /// 戰鬥數字：往上飄、先放大再淡出。
    fn draw_pops(&self) {
        let u = &self.ui;
        for (text, x, y, age, c) in &self.pops {
            let rise = age * 34.0;
            let size = 22.0 + 10.0 * (1.0 - (age * 6.0).min(1.0));
            let a = (1.0 - age).clamp(0.0, 1.0);
            u.text_shadow(text, *x, y - rise, size, Color::new(c.r, c.g, c.b, a));
        }
    }

    fn draw_banner(&self) {
        if self.banner.is_empty() {
            return;
        }
        let u = &self.ui;
        let lines: Vec<&String> = self.banner.iter().take(4).collect();
        let h = 24.0 + lines.len() as f32 * 18.0;
        u.rect(0.0, 0.0, VW, h, Color::new(0.65, 0.08, 0.12, 0.93));
        u.text(
            "專案有錯誤，畫面繼續使用上一版資料：",
            10.0,
            4.0,
            13.0,
            WHITE,
        );
        for (i, l) in lines.iter().enumerate() {
            let shown: String = l.chars().take(70).collect();
            u.text(&shown, 16.0, 22.0 + i as f32 * 18.0, 12.0, WHITE);
        }
    }
}

/// 自動圖塊：和不同圖塊相鄰的邊畫一條邊緣，凹角補一點。地圖外當作同一種圖塊。
/// 用接邊圖集拼的一格：(x, y, 圖集名稱, 四塊在圖集裡的位置)。
type QuadTile = (f32, f32, &'static str, [(u32, u32); 4]);

fn autotile_edges(
    m: &rpg_schema::CompiledMap,
    x: i32,
    y: i32,
    name: &str,
    px: f32,
    py: f32,
) -> Vec<(f32, f32, f32, f32, Color)> {
    let differs = |dx: i32, dy: i32| m.tile(x + dx, y + dy).is_some_and(|t| t != name);
    let (rim, shade) = if name.contains("water") {
        (
            Color::new(0.86, 0.95, 1.0, 0.85),
            Color::new(0.55, 0.78, 0.92, 0.55),
        )
    } else {
        (
            Color::new(0.08, 0.08, 0.12, 0.7),
            Color::new(1.0, 1.0, 1.0, 0.18),
        )
    };
    let b = 3.0;
    let (up, down, left, right) = (differs(0, -1), differs(0, 1), differs(-1, 0), differs(1, 0));
    let mut v = Vec::new();
    if up {
        v.push((px, py, T, b, rim));
        v.push((px, py + b, T, 2.0, shade));
    }
    if down {
        v.push((px, py + T - b, T, b, rim));
    }
    if left {
        v.push((px, py, b, T, rim));
        v.push((px + b, py, 2.0, T, shade));
    }
    if right {
        v.push((px + T - b, py, b, T, rim));
    }
    // 凹角：兩邊同種、斜角不同
    for (dx, dy, cx, cy) in [
        (-1, -1, px, py),
        (1, -1, px + T - b, py),
        (-1, 1, px, py + T - b),
        (1, 1, px + T - b, py + T - b),
    ] {
        if !differs(dx, 0) && !differs(0, dy) && differs(dx, dy) {
            v.push((cx, cy, b, b, rim));
        }
    }
    v
}

/// 遊戲會用到的字：專案裡所有文字，加上錯誤訊息。
fn needed_chars(p: Option<&Project>, banner: &[String]) -> std::collections::BTreeSet<char> {
    let mut s = std::collections::BTreeSet::new();
    if let Some(p) = p {
        s.extend(rpg_schema::bundle(p).chars().filter(|c| !c.is_ascii()));
    }
    for l in banner {
        s.extend(l.chars().filter(|c| !c.is_ascii()));
    }
    s
}

/// 只保留需要的字的字型（失敗就用完整字型）。
fn build_font(
    extra: &std::collections::BTreeSet<char>,
) -> (crate::glyphs::Glyphs, std::collections::BTreeSet<char>) {
    let mut keep = crate::fontprune::base_chars();
    keep.extend(extra.iter().copied());
    if let Some(bytes) = crate::fontprune::prune(FONT_BYTES, &keep) {
        if let Some(g) = crate::glyphs::Glyphs::new(&bytes) {
            return (g, keep);
        }
    }
    crate::log::line("字型瘦身失敗，改用完整字型");
    let f = crate::glyphs::Glyphs::new(FONT_BYTES).expect("內建字型載入失敗");
    let all: std::collections::BTreeSet<char> = char::from_u32(0x20)
        .into_iter()
        .chain((0x21..0x10000).filter_map(char::from_u32))
        .collect();
    (f, all)
}

fn issues_to_lines(issues: &[rpg_schema::Issue]) -> Vec<String> {
    issues
        .iter()
        .map(|i| format!("[{}] {}：{}", i.code, i.path, i.message))
        .collect()
}

/// 走路圖第一格裡頭部的範圍。head_top 是 16×32 的圖從第幾列開始裁。
fn head_rect(f: Vec2, head_top: f32) -> Rect {
    if f.x == f.y {
        // 64×64 一格的走路圖人物只佔中間
        Rect::new(f.x * 0.28, f.y * 0.15, f.x * 0.44, f.x * 0.44)
    } else {
        Rect::new(0.0, head_top, f.x, f.x)
    }
}

/// 對話頭像：角色走路圖裁出頭部（head 為 true），或整張圖縮放進方框。
fn draw_portrait(u: &Ui, sp: &Sprite, head: bool, x: f32, y: f32, size: f32) {
    let (tex, src) = match sp {
        Sprite::Sheet(t, f, head_top) if head => (t, head_rect(*f, *head_top)),
        Sprite::Sheet(t, f, _) => (t, Rect::new(0.0, 0.0, f.x, f.y)),
        Sprite::Texture(t, sz) if head => (t, Rect::new(0.0, 0.0, sz.x, sz.x.min(sz.y))),
        Sprite::Texture(t, sz) => (t, Rect::new(0.0, 0.0, sz.x, sz.y)),
        Sprite::Placeholder(..) => return,
    };
    let k = size / src.w.max(src.h);
    let (dw, dh) = (src.w * k, src.h * k);
    draw_texture_ex(
        tex,
        u.sx(x + (size - dw) / 2.0),
        u.sy(y + (size - dh) / 2.0),
        WHITE,
        DrawTextureParams {
            dest_size: Some(vec2(dw * u.scale, dh * u.scale)),
            source: Some(src),
            ..Default::default()
        },
    );
}

/// 對話框上方的大張立繪：高約 200，底部貼著對話框。
fn draw_bust(u: &Ui, sp: &Sprite, x: f32, bottom: f32) {
    let (tex, src) = match sp {
        // 走路圖：取面向下的第一格，64×64 的去掉左右空白
        Sprite::Sheet(t, f, _) if f.x == f.y => {
            (t, Rect::new(f.x * 0.25, f.y * 0.1, f.x * 0.5, f.y * 0.9))
        }
        Sprite::Sheet(t, f, _) => (t, Rect::new(0.0, 0.0, f.x, f.y)),
        Sprite::Texture(t, sz) => (t, Rect::new(0.0, 0.0, sz.x, sz.y)),
        Sprite::Placeholder(..) => return,
    };
    let k = 200.0 / src.h;
    let (dw, dh) = (src.w * k, src.h * k);
    draw_texture_ex(
        tex,
        u.sx(x),
        u.sy(bottom - dh),
        WHITE,
        DrawTextureParams {
            dest_size: Some(vec2(dw * u.scale, dh * u.scale)),
            source: Some(src),
            ..Default::default()
        },
    );
}

/// 走路圖的列：下、右、上、左。
fn facing_row(f: Facing) -> usize {
    match f {
        Facing::Down => 0,
        Facing::Right => 1,
        Facing::Up => 2,
        Facing::Left => 3,
    }
}

/// 過場一格走多久（秒）。
const CUT_STEP: f32 = 0.22;
/// 鏡頭移動多久。
const CUT_PAN: f32 = 0.5;

/// 畫面效果（issue #48）：震動、閃光、色調、天氣。
#[derive(Default)]
struct ScreenFx {
    shake_left: f32,
    shake_power: f32,
    flash: Option<([f32; 4], f32, f32)>,
    tint_from: Option<[f32; 4]>,
    tint_to: Option<[f32; 4]>,
    tint_t: f32,
    tint_dur: f32,
    /// 色調漸變或天氣剛被指令改過：等引擎那邊確定後才自動對齊。
    synced: bool,
    weather: Option<rpg_schema::model::WeatherKind>,
    /// 顯示中的圖片（issue #49）：從 from 漸變到 to，t／dur。
    pictures: std::collections::BTreeMap<String, PicAnim>,
}

struct PicAnim {
    from: Option<rpg_core::Picture>,
    to: Option<rpg_core::Picture>,
    t: f32,
    dur: f32,
}

impl PicAnim {
    fn done(&self) -> bool {
        self.t >= self.dur
    }
    /// 目前畫面上的樣子（漸變中就內插）。
    fn now(&self) -> Option<rpg_core::Picture> {
        let k = if self.dur <= 0.0 {
            1.0
        } else {
            (self.t / self.dur).min(1.0)
        };
        let hidden = |p: &rpg_core::Picture| rpg_core::Picture {
            opacity: 0.0,
            ..p.clone()
        };
        let (a, b) = match (&self.from, &self.to) {
            (None, None) => return None,
            (Some(a), None) => (a.clone(), hidden(a)),
            (None, Some(b)) => (hidden(b), b.clone()),
            (Some(a), Some(b)) if a.image != b.image || a.text != b.text => {
                // 換了圖：直接換成新圖淡入
                (hidden(b), b.clone())
            }
            (Some(a), Some(b)) => (a.clone(), b.clone()),
        };
        let l = |x: f32, y: f32| x + (y - x) * k;
        Some(rpg_core::Picture {
            x: l(a.x, b.x),
            y: l(a.y, b.y),
            scale: l(a.scale, b.scale),
            opacity: l(a.opacity, b.opacity),
            ..b
        })
    }
}

impl ScreenFx {
    fn tick(&mut self, dt: f32) {
        self.shake_left = (self.shake_left - dt).max(0.0);
        if let Some((_, t, d)) = &mut self.flash {
            *t += dt;
            if *t >= *d {
                self.flash = None;
            }
        }
        if self.tint_t < self.tint_dur {
            self.tint_t = (self.tint_t + dt).min(self.tint_dur);
        }
        for a in self.pictures.values_mut() {
            a.t = (a.t + dt).min(a.dur);
        }
        self.pictures.retain(|_, a| !(a.done() && a.to.is_none()));
    }

    /// 沒有過場在播時，跟引擎目前的色調與天氣對齊（換地圖、讀檔時直接換上）。
    fn sync(&mut self, e: &Engine) {
        let tint = e.current_tint();
        if self.tint_t >= self.tint_dur && self.tint_to != tint {
            self.tint_from = tint;
            self.tint_to = tint;
        }
        self.weather = e.current_weather();
        // 圖片：讀檔、換專案時直接對齊引擎（漸變中的不動）
        let pics = &e.state.pictures;
        self.pictures
            .retain(|id, a| !a.done() || pics.contains_key(id));
        for (id, p) in pics {
            let same = self
                .pictures
                .get(id)
                .is_some_and(|a| !a.done() || a.to.as_ref() == Some(p));
            if !same {
                self.pictures.insert(
                    id.clone(),
                    PicAnim {
                        from: Some(p.clone()),
                        to: Some(p.clone()),
                        t: 0.0,
                        dur: 0.0,
                    },
                );
            }
        }
        self.synced = true;
    }

    fn apply(&mut self, ev: &rpg_core::CutEvent) {
        use rpg_core::CutEvent;
        match ev {
            CutEvent::Shake { power, seconds } => {
                self.shake_power = *power;
                self.shake_left = *seconds;
            }
            CutEvent::Flash { color, seconds } => {
                self.flash = Some((*color, 0.0, seconds.max(0.01)))
            }
            CutEvent::Tint { color, seconds } => {
                self.tint_from = self.tint();
                self.tint_to = *color;
                self.tint_t = 0.0;
                self.tint_dur = *seconds;
            }
            CutEvent::Weather { weather } => self.weather = *weather,
            CutEvent::Picture { id, to, seconds } => {
                let from = self.pictures.get(id).and_then(|a| a.now());
                self.pictures.insert(
                    id.clone(),
                    PicAnim {
                        from,
                        to: to.clone(),
                        t: 0.0,
                        dur: *seconds,
                    },
                );
            }
            _ => {}
        }
    }

    fn tint(&self) -> Option<[f32; 4]> {
        let k = if self.tint_dur <= 0.0 {
            1.0
        } else {
            self.tint_t / self.tint_dur
        };
        let z = |c: Option<[f32; 4]>, o: Option<[f32; 4]>| {
            c.unwrap_or_else(|| {
                let o = o.unwrap_or([0.0; 4]);
                [o[0], o[1], o[2], 0.0]
            })
        };
        let a = z(self.tint_from, self.tint_to);
        let b = z(self.tint_to, self.tint_from);
        let c: [f32; 4] = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k);
        (c[3] > 0.001).then_some(c)
    }

    fn shake_offset(&self, time: f32) -> Vec2 {
        if self.shake_left <= 0.0 {
            return Vec2::ZERO;
        }
        let p = self.shake_power * (self.shake_left * 4.0).min(1.0);
        vec2((time * 61.0).sin() * p, (time * 47.0).cos() * p * 0.6)
    }
}

/// 播放引擎送來的過場事件（issue #39）。引擎已經把位置改好，這裡只負責畫面：
/// 走位中的角色先畫在舊位置，一格一格走過去；全部播完就照引擎的位置畫。
#[derive(Default)]
struct CutPlay {
    queue: std::collections::VecDeque<rpg_core::CutEvent>,
    cur: Option<(rpg_core::CutEvent, f32)>,
    /// 播放中暫時的位置（格子座標）與面向；鍵是 player 或 NPC ID。
    vis: std::collections::HashMap<String, (Vec2, Facing)>,
    /// 正在走的角色（畫走路動作）。
    walking: Option<String>,
    /// 畫面效果（issue #48）。
    fx: ScreenFx,
    /// 鏡頭中心（格子座標）；None 跟著主角。
    cam: Option<Vec2>,
    cam_from: Vec2,
    /// 畫面變黑的程度（0～1）。
    dark: f32,
    dark_from: f32,
}

impl CutPlay {
    fn playing(&self) -> bool {
        self.cur.is_some() || !self.queue.is_empty()
    }

    /// 取走引擎的事件；走位的角色先記下起點。
    fn pull(&mut self, e: &mut Engine) {
        let events = std::mem::take(&mut e.cut_events);
        for ev in events {
            if let rpg_core::CutEvent::Move { who, path } = &ev {
                if let Some(&(x, y)) = path.first() {
                    let face = if who == "player" {
                        e.state.facing
                    } else {
                        e.inst_face(who).unwrap_or(Facing::Down)
                    };
                    self.vis
                        .entry(who.clone())
                        .or_insert((vec2(x as f32, y as f32), face));
                }
            }
            self.queue.push_back(ev);
        }
    }

    fn face_of(&self, who: &str, e: &Engine) -> Facing {
        self.vis
            .get(who)
            .map(|v| v.1)
            .unwrap_or(if who == "player" {
                e.state.facing
            } else {
                e.inst_face(who).unwrap_or(Facing::Down)
            })
    }

    /// 播放 dt 秒；skip 為 true 時一口氣播完。
    fn advance(&mut self, dt: f32, e: &Engine, player: Vec2, skip: bool) {
        use rpg_core::CutEvent;
        let mut budget = if skip { f32::INFINITY } else { dt };
        loop {
            if self.cur.is_none() {
                let Some(ev) = self.queue.pop_front() else {
                    break;
                };
                if let CutEvent::Camera { .. } = ev {
                    self.cam_from = self.cam.unwrap_or(player);
                }
                if let CutEvent::Fade { .. } = ev {
                    self.dark_from = self.dark;
                }
                self.cur = Some((ev, 0.0));
            }
            let Some((ev, t)) = &mut self.cur else {
                break;
            };
            let dur = match ev {
                CutEvent::Move { path, .. } => CUT_STEP * path.len().saturating_sub(1) as f32,
                CutEvent::Face { .. } => 0.0,
                CutEvent::Camera { .. } => CUT_PAN,
                CutEvent::Fade { seconds, .. } | CutEvent::Wait { seconds } => *seconds,
                CutEvent::Shake { .. }
                | CutEvent::Flash { .. }
                | CutEvent::Tint { .. }
                | CutEvent::Weather { .. }
                | CutEvent::Picture { .. } => 0.0,
            };
            let step = budget.min(dur - *t).max(0.0);
            *t += step;
            budget -= step;
            let k = if dur <= 0.0 { 1.0 } else { (*t / dur).min(1.0) };
            match ev {
                CutEvent::Move { who, path } => {
                    let seg = (k * (path.len() - 1) as f32).min((path.len() - 1) as f32 - 1e-4);
                    let i = seg.max(0.0) as usize;
                    let a = vec2(path[i].0 as f32, path[i].1 as f32);
                    let b = path
                        .get(i + 1)
                        .map(|p| vec2(p.0 as f32, p.1 as f32))
                        .unwrap_or(a);
                    let face = match (b.x - a.x, b.y - a.y) {
                        (x, _) if x > 0.0 => Facing::Right,
                        (x, _) if x < 0.0 => Facing::Left,
                        (_, y) if y < 0.0 => Facing::Up,
                        _ => Facing::Down,
                    };
                    let pos = if k >= 1.0 {
                        let l = path[path.len() - 1];
                        vec2(l.0 as f32, l.1 as f32)
                    } else {
                        a.lerp(b, seg - i as f32)
                    };
                    self.vis.insert(who.clone(), (pos, face));
                    self.walking = (k < 1.0).then(|| who.clone());
                }
                CutEvent::Face { who, face } => {
                    let pos = self
                        .vis
                        .get(who.as_str())
                        .map(|v| v.0)
                        .unwrap_or_else(|| actor_pos(e, who));
                    self.vis.insert(who.clone(), (pos, *face));
                }
                CutEvent::Camera { to } => {
                    let target = to.map(|(x, y)| vec2(x as f32, y as f32)).unwrap_or(player);
                    self.cam = Some(self.cam_from.lerp(target, k));
                    if k >= 1.0 && to.is_none() {
                        self.cam = None;
                    }
                }
                CutEvent::Fade { dark, .. } => {
                    let target = if *dark { 1.0 } else { 0.0 };
                    self.dark = self.dark_from + (target - self.dark_from) * k;
                }
                CutEvent::Wait { .. } => {}
                CutEvent::Shake { .. }
                | CutEvent::Flash { .. }
                | CutEvent::Tint { .. }
                | CutEvent::Weather { .. }
                | CutEvent::Picture { .. } => {
                    if *t == 0.0 || dur <= 0.0 {
                        self.fx.apply(ev);
                    }
                }
            }
            if k >= 1.0 {
                self.cur = None;
                self.walking = None;
            } else {
                break;
            }
        }
        if !self.playing() {
            self.vis.clear();
            // 過場結束：還是黑的就淡入，鏡頭回到主角
            if e.is_idle() {
                self.dark = (self.dark - dt / 0.4).max(0.0);
                self.cam = None;
            }
        }
    }
}

/// 角色在引擎裡的位置（格子座標）。
fn actor_pos(e: &Engine, who: &str) -> Vec2 {
    if who == "player" {
        return vec2(e.state.x as f32, e.state.y as f32);
    }
    e.map()
        .instances
        .iter()
        .find(|i| i.id == who)
        .map(|i| {
            let (x, y) = e.inst_pos(i);
            vec2(x as f32, y as f32)
        })
        .unwrap_or_default()
}

/// 對話文字的一個單位（issue #60）：一個字、道具圖示、停頓、換速度、換行。
#[derive(Debug, Clone)]
enum RichUnit {
    Ch(String, Option<Color>),
    Icon(String),
    Wait(f32),
    Speed(f32),
    Break,
}

/// 把（已翻譯、已代入變數的）文字拆成一個一個字。
fn rich_units(text: &str) -> Vec<RichUnit> {
    use rpg_schema::richtext::Span;
    let mut out = Vec::new();
    for sp in rpg_schema::richtext::parse(text) {
        match sp {
            Span::Text { s, color } => {
                let col = color.map(|c| Color::new(c[0], c[1], c[2], c[3]));
                for ch in s.chars() {
                    if ch == '\n' {
                        out.push(RichUnit::Break);
                    } else {
                        out.push(RichUnit::Ch(ch.to_string(), col));
                    }
                }
            }
            Span::Icon(id) => out.push(RichUnit::Icon(id)),
            Span::Wait(t) => out.push(RichUnit::Wait(t)),
            Span::Speed(v) => out.push(RichUnit::Speed(v)),
        }
    }
    out
}

/// 逐字顯示：開始後 elapsed 秒顯示到第幾個單位。skipped（按過確認）就全部顯示。
fn revealed(units: &[RichUnit], elapsed: f32, skipped: bool, cps: f32) -> usize {
    if skipped {
        return units.len();
    }
    let (mut t, mut cps) = (0.0f32, cps);
    for (i, u) in units.iter().enumerate() {
        match u {
            RichUnit::Ch(..) | RichUnit::Icon(_) => {
                if t > elapsed {
                    return i;
                }
                if cps.is_finite() && cps > 0.0 {
                    t += 1.0 / cps;
                }
            }
            RichUnit::Wait(w) => {
                if t > elapsed {
                    return i;
                }
                t += w;
            }
            RichUnit::Speed(v) => cps = *v,
            RichUnit::Break => {}
        }
    }
    units.len()
}

/// 排版：回傳每一行的（單位編號、x 位移）。中文逐字換行，英文單字不拆開。
fn rich_layout(u: &Ui, units: &[RichUnit], size: f32, max_w: f32) -> Vec<Vec<(usize, f32)>> {
    let width = |k: usize| match &units[k] {
        RichUnit::Ch(c, _) => u.measure_raw(c, size),
        RichUnit::Icon(_) => size * 1.1,
        _ => 0.0,
    };
    let is_word = |k: usize| matches!(&units[k], RichUnit::Ch(c, _) if c.chars().all(|ch| ch.is_ascii_alphanumeric() || ch.is_ascii_punctuation()));
    let is_space = |k: usize| matches!(&units[k], RichUnit::Ch(c, _) if c == " ");
    let mut lines: Vec<Vec<(usize, f32)>> = Vec::new();
    let mut cur: Vec<(usize, f32)> = Vec::new();
    let mut x = 0.0;
    for (k, unit) in units.iter().enumerate() {
        if matches!(unit, RichUnit::Break) {
            lines.push(std::mem::take(&mut cur));
            x = 0.0;
            continue;
        }
        let w = width(k);
        if x + w > max_w && !cur.is_empty() && w > 0.0 {
            // 英文：把半個單字搬到下一行
            let split = if is_word(k) {
                cur.iter()
                    .rposition(|&(j, _)| is_space(j))
                    .filter(|&p| cur[p + 1..].iter().all(|&(j, _)| is_word(j)))
            } else {
                None
            };
            let carry: Vec<usize> = match split {
                Some(p) => {
                    let moved: Vec<usize> = cur[p + 1..].iter().map(|&(j, _)| j).collect();
                    cur.truncate(p);
                    moved
                }
                None => Vec::new(),
            };
            lines.push(std::mem::take(&mut cur));
            x = 0.0;
            for j in carry {
                cur.push((j, x));
                x += width(j);
            }
            if is_space(k) {
                continue;
            }
        }
        cur.push((k, x));
        x += w;
    }
    lines.push(cur);
    lines
}

/// 沒有圖的道具：依種類畫一個小圖示（藥水、劍、盾、鑰匙、寶石）。
/// 道具沒寫 sprite 時依種類用的內建小圖示（Kenney Tiny Dungeon，CC0）。
fn item_icon_name(item: &rpg_schema::model::Item) -> Option<String> {
    use rpg_schema::model::ItemKind;
    if let Some(s) = &item.sprite {
        return Some(s.clone());
    }
    let ty = item.equip_type.as_deref().unwrap_or("").to_lowercase();
    let name = match item.kind {
        ItemKind::Consumable if item.heal > 0 => "icon_potion_red",
        ItemKind::Consumable if item.mp > 0 => "icon_potion_blue",
        ItemKind::Consumable => "icon_potion_green",
        ItemKind::Weapon if ty.contains("axe") => "icon_axe",
        ItemKind::Weapon if ["staff", "rod", "wand"].iter().any(|k| ty.contains(k)) => "icon_staff",
        ItemKind::Weapon if ["dagger", "knife"].iter().any(|k| ty.contains(k)) => "icon_dagger",
        ItemKind::Weapon => "icon_sword",
        ItemKind::Armor => "icon_shield",
        _ => return None,
    };
    Some(name.to_string())
}

/// 列表裡的道具小圖示：有圖就畫圖，沒有就畫內建的簡單圖形。
fn draw_item_icon(
    u: &Ui,
    sprite: Option<&Sprite>,
    item: Option<&rpg_schema::model::Item>,
    x: f32,
    y: f32,
    s: f32,
) {
    match sprite {
        Some(sp) => u.sprite(sp, x, y, s, s, WHITE),
        None => draw_item_glyph(u, item, x, y, s),
    }
}

fn draw_item_glyph(u: &Ui, item: Option<&rpg_schema::model::Item>, x: f32, y: f32, s: f32) {
    use rpg_schema::model::ItemKind;
    let (kind, mp) = item.map_or((ItemKind::Material, false), |i| (i.kind, i.mp > 0));
    let c = s / 2.0;
    match kind {
        ItemKind::Consumable => {
            let col = if mp {
                Color::new(0.3, 0.5, 0.95, 1.0)
            } else {
                Color::new(0.9, 0.25, 0.25, 1.0)
            };
            u.rect(
                x + c - s * 0.1,
                y + s * 0.08,
                s * 0.2,
                s * 0.25,
                Color::new(0.85, 0.85, 0.9, 1.0),
            );
            u.circle(x + c, y + s * 0.6, s * 0.32, col);
        }
        ItemKind::Weapon => {
            u.rect(
                x + c - s * 0.06,
                y + s * 0.05,
                s * 0.12,
                s * 0.65,
                Color::new(0.85, 0.88, 0.95, 1.0),
            );
            u.rect(
                x + c - s * 0.25,
                y + s * 0.68,
                s * 0.5,
                s * 0.1,
                Color::new(0.75, 0.55, 0.2, 1.0),
            );
        }
        ItemKind::Armor => {
            u.rect(
                x + s * 0.2,
                y + s * 0.12,
                s * 0.6,
                s * 0.5,
                Color::new(0.55, 0.6, 0.7, 1.0),
            );
            u.circle(x + c, y + s * 0.6, s * 0.3, Color::new(0.55, 0.6, 0.7, 1.0));
        }
        ItemKind::Key => {
            u.circle(
                x + s * 0.32,
                y + c,
                s * 0.18,
                Color::new(0.93, 0.75, 0.2, 1.0),
            );
            u.rect(
                x + s * 0.4,
                y + c - s * 0.05,
                s * 0.5,
                s * 0.1,
                Color::new(0.93, 0.75, 0.2, 1.0),
            );
        }
        ItemKind::Material => {
            u.circle(x + c, y + c, s * 0.3, Color::new(0.4, 0.8, 0.7, 1.0));
        }
    }
}

/// 滑鼠點到戰鬥畫面的哪裡：選單的列、目標怪物或戰術戰場的格子。
fn battle_hit(
    e: &rpg_core::Engine,
    b: &rpg_core::battle::Battle,
    p: Vec2,
) -> Option<rpg_core::battle::BattleClick> {
    use rpg_core::battle::BattleClick;
    let row = |top: f32, h: f32, n: usize| {
        let i = ((p.y - top) / h).floor();
        (i >= 0.0 && (i as usize) < n).then_some(i as usize)
    };
    match b.phase {
        BattlePhase::Command if (420.0..624.0).contains(&p.x) && p.y >= PARTY_Y - 8.0 => {
            return row(PARTY_Y - 3.0, 27.0, COMMANDS.len()).map(BattleClick::Row);
        }
        BattlePhase::Skills if (300.0..624.0).contains(&p.x) => {
            let n = e.skills_of(b.actor).len().min(5);
            return row(176.0, 24.0, n).map(BattleClick::Row);
        }
        BattlePhase::Items if (300.0..624.0).contains(&p.x) => {
            let n = battle_items(e).len().min(6);
            return row(176.0, 24.0, n).map(BattleClick::Row);
        }
        _ => {}
    }
    if let Some(g) = &b.grid {
        let (x0, y0, c) = field_cell(g, (0, 0));
        let (cx, cy) = (
            ((p.x - x0) / c).floor() as i32,
            ((p.y - y0) / c).floor() as i32,
        );
        return (p.x >= x0 && p.y >= y0 && g.inside((cx, cy)))
            .then_some(BattleClick::Cell((cx, cy)));
    }
    // 一般戰鬥選目標：點怪物
    if b.phase == BattlePhase::Target && p.y < 214.0 {
        let nf = b.enemies.len();
        let w = foe_slot_width(nf);
        let k = (0..nf).find(|&k| (p.x - foe_slot(nf, k).0).abs() <= w / 2.0)?;
        return b.cands.iter().position(|&c| c == k).map(BattleClick::Row);
    }
    None
}

/// 戰術戰場一格的左上角與邊長（畫面座標）。
fn field_cell(g: &rpg_schema::tactics::Grid, p: (i32, i32)) -> (f32, f32, f32) {
    let c = (430.0 / g.w as f32)
        .min(190.0 / g.h as f32)
        .min(40.0)
        .floor();
    let x0 = 16.0 + (430.0 - c * g.w as f32) / 2.0;
    let y0 = 6.0 + (192.0 - c * g.h as f32) / 2.0;
    (x0 + p.0 as f32 * c, y0 + p.1 as f32 * c, c)
}

/// 在一格裡畫單位：走路圖取 row 那一列的第一格，一般圖整張縮進格子。
fn draw_unit(u: &Ui, sp: &Sprite, row: usize, x: f32, y: f32, size: f32, tint: Color) {
    let (tex, src) = match sp {
        Sprite::Sheet(t, f, _) if f.x == f.y => (
            t,
            Rect::new(
                f.x * 0.2,
                f.y * (row as f32) + f.y * 0.12,
                f.x * 0.6,
                f.y * 0.88,
            ),
        ),
        Sprite::Sheet(t, f, _) => (t, Rect::new(0.0, f.y * row as f32, f.x, f.y)),
        Sprite::Texture(t, sz) => (t, Rect::new(0.0, 0.0, sz.x, sz.y)),
        Sprite::Placeholder(..) => {
            u.rect(x + size * 0.2, y + size * 0.2, size * 0.6, size * 0.6, tint);
            return;
        }
    };
    let k = size / src.w.max(src.h);
    let (dw, dh) = (src.w * k, src.h * k);
    draw_texture_ex(
        tex,
        u.sx(x + (size - dw) / 2.0),
        u.sy(y + size - dh),
        tint,
        DrawTextureParams {
            dest_size: Some(vec2(dw * u.scale, dh * u.scale)),
            source: Some(src),
            ..Default::default()
        },
    );
}

/// 戰術戰鬥的戰場：地形、能走的格子、目標、雙方單位，右邊列出怪物與下一招。
fn draw_field(
    u: &Ui,
    assets: &mut crate::assets::Assets,
    e: &rpg_core::Engine,
    b: &rpg_core::battle::Battle,
    g: &rpg_schema::tactics::Grid,
    time: f32,
    flash: (bool, bool, usize),
) {
    use rpg_schema::tactics::Ground;
    let grass = assets.get("grass");
    let tree = assets.get("tree");
    let rock = assets.get("rock");
    let water = assets.get("water");
    for y in 0..g.h {
        for x in 0..g.w {
            let (px, py, c) = field_cell(g, (x, y));
            let gr = g.ground((x, y));
            let base = if gr == Ground::Water { &water } else { &grass };
            u.sprite(base, px, py, c, c, WHITE);
            match gr {
                Ground::Forest => u.sprite(&tree, px, py, c, c, WHITE),
                Ground::Rock => u.sprite(&rock, px, py, c, c, WHITE),
                _ => {}
            }
            // 細格線
            u.rect(px, py, c, 1.0, Color::new(0.0, 0.0, 0.0, 0.15));
            u.rect(px, py, 1.0, c, Color::new(0.0, 0.0, 0.0, 0.15));
        }
    }
    let outline = |p: (i32, i32), col: Color| {
        let (px, py, c) = field_cell(g, p);
        u.rect(px, py, c, 2.0, col);
        u.rect(px, py + c - 2.0, c, 2.0, col);
        u.rect(px, py, 2.0, c, col);
        u.rect(px + c - 2.0, py, 2.0, c, col);
    };
    match b.phase {
        BattlePhase::Move => {
            for p in &g.reach {
                let (px, py, c) = field_cell(g, *p);
                u.rect(px, py, c, c, Color::new(0.25, 0.55, 1.0, 0.32));
            }
            let a = 0.6 + 0.4 * (time * 6.0).sin().abs();
            outline(g.cursor, Color::new(1.0, 0.85, 0.2, a));
        }
        BattlePhase::Target => {
            for &k in &b.cands {
                let (px, py, c) = field_cell(g, g.foes[k]);
                u.rect(px, py, c, c, Color::new(1.0, 0.2, 0.15, 0.30));
            }
            if let Some(k) = b.target() {
                outline(g.foes[k], GOLD);
            }
        }
        BattlePhase::Command | BattlePhase::Skills | BattlePhase::Items => {
            if let Some(p) = g.members.get(b.actor) {
                outline(*p, Color::new(1.0, 0.85, 0.2, 0.9));
            }
        }
        BattlePhase::Message => {}
    }
    let (enemy_hit, member_hit, hurt_row) = flash;
    let shake = |hit: bool| if hit { (time * 60.0).sin() * 3.0 } else { 0.0 };
    for (k, f) in b.enemies.iter().enumerate() {
        if f.hp <= 0 {
            continue;
        }
        let (px, py, c) = field_cell(g, g.foes[k]);
        let sp = assets.get(&f.sprite);
        let sx = shake(enemy_hit && b.enemy_hurt == k);
        draw_unit(u, &sp, 0, px + sx + 2.0, py + 1.0, c - 4.0, WHITE);
        u.bar(
            px + 3.0,
            py + c - 5.0,
            c - 6.0,
            4.0,
            f.hp as f32 / f.max_hp.max(1) as f32,
            RED,
        );
    }
    for i in e.alive_members() {
        let Some(&p) = g.members.get(i) else {
            continue;
        };
        let m = e.member(i);
        let (px, py, c) = field_cell(g, p);
        let sp = assets.get(&m.sprite);
        let bob = if b.actor == i && b.phase != BattlePhase::Message {
            (time * 5.0).sin().abs() * -2.0
        } else {
            0.0
        };
        let sx = shake(member_hit && hurt_row == i);
        draw_unit(u, &sp, 1, px + sx, py + bob - 2.0, c, WHITE);
        u.bar(
            px + 3.0,
            py + c - 5.0,
            c - 6.0,
            4.0,
            m.hp as f32 / m.max_hp.max(1) as f32,
            GREEN,
        );
    }
    // 右邊：怪物清單與下一招
    let alive = b.alive_foes();
    let (x0, y0) = (454.0, 34.0);
    u.frame(x0, y0, 170.0, 8.0 + alive.len().max(1) as f32 * 40.0);
    for (row, &k) in alive.iter().enumerate() {
        let f = &b.enemies[k];
        let y = y0 + 6.0 + row as f32 * 40.0;
        let col = if b.phase == BattlePhase::Target && b.target() == Some(k) {
            GOLD
        } else {
            INK
        };
        u.text(&f.name, x0 + 10.0, y, 13.0, col);
        draw_status_tags(u, &f.status, x0 + 14.0 + u.measure(&f.name, 13.0), y + 1.0);
        u.bar(
            x0 + 10.0,
            y + 18.0,
            70.0,
            6.0,
            f.hp as f32 / f.max_hp.max(1) as f32,
            RED,
        );
        if let Some(it) = &f.intent {
            let danger = it.all || it.inflict.is_some() || it.skill.is_some();
            u.text(
                &it.label,
                x0 + 86.0,
                y + 14.0,
                11.0,
                if danger { GOLD } else { DIM },
            );
        }
    }
}

thread_local! {
    /// 側視戰鬥（issue #52）：怪物站左邊、隊伍站右邊。每幀依專案設定更新。
    static SIDE_VIEW: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn side_view() -> bool {
    SIDE_VIEW.with(|c| c.get())
}

/// 第 k 隻怪（共 n 隻）在戰鬥畫面的中心 x 與圖的大小。
fn foe_slot(n: usize, k: usize) -> (f32, f32) {
    let size = match n {
        0 | 1 => 128.0,
        2 => 112.0,
        3 => 96.0,
        _ => 88.0,
    };
    let w = foe_slot_width(n);
    let center = if side_view() { VW * 0.34 } else { VW / 2.0 };
    let size = if side_view() { size * 0.85 } else { size };
    let cx = center + (k as f32 - (n.max(1) - 1) as f32 / 2.0) * w;
    (cx, size)
}

/// 每隻怪佔的寬度。
/// 一個光源：(x, y, 半徑, 顏色)，座標可以是格子或螢幕像素。
type Light = (f32, f32, f32, [f32; 3]);

/// 有光源的色調（issue #70）：畫面切成 8 像素的小格，每格的暗度依離光源的距離減少，
/// 再在光源上疊一層柔光（泛光）。不用著色器，網頁版也能跑。
fn draw_lit_tint(u: &Ui, c: [f32; 4], lights: &[(f32, f32, f32, [f32; 3])]) {
    use macroquad::models::{draw_mesh, Mesh, Vertex};
    const CELL: f32 = 16.0;
    // 暗一點的色調（夜晚、黑暗）光源才看得出來：亮度低的色調加深一些
    let lum = c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11;
    let alpha = if lum < 0.3 {
        (c[3] * 1.45).min(0.85)
    } else {
        c[3]
    };
    let (cols, rows) = ((VW / CELL) as usize + 1, (VH / CELL) as usize + 1);
    // 每個格點的暗度；頂點顏色在三角形裡內插，看起來是平滑的漸層
    // 回傳這個格點的顏色：暗處是色調，光源附近變透明並帶一點光的顏色（泛光）
    let dark = |x: f32, y: f32| -> [f32; 4] {
        let mut lit = 0.0f32;
        let mut col = [c[0], c[1], c[2]];
        for &(lx, ly, r, lc) in lights {
            let (dx, dy) = (x - lx, y - ly);
            if dx.abs() > r || dy.abs() > r {
                continue;
            }
            let d2 = dx * dx + dy * dy;
            if d2 < r * r {
                let k = 1.0 - d2.sqrt() / r;
                let v = k * k * (3.0 - 2.0 * k);
                if v > lit {
                    lit = v;
                    col = lc;
                }
            }
        }
        let a = alpha * (1.0 - lit * 0.95);
        let glow = lit * 0.32 * alpha;
        let total = (a + glow).max(1e-4);
        [
            (c[0] * a + col[0] * glow) / total,
            (c[1] * a + col[1] * glow) / total,
            (c[2] * a + col[2] * glow) / total,
            (a + glow).min(1.0),
        ]
    };
    // 每個格點的暗度先算好（重用同一塊記憶體，不每幀配置）
    thread_local! {
        static SCRATCH: std::cell::RefCell<(Vec<[f32; 4]>, Mesh)> = const {
            std::cell::RefCell::new((
                Vec::new(),
                Mesh {
                    vertices: Vec::new(),
                    indices: Vec::new(),
                    texture: None,
                },
            ))
        };
    }
    SCRATCH.with(|cell| {
        let (grid, mesh) = &mut *cell.borrow_mut();
        let grid: &mut Vec<[f32; 4]> = grid;
        grid.clear();
        for gy in 0..=rows {
            for gx in 0..=cols {
                grid.push(dark(gx as f32 * CELL, gy as f32 * CELL));
            }
        }
        // 每 10 列一個網格（頂點、索引數在 macroquad 單次繪圖的上限以內）
        let stride = cols + 1;
        let mut gy = 0;
        while gy < rows {
            let band = (rows - gy).min(10);
            mesh.vertices.clear();
            mesh.indices.clear();
            for r in 0..=band {
                let y = (gy + r) as f32 * CELL;
                for gx in 0..=cols {
                    let v = grid[(gy + r) * stride + gx];
                    mesh.vertices.push(Vertex::new(
                        u.sx(gx as f32 * CELL),
                        u.sy(y),
                        0.0,
                        0.0,
                        0.0,
                        Color::new(v[0], v[1], v[2], v[3]),
                    ));
                }
            }
            for r in 0..band {
                for gx in 0..cols {
                    let i = (r * stride + gx) as u16;
                    let j = i + stride as u16;
                    mesh.indices
                        .extend_from_slice(&[i, j, i + 1, j, j + 1, i + 1]);
                }
            }
            draw_mesh(mesh);
            gy += band;
        }
    });
}

/// 選存檔欄位畫面的位置：(x, 第一列 y, 寬, 列高)。
fn slot_layout(n: usize) -> (f32, f32, f32, f32) {
    let row = 22.0;
    let h = row * n as f32;
    (120.0, (VH - h) / 2.0 + 14.0, 400.0, row)
}

fn foe_slot_width(n: usize) -> f32 {
    let w: f32 = match n {
        0 | 1 => 240.0,
        2 => 230.0,
        3 => 170.0,
        _ => 134.0,
    };
    if side_view() {
        (w * 0.62).max(96.0)
    } else {
        w
    }
}

/// 戰鬥背景（issue #52）：遇敵組合 > 地圖 > 依地圖地形自動挑。
fn battle_background(e: &Engine, encounter: &str) -> String {
    let p = &e.game.project;
    if let Some(b) = p
        .encounters
        .get(encounter)
        .and_then(|x| x.background.clone())
    {
        return b;
    }
    if let Some(b) = p
        .maps
        .get(&e.state.map)
        .and_then(|m| m.battle_background.clone())
    {
        return b;
    }
    let m = e.map();
    let n = m.cells.len().max(1) as f32;
    let share = |names: &[&str]| {
        m.cells
            .iter()
            .filter(|c| names.contains(&c.as_str()))
            .count() as f32
            / n
    };
    if share(&["floor_stone", "floor_wood"]) > 0.25 {
        "cave".into()
    } else if share(&["water"]) > 0.2 {
        "shore".into()
    } else if share(&["tree"]) > 0.12 {
        "forest".into()
    } else if share(&["dirt", "sand"]) > 0.25 {
        "town".into()
    } else {
        "grass".into()
    }
}

/// 戰鬥中的狀態異常標記（毒、麻、眠），從 x 往右排。
fn draw_status_tags(u: &Ui, list: &[rpg_core::battle::Affliction], x: f32, y: f32) {
    use rpg_schema::model::StatusKind;
    for (i, a) in list.iter().enumerate() {
        let bg = match a.kind {
            StatusKind::Poison => Color::new(0.45, 0.20, 0.60, 1.0),
            StatusKind::Paralysis => Color::new(0.75, 0.60, 0.10, 1.0),
            StatusKind::Sleep => Color::new(0.25, 0.35, 0.70, 1.0),
        };
        let xi = x + i as f32 * 14.0;
        u.rect(xi, y, 13.0, 13.0, bg);
        u.text(a.kind.tag(), xi + 1.0, y, 11.0, WHITE);
    }
}

/// 背景下載好、還沒交給 assets 的圖片。
#[cfg(target_arch = "wasm32")]
type ImageInbox = std::sync::Arc<std::sync::Mutex<Vec<(String, Vec<u8>)>>>;

/// 網頁版讀檔：0.2 秒內讀到就直接進遊戲；超過 0.2 秒才畫「載入中」畫面（issue #20）。
#[cfg(target_arch = "wasm32")]
async fn load_with_splash(path: &'static str) -> Result<String, macroquad::Error> {
    use macroquad::experimental::coroutines::start_coroutine;
    let job = start_coroutine(async move { macroquad::file::load_string(path).await });
    let start = get_time();
    loop {
        if job.is_done() {
            break;
        }
        let t = get_time() - start;
        if t > 0.2 {
            clear_background(Color::new(0.06, 0.07, 0.1, 1.0));
            let (w, h) = (screen_width(), screen_height());
            let label = "Loading...";
            let size = 32.0;
            let dim = measure_text(label, None, size as u16, 1.0);
            draw_text(label, (w - dim.width) / 2.0, h / 2.0 - 10.0, size, WHITE);
            // 沒有進度可報，畫一條來回跑的小方塊
            let bar = 160.0;
            let x0 = (w - bar) / 2.0;
            draw_rectangle_lines(x0, h / 2.0 + 10.0, bar, 8.0, 1.0, GRAY);
            let k = ((t * 1.5).sin() * 0.5 + 0.5) as f32;
            draw_rectangle(x0 + k * (bar - 30.0), h / 2.0 + 10.0, 30.0, 8.0, WHITE);
        }
        next_frame().await;
    }
    job.retrieve()
        .unwrap_or(Err(macroquad::Error::UnknownError("load")))
}

pub async fn run(source: Source) {
    crate::log::line(&format!("記憶體：啟動 {:.1} MB", crate::perf::heap_mb()));

    #[allow(unused_mut)]
    let mut images = std::collections::BTreeMap::new();
    #[cfg(not(target_arch = "wasm32"))]
    let (project, dir, banner): (Option<Project>, Option<PathBuf>, Vec<String>) = match source {
        Source::Dir(d) => match Project::load_dir(&d) {
            Ok(p) => {
                let r = validate(&p);
                if r.ok() {
                    (Some(p), Some(d), Vec::new())
                } else {
                    (None, Some(d), issues_to_lines(&r.errors))
                }
            }
            Err(e) => (None, Some(d), issues_to_lines(&e)),
        },
        Source::Bundle(p, imgs) => {
            images = imgs;
            (Some(*p), None, Vec::new())
        }
        Source::Builtin => (Some(template_project(None)), None, Vec::new()),
    };

    #[cfg(target_arch = "wasm32")]
    let (project, banner): (Option<Project>, Vec<String>) = {
        let _ = source;
        match load_with_splash("game.json").await {
            Ok(t) => {
                match rpg_schema::unbundle(&t).inspect(|_| images = rpg_schema::bundle_images(&t)) {
                    Ok(p) => (Some(p), Vec::new()),
                    Err(e) => (Some(template_project(None)), issues_to_lines(&e)),
                }
            }
            Err(_) => (Some(template_project(None)), Vec::new()),
        }
    };

    let (glyphs, font_chars) = build_font(&needed_chars(project.as_ref(), &banner));
    crate::log::line(&format!(
        "記憶體：字型載入後 {:.1} MB（保留 {} 個字）",
        crate::perf::heap_mb(),
        font_chars.len()
    ));
    let ui = Ui {
        glyphs,
        font_chars,
        tr: Default::default(),
        scale: 1.0,
        ox: 0.0,
        oy: 0.0,
        portrait: false,
        below: 0.0,
        skin: crate::assets::load_skin(),
        time: 0.0,
        theme: Theme::default(),
        pointer: None,
    };

    match (&project, banner.is_empty()) {
        (Some(p), true) => crate::log::line(&format!(
            "載入專案：{}（{} 張地圖）",
            p.config.title,
            p.maps.len()
        )),
        _ => crate::log::line(&format!("專案有錯：{}", banner.join(" | "))),
    }
    #[cfg(not(target_arch = "wasm32"))]
    let root = dir
        .as_ref()
        .and_then(|d| d.parent().map(|p| p.to_path_buf()));
    #[cfg(not(target_arch = "wasm32"))]
    let mut assets = Assets::new(root.clone());
    #[cfg(target_arch = "wasm32")]
    let mut assets = Assets::new();
    if !images.is_empty() {
        crate::log::line(&format!("打包檔附帶 {} 張圖片", images.len()));
        assets.set_embedded(images);
    }
    if let Some(p) = &project {
        assets.set_characters(&p.config.characters);
        assets.set_generated(&p.config);
        assets.set_tile_size(p.config.tile_size());
    }

    #[cfg(not(target_arch = "wasm32"))]
    let watch = dir.as_ref().and_then(|d| {
        let a = root.as_ref().map(|r| r.join("assets"));
        crate::watch::Watch::new(d, a.as_deref())
    });
    #[cfg(not(target_arch = "wasm32"))]
    let save_path = root
        .clone()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("save_1.json");

    let mut app = App {
        last_map: None,
        lang: rpg_schema::i18n::SOURCE_LANG.into(),
        audio: crate::audio::Audio::new(),
        ui,
        assets,
        engine: None,
        project,
        screen: Screen::Title { cursor: 0 },
        title_scene: None,
        title_art: None,
        anim: None,
        trail: Vec::new(),
        trail_prev: Vec::new(),
        move_cooldown: 0.0,
        gp: crate::gamepad::Gamepad::new(),
        dashing: false,
        lighting: true,
        light_cache: std::cell::RefCell::new(None),
        queued_dir: None,
        warp_hold: false,
        pending: None,
        walk: None,
        system: None,
        help: false,
        celebrate: None,
        cut: CutPlay::default(),
        #[cfg(target_arch = "wasm32")]
        image_inbox: None,
        #[cfg(target_arch = "wasm32")]
        images_loaded: 0,
        #[cfg(target_arch = "wasm32")]
        audio_inbox: None,
        fade: 0.0,
        banner,
        pad: Pad::default(),
        enemy_flash: 0.0,
        pops: Vec::new(),
        watcher: Default::default(),
        perf: crate::perf::Perf::new(600),
        autoplay: Autoplay::from_env(),
        violation_codes: Default::default(),
        player_flash: 0.0,
        hurt_row: 0,
        fx: None,
        npc_tween: HashMap::new(),
        typing: (String::new(), 0.0, false),
        fx_seen: 0,
        time: 0.0,
        #[cfg(not(target_arch = "wasm32"))]
        dir,
        #[cfg(not(target_arch = "wasm32"))]
        watch,
        #[cfg(not(target_arch = "wasm32"))]
        reload_at: None,
        #[cfg(not(target_arch = "wasm32"))]
        save_path,
        slot: 1,
        slot_pick: None,
        autosave_map: String::new(),
    };

    if let Some(p) = &app.project {
        app.audio.set_project(p);
    }
    #[cfg(not(target_arch = "wasm32"))]
    app.load_audio_files();
    app.apply_saved_settings();
    #[cfg(target_arch = "wasm32")]
    app.start_image_download().await;
    // 語言：玩家選過的 → 專案預設 → 原文
    let lang = app
        .saved_language()
        .or_else(|| app.project.as_ref().and_then(|p| p.config.language.clone()))
        .unwrap_or_else(|| rpg_schema::i18n::SOURCE_LANG.into());
    app.set_language(&lang, false);
    crate::log::line(&format!(
        "記憶體：圖片與專案載入後 {:.1} MB",
        crate::perf::heap_mb()
    ));
    app.audio.preload().await;
    crate::log::line(&format!(
        "記憶體：音效產生後 {:.1} MB",
        crate::perf::heap_mb()
    ));

    app.ui.begin();
    app.warm_font_cache();
    crate::log::line(&format!(
        "記憶體：字型快取後 {:.1} MB",
        crate::perf::heap_mb()
    ));

    #[cfg(not(target_arch = "wasm32"))]
    let mut frame_clock = std::time::Instant::now();
    loop {
        if app.project.is_none() && app.engine.is_none() {
            // 一開始就有錯：等檔案修好
            app.ui.begin();
            #[cfg(not(target_arch = "wasm32"))]
            app.update();
            clear_background(BLACK);
            app.ui
                .rect(0.0, 0.0, VW, VH, Color::new(0.07, 0.07, 0.12, 1.0));
            app.ui.text_center(
                "等待專案修正……（存檔後會自動重新載入）",
                VW / 2.0,
                170.0,
                16.0,
                DIM,
            );
            app.draw_banner();
            next_frame().await;
            continue;
        }
        app.perf.begin();
        app.update();
        app.perf.mark(0);
        app.perf.mark(1);
        app.draw();
        app.perf.mark(2);
        app.sync_audio().await;
        app.perf.mark(3);
        // 換地圖：移除上一張地圖用不到的圖
        let map_now = app.engine.as_ref().map(|e| e.state.map.clone());
        if map_now != app.last_map {
            if app.last_map.is_some() {
                let n = app.assets.evict_untouched();
                if n > 0 {
                    crate::log::line(&format!(
                        "換地圖，移除 {n} 張用不到的圖（剩 {} 張）",
                        app.assets.cache_len()
                    ));
                }
            }
            app.last_map = map_now;
        }
        let cache = app.assets.loaded_total();
        app.perf.end(cache);
        if app
            .autoplay
            .as_ref()
            .is_some_and(|a| app.perf.frame_count() >= a.frames)
        {
            let summary = app.perf.summary();
            let text = serde_json::to_string_pretty(&summary).unwrap_or_default();
            crate::log::line(&format!("自動遊玩結束：{text}"));
            match std::env::var("RPG_PERF_OUT") {
                Ok(path) => {
                    let _ = std::fs::write(path, &text);
                }
                Err(_) => println!("{text}"),
            }
            std::process::exit(0);
        }
        // 桌面版更新上限每秒 60 張（高更新率螢幕不用跟著跑 144 張；自動遊玩測試不限）
        #[cfg(not(target_arch = "wasm32"))]
        if app.autoplay.is_none() {
            let min = std::time::Duration::from_micros(16_400);
            let spent = frame_clock.elapsed();
            if spent < min {
                std::thread::sleep(min - spent);
            }
        }
        next_frame().await;
        #[cfg(not(target_arch = "wasm32"))]
        {
            frame_clock = std::time::Instant::now();
        }
    }
}

#[cfg(test)]
mod cull_and_order_tests {
    use super::*;

    fn placeholder_drawable(x: f32, bottom: f32, kind: DrawKind) -> Drawable {
        Drawable {
            bottom,
            sprite: Sprite::Placeholder(Color::new(1.0, 1.0, 1.0, 1.0), String::new()),
            x,
            w: T,
            h: T,
            kind,
        }
    }

    #[test]
    fn title_buttons_stay_on_screen_without_overlap() {
        // 最多三個選項；最後一個要留空間給下面的操作提示（y = 334）
        for i in 0..3 {
            let (x, y, w, h) = title_button(i);
            assert!(x >= 0.0 && x + w <= VW && y + h < 334.0);
            assert!(y + h < title_button(i + 1).1);
            let center = vec2(x + w / 2.0, y + h / 2.0);
            assert_eq!((0..3).find(|&k| in_rect(center, title_button(k))), Some(i));
        }
    }

    #[test]
    fn menu_row_splits_in_every_language() {
        assert_eq!(split_label("武器　鐵劍"), ("武器", "鐵劍"));
        assert_eq!(split_label("Weapon  Iron Sword"), ("Weapon", "Iron Sword"));
        assert_eq!(split_label("只有名稱"), ("只有名稱", ""));
    }

    #[test]
    fn screen_box_only_rejects_fully_outside() {
        assert!(ScreenBox::new(0.0, 0.0, VW, VH).on_screen());
        assert!(ScreenBox::new(-10.0, 100.0, 1.0, 120.0).on_screen());
        assert!(ScreenBox::new(VW - 1.0, 100.0, VW + 10.0, 120.0).on_screen());
        assert!(ScreenBox::new(100.0, VH - 1.0, 120.0, VH + 10.0).on_screen());
        assert!(!ScreenBox::new(-100.0, 100.0, -CULL_MARGIN - 0.1, 120.0).on_screen());
        assert!(!ScreenBox::new(VW + CULL_MARGIN + 0.1, 100.0, VW + 100.0, 120.0).on_screen());
        assert!(!ScreenBox::new(100.0, -100.0, 120.0, -CULL_MARGIN - 0.1).on_screen());
        assert!(!ScreenBox::new(100.0, VH + CULL_MARGIN + 0.1, 120.0, VH + 100.0).on_screen());
    }

    #[test]
    fn large_sprite_stays_visible_while_its_corner_is_on_screen() {
        // 比一格大的圖：左上角在畫面外，但右下角還看得到就要畫
        assert!(plain_sprite_box(-80.0, -100.0, 100.0, 120.0, false).on_screen());
        assert!(!plain_sprite_box(-120.0, -100.0, 100.0, 120.0, false).on_screen());
        // 方形的走路圖會放大兩倍，外框也要跟著變大
        let b = plain_sprite_box(0.0, 100.0, T, T, true);
        assert_eq!(b, ScreenBox::new(-T / 2.0, 100.0 - T, T * 1.5, 100.0 + T));
    }

    /// 取出原始碼裡的字串（略過註解與測試），附上它所在敘述前面的程式碼。
    fn source_strings(src: &str) -> Vec<(String, String)> {
        let src = src.split("#[cfg(test)]\nmod ").next().unwrap();
        let mut out = Vec::new();
        for (i, line) in src.lines().enumerate() {
            let code = line.trim_start();
            if code.starts_with("//") {
                continue;
            }
            // 呼叫寫成多行時，函式名稱在前幾行
            let mut before: Vec<&str> = Vec::new();
            for prev in src.lines().take(i).collect::<Vec<_>>().into_iter().rev() {
                if prev.ends_with([';', '{', '}']) {
                    break;
                }
                before.push(prev.trim());
            }
            before.reverse();
            let parts: Vec<&str> = code.split('"').collect();
            for (k, text) in parts.iter().enumerate().skip(1).step_by(2) {
                let lead = format!("{}{}", before.concat(), parts[..k].concat());
                out.push((lead, text.to_string()));
            }
        }
        out
    }

    #[test]
    fn interface_text_has_english() {
        let cjk = |s: &str| s.chars().any(|c| ('\u{3400}'..='\u{9fff}').contains(&c));
        // 只寫進記錄檔或回傳給外部工具，不會畫在畫面上
        let not_shown = ["進入戰鬥", "戰鬥結束", "資料格式錯誤：{e}"];
        let src = include_str!("app.rs").replace("\r\n", "\n");
        let en = rpg_schema::i18n::Translator::new(None, "en");
        let mut checked = 0;
        let mut missing = Vec::new();
        for (lead, text) in source_strings(&src) {
            if !cjk(&text)
                || lead.contains("log::line(")
                || lead.ends_with(".expect(")
                || not_shown.contains(&text.as_str())
            {
                continue;
            }
            checked += 1;
            // {name} 這類空位填入英數字，模擬執行時的句子
            let mut shown = String::new();
            let mut rest = text.as_str();
            while let Some((head, tail)) = rest.split_once('{') {
                shown.push_str(head);
                shown.push('7');
                rest = tail.split_once('}').map_or("", |(_, t)| t);
            }
            shown.push_str(rest);
            if cjk(&en.t(&shown)) {
                missing.push(text);
            }
        }
        assert!(checked > 80, "只找到 {checked} 句，掃描可能壞了");
        assert!(missing.is_empty(), "英文介面漏翻：{missing:#?}");
    }

    #[test]
    fn interface_text_is_in_builtin_font() {
        let face = ttf_parser::Face::parse(crate::assets::FONT_BYTES, 0).unwrap();
        let src = include_str!("app.rs").replace("\r\n", "\n");
        let mut texts: Vec<String> = source_strings(&src)
            .into_iter()
            .filter(|(lead, _)| !lead.contains("log::line("))
            .map(|(_, text)| text)
            .collect();
        for (zh, en) in rpg_schema::i18n::ENGINE_EN {
            texts.push(zh.to_string());
            texts.push(en.to_string());
        }
        let missing: std::collections::BTreeSet<char> = texts
            .iter()
            .flat_map(|t| t.chars())
            .filter(|c| !c.is_control() && face.glyph_index(*c).is_none())
            .collect();
        assert!(missing.is_empty(), "內建字型沒有這些字：{missing:?}");
    }

    #[test]
    fn settings_button_does_not_cover_menu() {
        let overlap = |a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)| {
            a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
        };
        let mut e = Engine::new(compile(&rpg_schema::template_project(None)), 1);
        assert_eq!(settings_button(Some(&e.mode)), SETTINGS_BUTTON);
        e.press(Input::Cancel);
        assert!(matches!(e.mode, Mode::Menu(_)));
        let r = settings_button(Some(&e.mode));
        assert!(
            !MENU_PANELS.iter().any(|p| overlap(r, *p)),
            "蓋住面板：{r:?}"
        );
        assert!(!overlap(r, MENU_CLOSE), "蓋住關閉按鈕：{r:?}");
        assert!(r.0 + r.2 <= VW && r.1 + r.3 <= VH, "超出畫面：{r:?}");
    }

    #[test]
    fn portrait_shows_whole_head_of_generated_sheet() {
        use crate::assets::GENERATED_HEAD_TOP;
        use rpg_schema::charagen::{render_sheet, FRAME_W, SHEET_W};
        let frame16 = vec2(16.0, 32.0);
        let r = head_rect(frame16, GENERATED_HEAD_TOP);
        // 內建圖與參數角色正面第一格的頭部在第 6～17 列（issue #102）
        let sheet = render_sheet(None);
        let opaque = |y: u32| (0..FRAME_W).any(|x| sheet[((y * SHEET_W + x) * 4 + 3) as usize] > 0);
        assert_eq!((0..32).find(|&y| opaque(y)), Some(6), "頭頂的位置變了");
        assert!(r.y <= 6.0 && r.y + r.h >= 18.0, "頭部沒有完整裁進來：{r:?}");
        // 自備的 64×128 走路圖從最上面裁；64×64 一格的不受 head_top 影響
        assert_eq!(head_rect(frame16, 0.0), Rect::new(0.0, 0.0, 16.0, 16.0));
        let frame64 = vec2(64.0, 64.0);
        assert_eq!(
            head_rect(frame64, 0.0),
            Rect::new(64.0 * 0.28, 64.0 * 0.15, 64.0 * 0.44, 64.0 * 0.44)
        );
    }

    #[test]
    fn walker_bounds_cover_two_tile_character_and_breathing() {
        let frame16 = vec2(16.0, 32.0);
        let b = walker_box(0.0, 0.0, frame16, 32.0, 1.0);
        assert_eq!(b, ScreenBox::new(0.0, 2.0 - 2.0 * T, T, 2.0));
        // 呼吸放大時上面多出一點，不可在邊緣突然被裁掉
        let breath = walker_box(0.0, 0.0, frame16, 32.0, 1.03);
        assert!(breath.top < b.top);
        assert_eq!(breath.bottom, b.bottom);
        // 64×64 的 LPC 走路圖左右各比格子寬，依專案格子大小換算
        let lpc = walker_box(100.0, 200.0, vec2(64.0, 64.0), 32.0, 1.0);
        assert_eq!(lpc.left, 100.0 - T / 2.0);
        assert_eq!(lpc.right, 100.0 + T * 1.5);
        assert_eq!(lpc.bottom, 200.0 - 2.0);
        assert_eq!(lpc.top, lpc.bottom - 2.0 * T);
    }

    #[test]
    fn breathing_and_hopping_bounds_follow_scale_and_hop() {
        let still = scaled_sprite_box(10.0, 100.0, T, T, true, false, 1.0);
        let breath = scaled_sprite_box(10.0, 100.0, T, T, true, false, 1.03);
        assert!(breath.top < still.top);
        assert_eq!(breath.left, still.left);
        assert_eq!(breath.right, still.right);

        let normal = placeholder_drawable(
            10.0,
            200.0,
            DrawKind::Hopping {
                hop: 0.0,
                squash: 1.0,
                flip: false,
            },
        );
        let hop = placeholder_drawable(
            10.0,
            200.0,
            DrawKind::Hopping {
                hop: -3.0,
                squash: 1.0,
                flip: false,
            },
        );
        assert_eq!(hop.bounds(32.0).top, normal.bounds(32.0).top - 3.0);
    }

    #[test]
    fn offscreen_drawable_and_head_mark_culling() {
        let near = placeholder_drawable(100.0, 10.0, DrawKind::Plain);
        assert!(near.bounds(32.0).on_screen());
        let far = placeholder_drawable(100.0, -T - CULL_MARGIN - 1.0, DrawKind::Plain);
        assert!(!far.bounds(32.0).on_screen());
        let right = placeholder_drawable(VW + T + CULL_MARGIN + 1.0, 100.0, DrawKind::Plain);
        assert!(!right.bounds(32.0).on_screen());

        // 身體在畫面下方外面，頭上記號仍可能露在畫面裡，要單獨判斷
        let mark_top = VH + 3.0;
        assert!(head_mark_box(100.0, mark_top).on_screen());
        assert!(!head_mark_box(100.0, VH + 30.0).on_screen());
        assert!(!head_mark_box(100.0, -30.0).on_screen());
    }

    #[test]
    fn shadows_are_drawn_before_all_bodies_in_original_order() {
        let tall = vec![
            placeholder_drawable(100.0, 5.0 * T, DrawKind::Plain),
            placeholder_drawable(
                100.0,
                6.0 * T,
                DrawKind::Walker {
                    row: 0,
                    col: 0,
                    breath: 1.0,
                },
            ),
            placeholder_drawable(100.0, 4.0 * T, DrawKind::Breathing { breath: 1.02 }),
            placeholder_drawable(
                100.0,
                7.0 * T,
                DrawKind::Hopping {
                    hop: 0.0,
                    squash: 1.0,
                    flip: false,
                },
            ),
        ];
        let order: Vec<(DrawPass, f32)> = draw_passes(&tall).map(|(p, d)| (p, d.bottom)).collect();
        assert_eq!(
            order,
            vec![
                (DrawPass::Shadow, 6.0 * T),
                (DrawPass::Shadow, 4.0 * T),
                (DrawPass::Shadow, 7.0 * T),
                (DrawPass::Body, 5.0 * T),
                (DrawPass::Body, 6.0 * T),
                (DrawPass::Body, 4.0 * T),
                (DrawPass::Body, 7.0 * T),
            ]
        );
    }
}
