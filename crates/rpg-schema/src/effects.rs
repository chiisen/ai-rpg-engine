//! 資料化的技能特效（issue #66）：project.json 的 effects 寫粒子參數，技能的 effect 寫名稱就用。
//!
//! 粒子的位置、大小、顏色由這裡算（純函式、不用亂數狀態），播放器和 MCP 的 render_effect 共用，
//! 畫出來才會一樣。

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 一個特效的參數。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct EffectSpec {
    /// 主要顏色 #RRGGBB。
    pub color: String,
    /// 第二個顏色：粒子在兩色之間變化；不寫就只用主要顏色。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color2: Option<String>,
    /// 粒子數量，1～200，預設 16。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
    /// 形狀：circle（預設）、square、spark（細長的光）、ring（一圈圈擴散的環）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<ParticleShape>,
    /// 動法：burst（預設，從中心炸開）、rise（往上飄）、fall（從上面落下）、
    /// converge（從四周收攏）、spiral（繞著轉）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion: Option<ParticleMotion>,
    /// 播放秒數，0.2～3，預設 0.7。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds: Option<f32>,
    /// 粒子大小（像素，敵人圖原寸時），1～40，預設 4。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<f32>,
    /// 散開的範圍（像素），10～300，預設 70。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spread: Option<f32>,
    /// 開始時整片閃一下白光。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flash: bool,
    /// 播放時的音效名稱（事件音效、project.json 的 sounds 或 assets/audio 的音檔）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ParticleShape {
    Circle,
    Square,
    Spark,
    Ring,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ParticleMotion {
    Burst,
    Rise,
    Fall,
    Converge,
    Spiral,
}

pub const MAX_PARTICLES: u32 = 200;

/// 畫一個粒子需要的東西（座標相對於特效中心，已乘上縮放）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Particle {
    pub x: f32,
    pub y: f32,
    /// 大小（圓的半徑、方塊邊長的一半、光條長度的一半、環的半徑）。
    pub size: f32,
    /// spark 的方向（弧度）。
    pub angle: f32,
    pub rgba: [f32; 4],
    pub shape: ParticleShape,
}

/// #RRGGBB 轉成 0～1 的顏色。
pub fn parse_color(s: &str) -> Option<[f32; 3]> {
    let h = s.strip_prefix('#')?;
    if h.len() != 6 || !h.is_ascii() {
        return None;
    }
    let v = |i: usize| {
        u8::from_str_radix(&h[i..i + 2], 16)
            .ok()
            .map(|x| x as f32 / 255.0)
    };
    Some([v(0)?, v(2)?, v(4)?])
}

impl EffectSpec {
    pub fn seconds(&self) -> f32 {
        self.seconds.unwrap_or(0.7).clamp(0.2, 3.0)
    }
    pub fn count(&self) -> u32 {
        self.count.unwrap_or(16).clamp(1, MAX_PARTICLES)
    }
    fn size(&self) -> f32 {
        self.size.unwrap_or(4.0).clamp(1.0, 40.0)
    }
    fn spread(&self) -> f32 {
        self.spread.unwrap_or(70.0).clamp(10.0, 300.0)
    }

    /// 經過 t 秒時的所有粒子（scale 是特效大小倍率，敵人原寸是 1）。
    pub fn particles(&self, t: f32, scale: f32) -> Vec<Particle> {
        let dur = self.seconds();
        let k = (t / dur).clamp(0.0, 1.0);
        let fade = 1.0 - k;
        let c1 = parse_color(&self.color).unwrap_or([1.0, 1.0, 1.0]);
        let c2 = self.color2.as_deref().and_then(parse_color).unwrap_or(c1);
        let n = self.count();
        let shape = self.shape.unwrap_or(ParticleShape::Circle);
        let motion = self.motion.unwrap_or(ParticleMotion::Burst);
        let spread = self.spread() * scale;
        let size = self.size() * scale.max(0.4);
        let mut out = Vec::with_capacity(n as usize);
        for i in 0..n {
            // 每個粒子固定的「亂數」（黃金角），每次算都一樣
            let r = ((i as f32 + 1.0) * 0.618_034).fract();
            let a = i as f32 * 2.399_963 + r;
            let (x, y) = match motion {
                ParticleMotion::Burst => {
                    let d = k * spread * (0.5 + r * 0.5);
                    (a.cos() * d, a.sin() * d * 0.7 - k * spread * 0.2)
                }
                ParticleMotion::Rise => {
                    let p = (k * 1.2 + r) % 1.0;
                    (
                        (a.sin()) * spread * 0.6 + (t * 6.0 + i as f32).sin() * 4.0 * scale,
                        spread * 0.3 - p * spread,
                    )
                }
                ParticleMotion::Fall => {
                    let p = (k * 1.4 + r) % 1.0;
                    (a.sin() * spread * 0.6, -spread + p * spread * 1.2)
                }
                ParticleMotion::Converge => {
                    let d = (1.0 - k) * spread * (0.6 + r * 0.4) + 4.0 * scale;
                    (a.cos() * d, a.sin() * d * 0.7)
                }
                ParticleMotion::Spiral => {
                    let d = spread * (0.2 + k * 0.8) * (0.5 + r * 0.5);
                    let aa = a + k * 6.0;
                    (aa.cos() * d, aa.sin() * d * 0.7)
                }
            };
            let m = r;
            let col = [
                c1[0] + (c2[0] - c1[0]) * m,
                c1[1] + (c2[1] - c1[1]) * m,
                c1[2] + (c2[2] - c1[2]) * m,
                fade,
            ];
            let (sz, angle) = match shape {
                ParticleShape::Ring => (spread * k * (0.4 + r * 0.6), 0.0),
                ParticleShape::Spark => (size * 2.5, a),
                _ => (size * (0.7 + r * 0.6), 0.0),
            };
            out.push(Particle {
                x,
                y,
                size: sz,
                angle,
                rgba: col,
                shape,
            });
        }
        out
    }

    /// 開場白光的透明度（flash 開著才有）。
    pub fn flash_alpha(&self, t: f32) -> f32 {
        if !self.flash {
            return 0.0;
        }
        (1.0 - t / 0.25).clamp(0.0, 1.0) * 0.6
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> EffectSpec {
        serde_json::from_str(r##"{"color":"#ff8800","color2":"#ffee00","count":200,"shape":"spark","motion":"spiral"}"##).unwrap()
    }

    #[test]
    fn particles_are_deterministic_and_capped() {
        let s = spec();
        assert_eq!(s.particles(0.3, 1.0), s.particles(0.3, 1.0));
        assert_eq!(s.particles(0.3, 1.0).len(), 200);
        let mut big = s.clone();
        big.count = Some(5000);
        assert_eq!(big.particles(0.1, 1.0).len(), MAX_PARTICLES as usize);
    }

    #[test]
    fn fades_out_by_the_end() {
        let s = spec();
        assert!(s
            .particles(s.seconds(), 1.0)
            .iter()
            .all(|p| p.rgba[3] <= 0.001));
    }

    #[test]
    fn many_particles_are_cheap() {
        // 效能：200 顆粒子算 600 幀（10 秒）要很快
        let s = spec();
        let t0 = std::time::Instant::now();
        let mut n = 0;
        for f in 0..600 {
            n += s.particles(f as f32 / 60.0 % 0.7, 1.0).len();
        }
        assert_eq!(n, 120_000);
        assert!(t0.elapsed().as_millis() < 500, "{:?}", t0.elapsed());
    }
}
