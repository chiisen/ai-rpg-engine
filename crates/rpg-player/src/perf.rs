//! 效能統計：每幀時間拆解、跟硬體無關的計數器（新建貼圖、繪圖次數、記憶體配置）、F3 面板、慢幀記錄。
//!
//! 記憶體用自己的配置器計數（跨平台，不需要作業系統 API），看得出「越用越多」。

use std::alloc::{GlobalAlloc, Layout, System};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};

use serde::Serialize;

/// 計數配置器：記下目前配置的位元組數與累計配置次數。
pub struct CountingAlloc;

static HEAP_BYTES: AtomicUsize = AtomicUsize::new(0);

/// 目前程式自己配置的記憶體（MB），不含顯示卡驅動與作業系統的部分。
pub fn heap_mb() -> f64 {
    HEAP_BYTES.load(Relaxed) as f64 / 1024.0 / 1024.0
}
static ALLOCS: AtomicU64 = AtomicU64::new(0);

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(l) };
        if !p.is_null() {
            HEAP_BYTES.fetch_add(l.size(), Relaxed);
            ALLOCS.fetch_add(1, Relaxed);
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) };
        HEAP_BYTES.fetch_sub(l.size(), Relaxed);
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
        let q = unsafe { System.realloc(p, l, new) };
        if !q.is_null() {
            HEAP_BYTES.fetch_add(new, Relaxed);
            HEAP_BYTES.fetch_sub(l.size(), Relaxed);
            ALLOCS.fetch_add(1, Relaxed);
        }
        q
    }
}

static TEXTURES: AtomicU64 = AtomicU64::new(0);
static FONT_REBUILDS: AtomicU64 = AtomicU64::new(0);

/// 字型快取重建時呼叫。
pub fn count_font_rebuild() {
    FONT_REBUILDS.fetch_add(1, Relaxed);
}
static DRAWS: AtomicU64 = AtomicU64::new(0);

