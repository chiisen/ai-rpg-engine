//! 用參數產生音效與背景音樂（對應 RPG Reactor 的 Sound Effect Generator）。
//! 輸出 22050 Hz、16 位元、單聲道的 WAV 位元組，播放器直接載入，不需要音檔。

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub const SAMPLE_RATE: u32 = 22050;

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Wave {
    #[default]
    Square,
    Triangle,
    Saw,
    Sine,
    /// 雜訊（爆炸、打擊）。
    Noise,
}

/// 一個音效。欄位都有預設值。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct SoundSpec {
    pub wave: Wave,
    /// 起始音高（Hz）。
    pub freq: f32,
    /// 結束音高（Hz），寫了就會滑音。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub freq_end: Option<f32>,
    /// 長度（秒）。
    pub duration: f32,
    /// 音量 0～1。
    pub volume: f32,
    /// 琶音：依序跳的半音數，例如 [0, 4, 7, 12] 是大三和弦往上。每個音長度平分 duration。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub arpeggio: Vec<i32>,
}

impl Default for SoundSpec {
    fn default() -> Self {
        SoundSpec {
            wave: Wave::Square,
            freq: 440.0,
            freq_end: None,
            duration: 0.15,
            volume: 0.5,
            arpeggio: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Scale {
    #[default]
    Major,
    Minor,
    Pentatonic,
    /// 和聲小調，帶一點異國或緊張感。
    Harmonic,
}

/// 背景音樂參數。播放器依參數產生一段可循環的旋律加低音。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct MusicSpec {
    /// 每分鐘拍數。
    pub tempo: u32,
    pub scale: Scale,
    /// 主音，例如 C4、A3、F#4。
    pub root: String,
    /// 旋律音色。
    pub wave: Wave,
    /// 小節數（每小節 4 拍），4～32。
    pub bars: u32,
    /// 亂數種子：同樣的參數和種子會產生同樣的曲子；不寫就用曲名決定。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
    /// 音量 0～1。
    pub volume: f32,
    /// 是否有低音。
    pub bass: bool,
}

impl Default for MusicSpec {
    fn default() -> Self {
        MusicSpec {
            tempo: 96,
            scale: Scale::Major,
            root: "C4".into(),
            wave: Wave::Square,
            bars: 8,
            seed: None,
            volume: 0.3,
            bass: true,
        }
    }
}

/// 播放器會用到的事件音效名稱。
pub const SOUND_EVENTS: &[&str] = &[
    "cursor",
    "confirm",
    "chest",
    "door",
    "encounter",
    "hit",
    "hurt",
    "victory",
    "defeat",
    "level_up",
    "buy",
    "heal",
    "save",
    "quest",
    "fanfare",
    "error",
];

/// 內建事件音效。project.json 的 sounds 可以用同名覆蓋。
pub fn builtin_sound(name: &str) -> Option<SoundSpec> {
    let s = |wave, freq, freq_end, duration, volume, arp: &[i32]| SoundSpec {
        wave,
        freq,
        freq_end,
        duration,
        volume,
        arpeggio: arp.to_vec(),
    };
    Some(match name {
        "cursor" => s(Wave::Square, 880.0, None, 0.04, 0.25, &[]),
        "confirm" => s(Wave::Square, 660.0, Some(990.0), 0.07, 0.3, &[]),
        "chest" => s(Wave::Square, 523.0, None, 0.32, 0.4, &[0, 4, 7, 12]),
        "door" => s(Wave::Triangle, 220.0, Some(110.0), 0.18, 0.5, &[]),
        "encounter" => s(Wave::Saw, 300.0, Some(900.0), 0.35, 0.35, &[]),
        "hit" => s(Wave::Noise, 800.0, Some(200.0), 0.12, 0.5, &[]),
        "hurt" => s(Wave::Square, 220.0, Some(90.0), 0.18, 0.45, &[]),
        "victory" => s(Wave::Square, 523.0, None, 0.6, 0.4, &[0, 4, 7, 12, 7, 12]),
        "defeat" => s(Wave::Triangle, 330.0, None, 0.8, 0.45, &[0, -2, -4, -7]),
        "level_up" => s(Wave::Square, 587.0, None, 0.5, 0.4, &[0, 5, 9, 12, 17]),
        "buy" => s(Wave::Square, 1046.0, None, 0.14, 0.3, &[0, 7]),
        "heal" => s(Wave::Sine, 440.0, Some(880.0), 0.35, 0.45, &[]),
        "save" => s(Wave::Triangle, 659.0, None, 0.5, 0.45, &[0, 7, 12, 19]),
        "quest" => s(Wave::Square, 440.0, None, 0.45, 0.35, &[0, 4, 7, 11, 12]),
        // 任務完成演出：較長的上行琶音
        "fanfare" => s(
            Wave::Square,
            523.0,
            None,
            1.2,
            0.4,
            &[0, 4, 7, 12, 7, 12, 16, 19, 24],
        ),
        "error" => s(Wave::Square, 180.0, None, 0.15, 0.35, &[]),
        _ => return None,
    })
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }
    fn range(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
}

fn osc(wave: Wave, phase: f32, rng: &mut Rng) -> f32 {
    let p = phase.fract();
    match wave {
        Wave::Square => {
            if p < 0.5 {
                1.0
            } else {
                -1.0
            }
        }
        Wave::Triangle => 4.0 * (p - 0.5).abs() - 1.0,
        Wave::Saw => 2.0 * p - 1.0,
        Wave::Sine => (p * std::f32::consts::TAU).sin(),
        Wave::Noise => (rng.range(2000) as f32 / 1000.0) - 1.0,
    }
}

/// 把一段音（固定音高或滑音）疊加到 buf。
#[allow(clippy::too_many_arguments)]
fn tone(
    buf: &mut [f32],
    start: usize,
    len: usize,
    wave: Wave,
    f0: f32,
    f1: f32,
    vol: f32,
    rng: &mut Rng,
) {
    let mut phase = 0.0f32;
    let attack = (SAMPLE_RATE as f32 * 0.004) as usize;
    let mut noise_hold = 0.0;
    for i in 0..len {
        let idx = start + i;
        if idx >= buf.len() {
            break;
        }
        let t = i as f32 / len.max(1) as f32;
        let f = f0 + (f1 - f0) * t;
        phase += f / SAMPLE_RATE as f32;
        let env = if i < attack {
            i as f32 / attack as f32
        } else {
            (1.0 - t).powf(1.5)
        };
        let v = if wave == Wave::Noise {
            // 雜訊依音高決定更新頻率，聽起來比較像「沙」或「咚」
            if phase >= 1.0 || i == 0 {
                phase = phase.fract();
                noise_hold = osc(Wave::Noise, 0.0, rng);
            }
            noise_hold
        } else {
            osc(wave, phase, rng)
        };
        buf[idx] += v * env * vol;
    }
}

fn to_wav(samples: &[f32]) -> Vec<u8> {
    let data_len = samples.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // 單聲道
    out.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    out.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        let v = (s.clamp(-1.0, 1.0) * 32000.0) as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

fn semitone(f: f32, n: i32) -> f32 {
    f * 2f32.powf(n as f32 / 12.0)
}

/// 產生音效 WAV。
pub fn render_sound(s: &SoundSpec) -> Vec<u8> {
    let dur = s.duration.clamp(0.01, 5.0);
    let total = (dur * SAMPLE_RATE as f32) as usize;
    let mut buf = vec![0.0f32; total];
    let mut rng = Rng(7);
    let vol = s.volume.clamp(0.0, 1.0) * 0.8;
    let f0 = s.freq.clamp(20.0, 8000.0);
    if s.arpeggio.is_empty() {
        let f1 = s.freq_end.unwrap_or(f0).clamp(20.0, 8000.0);
        tone(&mut buf, 0, total, s.wave, f0, f1, vol, &mut rng);
    } else {
        let n = s.arpeggio.len();
        let step = total / n;
        for (i, st) in s.arpeggio.iter().enumerate() {
            let f = semitone(f0, *st);
            let len = if i + 1 == n { total - step * i } else { step };
            tone(&mut buf, step * i, len, s.wave, f, f, vol, &mut rng);
        }
    }
    to_wav(&buf)
}

/// 音名轉頻率：C4 = 261.63 Hz，支援升記號 #。
pub fn note_freq(name: &str) -> Option<f32> {
    let b = name.as_bytes();
    let base = match b.first()?.to_ascii_uppercase() {
        b'C' => 0,
        b'D' => 2,
        b'E' => 4,
        b'F' => 5,
        b'G' => 7,
        b'A' => 9,
        b'B' => 11,
        _ => return None,
    };
    let (sharp, rest) = if b.get(1) == Some(&b'#') {
        (1, &name[2..])
    } else {
        (0, &name[1..])
    };
    let octave: i32 = rest.parse().ok()?;
    let midi = (octave + 1) * 12 + base + sharp;
    Some(440.0 * 2f32.powf((midi - 69) as f32 / 12.0))
}

fn fnv(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// 沒有寫 music 參數的曲名，依名稱猜一個合適的預設：
/// 名稱含 battle 是快節奏小調，含 forest／cave／dungeon／night 是小調，其他是大調。
pub fn default_music(name: &str) -> MusicSpec {
    let n = name.to_ascii_lowercase();
    let mut m = MusicSpec::default();
    if n.contains("battle") || n.contains("boss") {
        m.tempo = 150;
        m.scale = Scale::Harmonic;
        m.root = "A3".into();
        m.wave = Wave::Saw;
        m.volume = 0.25;
    } else if ["forest", "cave", "dungeon", "night", "dark"]
        .iter()
        .any(|k| n.contains(k))
    {
        m.tempo = 84;
        m.scale = Scale::Minor;
        m.root = "D4".into();
        m.wave = Wave::Triangle;
    } else if n.contains("title") {
        m.tempo = 80;
        m.scale = Scale::Pentatonic;
    }
    m
}

/// 產生一段可循環的背景音樂 WAV。
pub fn render_music(name: &str, m: &MusicSpec) -> Vec<u8> {
    let scale: &[i32] = match m.scale {
        Scale::Major => &[0, 2, 4, 5, 7, 9, 11],
        Scale::Minor => &[0, 2, 3, 5, 7, 8, 10],
        Scale::Pentatonic => &[0, 2, 4, 7, 9],
        Scale::Harmonic => &[0, 2, 3, 5, 7, 8, 11],
    };
    // 和弦進行（以音階級數表示）：大調 I–V–vi–IV，其他 i–VI–III–VII
    let prog: [usize; 4] = match m.scale {
        Scale::Major | Scale::Pentatonic => [0, 4, 5, 3],
        _ => [0, 5, 2, 6],
    };
    let root = note_freq(&m.root).unwrap_or(261.63);
    let tempo = m.tempo.clamp(40, 240) as f32;
    let bars = m.bars.clamp(4, 32) as usize;
    let beat = 60.0 / tempo;
    let eighth = (beat / 2.0 * SAMPLE_RATE as f32) as usize;
    let total = eighth * 8 * bars;
    let mut buf = vec![0.0f32; total];
    let mut rng = Rng(m.seed.unwrap_or_else(|| fnv(name)));
    let vol = m.volume.clamp(0.0, 1.0);
    let degree_to_semi = |d: i32| -> i32 {
        let n = scale.len() as i32;
        let oct = d.div_euclid(n);
        scale[d.rem_euclid(n) as usize] + 12 * oct
    };
    // 先做兩小節的主題，再重複並加變化
    let motif_len = 16;
    let mut motif: Vec<Option<i32>> = Vec::with_capacity(motif_len);
    let mut d: i32 = 0;
    for i in 0..motif_len {
        if i % 4 != 0 && rng.range(5) == 0 {
            motif.push(None);
            continue;
        }
        let step = [-2, -1, -1, 0, 1, 1, 2, 3][rng.range(8) as usize];
        d = (d + step).clamp(-2, scale.len() as i32 + 3);
        motif.push(Some(d));
    }
    for bar in 0..bars {
        let chord = prog[bar % 4] as i32;
        for e in 0..8 {
            let i = bar * 8 + e;
            let start = i * eighth;
            // 旋律：偶數段落用主題，奇數段落在主題上加和弦偏移與隨機變化
            let mi = (bar % 2) * 8 + e;
            let mut note = motif[mi];
            if (bar / 2) % 2 == 1 {
                note = note.map(|n| n + chord / 2);
                if rng.range(4) == 0 {
                    note = note.map(|n| n + 1);
                }
            }
            if let Some(n) = note {
                let f = semitone(root, degree_to_semi(n));
                let len = if e % 2 == 0 && rng.range(3) == 0 {
                    eighth * 2
                } else {
                    eighth
                };
                tone(&mut buf, start, len, m.wave, f, f, vol * 0.55, &mut rng);
            }
            // 低音：每拍彈和弦根音，低兩個八度
            if m.bass && e % 2 == 0 {
                let f = semitone(
                    root,
                    degree_to_semi(chord) - 24 + if e == 4 { 12 } else { 0 },
                );
                tone(
                    &mut buf,
                    start,
                    eighth * 2,
                    Wave::Triangle,
                    f,
                    f,
                    vol * 0.7,
                    &mut rng,
                );
            }
        }
    }
    to_wav(&buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sounds_and_music() {
        for n in SOUND_EVENTS {
            let w = render_sound(&builtin_sound(n).unwrap());
            assert_eq!(&w[..4], b"RIFF");
            assert!(w.len() > 44 + 100);
        }
        assert!((note_freq("A4").unwrap() - 440.0).abs() < 0.01);
        assert!((note_freq("C4").unwrap() - 261.63).abs() < 0.05);
        assert!((note_freq("F#3").unwrap() - 185.0).abs() < 0.1);
        let a = render_music("town_peaceful", &default_music("town_peaceful"));
        let b = render_music("town_peaceful", &default_music("town_peaceful"));
        assert_eq!(a, b, "同樣的參數要產生同樣的曲子");
        let c = render_music("forest_dark", &default_music("forest_dark"));
        assert_ne!(a, c);
        // 96 BPM、8 小節 = 20 秒
        let secs = (a.len() - 44) as f32 / 2.0 / SAMPLE_RATE as f32;
        assert!((secs - 20.0).abs() < 0.1, "{secs}");
    }
}