/// 建立貼圖時呼叫。
pub fn count_texture() {
    TEXTURES.fetch_add(1, Relaxed);
}
/// 每次畫圖（貼圖、方塊、文字）時呼叫。
pub fn count_draw() {
    DRAWS.fetch_add(1, Relaxed);
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct FrameStat {
    pub frame: u64,
    pub total_ms: f32,
    pub update_ms: f32,
    pub world_ms: f32,
    pub ui_ms: f32,
    pub audio_ms: f32,
    pub textures_created: u64,
    pub draws: u64,
    pub allocs: u64,
    pub heap_kb: u64,
    pub sprite_cache: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    pub frames: usize,
    pub fps_avg: f32,
    pub ms_avg: f32,
    pub ms_p95: f32,
    pub ms_max: f32,
    /// 超過 33 毫秒（低於 30 FPS）的幀數。
    pub slow_frames: usize,
    pub draws_avg: f32,
    pub allocs_avg: f32,
    /// 暖機（前 120 幀）之後新建的貼圖總數；正常應該是 0 或很少。
    pub textures_after_warmup: u64,
    pub heap_kb_first: u64,
    pub heap_kb_last: u64,
    /// 整段執行的最高記憶體（字型快取撐大這類一次跳很多的問題看這個）。
    pub heap_kb_max: u64,
    /// 字型快取重建了幾次（快滿或視窗縮放改變）。
    pub font_rebuilds: u64,
    /// 記憶體每 1000 幀增加多少 KB（線性回歸斜率）。
    pub heap_kb_per_1000_frames: f32,
    pub sprite_cache: usize,
    pub slowest: Vec<FrameStat>,
}

pub struct Perf {
    pub frames: VecDeque<FrameStat>,
    /// 最近一段時間的完整紀錄長度。
    keep: usize,
    pub show: bool,
    frame: u64,
    t0: f64,
    marks: [f64; 4],
    tex0: u64,
    draw0: u64,
    alloc0: u64,
    textures_after_warmup: u64,
    last_slow_log: f64,
    heap_first: Option<u64>,
    /// 整段執行的記憶體取樣（每 60 幀一筆，最多 4000 筆），長時間測試看趨勢用。
    heap_samples: Vec<(u64, u64)>,
}

pub const WARMUP: u64 = 120;

impl Perf {
    pub fn new(keep: usize) -> Self {
        Perf {
            frames: VecDeque::with_capacity(keep),
            keep,
            show: false,
            frame: 0,
            t0: 0.0,
            marks: [0.0; 4],
            tex0: 0,
            draw0: 0,
            alloc0: 0,
            textures_after_warmup: 0,
            last_slow_log: -10.0,
            heap_first: None,
            heap_samples: Vec::new(),
        }
    }

    fn now() -> f64 {
        macroquad::time::get_time()
    }

    pub fn begin(&mut self) {
        self.t0 = Self::now();
        self.tex0 = TEXTURES.load(Relaxed);
        self.draw0 = DRAWS.load(Relaxed);
        self.alloc0 = ALLOCS.load(Relaxed);
    }
    /// 0：更新完、1：地圖畫完、2：介面畫完、3：音效處理完。
    pub fn mark(&mut self, i: usize) {
        self.marks[i] = Self::now();
    }

    pub fn end(&mut self, sprite_cache: usize) {
        let ms = |a: f64, b: f64| ((b - a).max(0.0) * 1000.0) as f32;
        let [u, w, ui, au] = self.marks;
        let heap_kb = (HEAP_BYTES.load(Relaxed) / 1024) as u64;
        let s = FrameStat {
            frame: self.frame,
            total_ms: macroquad::time::get_frame_time() * 1000.0,
            update_ms: ms(self.t0, u),
            world_ms: ms(u, w),
            ui_ms: ms(w, ui),
            audio_ms: ms(ui, au),
            textures_created: TEXTURES.load(Relaxed) - self.tex0,
            draws: DRAWS.load(Relaxed) - self.draw0,
            allocs: ALLOCS.load(Relaxed) - self.alloc0,
            heap_kb,
            sprite_cache,
        };
        if self.frame >= WARMUP {
            self.textures_after_warmup += s.textures_created;
            if self.heap_first.is_none() {
                self.heap_first = Some(heap_kb);
            }
            if self.frame.is_multiple_of(60) {
                if self.heap_samples.len() >= 4000 {
                    // 太多了就每兩筆留一筆，保留整段的形狀
                    self.heap_samples = self.heap_samples.iter().step_by(2).copied().collect();
                }
                self.heap_samples.push((self.frame, heap_kb));
            }
            let work = s.update_ms + s.world_ms + s.ui_ms + s.audio_ms;
            if work > 33.0 && Self::now() - self.last_slow_log > 1.0 {
                self.last_slow_log = Self::now();
                crate::log::line(&format!(
                    "慢幀 #{}：{:.1} ms（更新 {:.1}、地圖 {:.1}、介面 {:.1}、音效 {:.1}），新貼圖 {}，繪圖 {} 次",
                    s.frame, work, s.update_ms, s.world_ms, s.ui_ms, s.audio_ms, s.textures_created, s.draws
                ));
            }
        }
        if self.frames.len() == self.keep {
            self.frames.pop_front();
        }
        self.frames.push_back(s);
        self.frame += 1;
    }

    pub fn frame_count(&self) -> u64 {
        self.frame
    }

    pub fn summary(&self) -> Summary {
        let f: Vec<&FrameStat> = self
            .frames
            .iter()
            .filter(|s| s.frame >= WARMUP.min(self.frame / 2))
            .collect();
        let n = f.len().max(1) as f32;
        let mut ms: Vec<f32> = f.iter().map(|s| s.total_ms).collect();
        ms.sort_by(|a, b| a.total_cmp(b));
        let avg = ms.iter().sum::<f32>() / n;
        let p95 = ms
            .get(((ms.len() as f32) * 0.95) as usize)
            .copied()
            .unwrap_or(0.0);
        // 記憶體趨勢：最小平方法斜率（取樣夠多時用整段執行的取樣，否則用最近 600 幀）
        let pts: Vec<(f64, f64)> = if self.heap_samples.len() >= 10 {
            self.heap_samples
                .iter()
                .map(|(a, b)| (*a as f64, *b as f64))
                .collect()
        } else {
            f.iter()
                .map(|s| (s.frame as f64, s.heap_kb as f64))
                .collect()
        };
        let (mut sx, mut sy, mut sxx, mut sxy) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
        for &(x, y) in &pts {
            sx += x;
            sy += y;
            sxx += x * x;
            sxy += x * y;
        }
        let k = pts.len() as f64;
        let slope = if k > 1.0 && (k * sxx - sx * sx).abs() > 1e-9 {
            (k * sxy - sx * sy) / (k * sxx - sx * sx)
        } else {
            0.0
        };
        let mut slowest: Vec<FrameStat> = f.iter().map(|s| **s).collect();
        slowest.sort_by(|a, b| b.total_ms.total_cmp(&a.total_ms));
        slowest.truncate(5);
        Summary {
            frames: f.len(),
            fps_avg: if avg > 0.0 { 1000.0 / avg } else { 0.0 },
            ms_avg: avg,
            ms_p95: p95,
            ms_max: ms.last().copied().unwrap_or(0.0),
            slow_frames: ms.iter().filter(|m| **m > 33.0).count(),
            draws_avg: f.iter().map(|s| s.draws as f32).sum::<f32>() / n,
            allocs_avg: f.iter().map(|s| s.allocs as f32).sum::<f32>() / n,
            textures_after_warmup: self.textures_after_warmup,
            heap_kb_first: self.heap_first.unwrap_or(0),
            heap_kb_last: f.last().map(|s| s.heap_kb).unwrap_or(0),
            heap_kb_max: self
                .heap_samples
                .iter()
                .map(|(_, kb)| *kb)
                .chain(f.iter().map(|s| s.heap_kb))
                .max()
                .unwrap_or(0),
            font_rebuilds: FONT_REBUILDS.load(Relaxed),
            heap_kb_per_1000_frames: (slope * 1000.0) as f32,
            sprite_cache: f.last().map(|s| s.sprite_cache).unwrap_or(0),
            slowest,
        }
    }

    /// F3 面板的文字。
    pub fn panel_lines(&self) -> Vec<String> {
        let Some(last) = self.frames.back() else {
            return Vec::new();
        };
        let recent: Vec<&FrameStat> = self.frames.iter().rev().take(60).collect();
        let n = recent.len().max(1) as f32;
        let avg = |f: fn(&FrameStat) -> f32| recent.iter().map(|s| f(s)).sum::<f32>() / n;
        let ms = avg(|s| s.total_ms);
        vec![
            format!(
                "FPS {:.0}（目標 60）  {:.1} ms",
                macroquad::time::get_fps(),
                ms
            ),
            format!(
                "更新 {:.2}  地圖 {:.2}  介面 {:.2}  音效 {:.2} ms",
                avg(|s| s.update_ms),
                avg(|s| s.world_ms),
                avg(|s| s.ui_ms),
                avg(|s| s.audio_ms)
            ),
            format!(
                "繪圖 {} 次  新貼圖 {}  配置 {} 次／幀",
                last.draws, last.textures_created, last.allocs
            ),
            format!(
                "記憶體 {:.1} MB  圖片快取 {}  暖機後新貼圖 {}",
                last.heap_kb as f32 / 1024.0,
                last.sprite_cache,
                self.textures_after_warmup
            ),
        ]
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn counting_allocator_tracks_bytes() {
        use super::*;
        let allocs = ALLOCS.load(Relaxed);
        let v: Vec<u8> = std::hint::black_box(vec![1u8; 1 << 20]);
        let during = HEAP_BYTES.load(Relaxed);
        assert!(during >= 1 << 20, "計數配置器應該記到這 1 MB：{during}");
        assert!(ALLOCS.load(Relaxed) > allocs);
        drop(std::hint::black_box(v));
    }
}
