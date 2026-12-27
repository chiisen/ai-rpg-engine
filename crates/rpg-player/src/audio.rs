//! 音效與背景音樂：預設用 rpg_schema::synth 依參數即時產生；專案 assets/audio 有同名的
//! ogg／wav 就改播音檔（issue #61）。環境音（風聲、雨聲）和背景音樂分開循環播放。

use std::collections::{BTreeMap, HashMap};

use macroquad::audio::{load_sound_from_bytes, play_sound, stop_sound, PlaySoundParams, Sound};
use rpg_schema::synth::{
    builtin_sound, default_music, render_music, render_sound, MusicSpec, SoundSpec, SOUND_EVENTS,
};
use rpg_schema::Project;

pub struct Audio {
    enabled: bool,
    /// 音效開關（系統設定，會記住）。
    pub sfx_on: bool,
    /// 背景音樂開關（系統設定，會記住）。
    pub music_on: bool,
    sfx: HashMap<String, Sound>,
    sound_specs: BTreeMap<String, SoundSpec>,
    music_specs: BTreeMap<String, MusicSpec>,
    /// 目前在播的曲名與它的參數（參數改了要重新產生）。
    playing: Option<(String, MusicSpec)>,
    music: Option<Sound>,
    music_cache: HashMap<String, (MusicSpec, Sound)>,
    /// 專案的音檔：名稱 → 檔案內容（issue #61）。
    files: HashMap<String, Vec<u8>>,
    /// 目前在播的環境音。
    ambient_name: Option<String>,
    ambient: Option<Sound>,
}

impl Audio {
    pub fn new() -> Self {
        // 設 RPG_NO_AUDIO 可以關掉聲音（沒有音效卡的環境、除錯用）
        let enabled = std::env::var("RPG_NO_AUDIO").is_err();
        Audio {
            enabled,
            sfx_on: true,
            music_on: true,
            sfx: HashMap::new(),
            sound_specs: BTreeMap::new(),
            music_specs: BTreeMap::new(),
            playing: None,
            music: None,
            music_cache: HashMap::new(),
            files: HashMap::new(),
            ambient_name: None,
            ambient: None,
        }
    }

    /// 專案的 sounds、music 參數變了就清掉快取。
    pub fn set_project(&mut self, p: &Project) {
        if p.config.sounds != self.sound_specs {
            self.sound_specs = p.config.sounds.clone();
            self.sfx.clear();
        }
        if p.config.music != self.music_specs {
            self.music_specs = p.config.music.clone();
            self.music_cache.clear();
        }
    }

    pub fn has_music(&self, name: &str) -> bool {
        self.music_specs.contains_key(name) || self.files.contains_key(name)
    }

    /// 換上專案的音檔（名稱 → 內容）；換了就清掉快取，下次播放重新讀。
    #[cfg(not(target_arch = "wasm32"))]
    pub fn set_files(&mut self, files: HashMap<String, Vec<u8>>) {
        if files.len() == self.files.len()
            && files.iter().all(|(k, v)| self.files.get(k) == Some(v))
        {
            return;
        }
        crate::log::line(&format!("音檔：{} 個", files.len()));
        self.files = files;
        self.sfx.clear();
        self.music_cache.clear();
        self.playing = None;
        if let Some(m) = self.music.take() {
            stop_sound(&m);
        }
        self.ambient_name = None;
        if let Some(a) = self.ambient.take() {
            stop_sound(&a);
        }
    }

    /// 網頁版背景下載到的音檔一個一個加進來。
    #[cfg(target_arch = "wasm32")]
    pub fn add_file(&mut self, name: String, bytes: Vec<u8>) {
        self.files.insert(name, bytes);
    }

    /// 切換環境音（地圖的 ambient）；音量比背景音樂小。
    pub async fn sync_ambient(&mut self, want: Option<String>) {
        if !self.enabled {
            return;
        }
        let want = if self.music_on {
            want.filter(|n| self.files.contains_key(n))
        } else {
            None
        };
        if want == self.ambient_name {
            return;
        }
        if let Some(a) = self.ambient.take() {
            stop_sound(&a);
        }
        self.ambient_name = want.clone();
        let Some(name) = want else {
            return;
        };
        let Some(bytes) = self.files.get(&name) else {
            return;
        };
        match load_sound_from_bytes(bytes).await {
            Ok(s) => {
                play_sound(
                    &s,
                    PlaySoundParams {
                        looped: true,
                        volume: 0.45,
                    },
                );
                crate::log::line(&format!("環境音：{name}"));
                self.ambient = Some(s);
            }
            Err(e) => crate::log::line(&format!("環境音讀取失敗 {name}：{e}")),
        }
    }

    /// 先把內建事件音效產生好，免得第一次播放時卡一下。
    pub async fn preload(&mut self) {
        if !self.enabled {
            return;
        }
        for n in SOUND_EVENTS {
            self.sound(n).await;
        }
    }

    async fn sound(&mut self, name: &str) -> Option<Sound> {
        if let Some(s) = self.sfx.get(name) {
            return Some(s.clone());
        }
        if let Some(bytes) = self.files.get(name) {
            let s = load_sound_from_bytes(bytes).await.ok()?;
            self.sfx.insert(name.to_string(), s.clone());
            return Some(s);
        }
        let spec = self
            .sound_specs
            .get(name)
            .cloned()
            .or_else(|| builtin_sound(name))?;
        let s = load_sound_from_bytes(&render_sound(&spec)).await.ok()?;
        self.sfx.insert(name.to_string(), s.clone());
        Some(s)
    }

    /// 每個畫格呼叫：播放音效，並切換到想要的背景音樂。
    pub async fn sync(&mut self, sounds: Vec<String>, want: Option<String>) {
        if !self.enabled {
            return;
        }
        if self.sfx_on {
            for n in sounds {
                if let Some(s) = self.sound(&n).await {
                    play_sound(
                        &s,
                        PlaySoundParams {
                            looped: false,
                            volume: 0.8,
                        },
                    );
                }
            }
        }
        let want = if self.music_on { want } else { None };
        let want_spec = want.as_ref().map(|n| {
            (
                n.clone(),
                self.music_specs
                    .get(n)
                    .cloned()
                    .unwrap_or_else(|| default_music(n)),
            )
        });
        if want_spec == self.playing {
            return;
        }
        if let Some(m) = self.music.take() {
            stop_sound(&m);
        }
        self.playing = want_spec.clone();
        let Some((name, spec)) = want_spec else {
            return;
        };
        let cached = self
            .music_cache
            .get(&name)
            .filter(|(s, _)| *s == spec)
            .map(|(_, snd)| snd.clone());
        let snd = match cached {
            Some(s) => Some(s),
            None => {
                let bytes = match self.files.get(&name) {
                    Some(b) => b.clone(),
                    None => render_music(&name, &spec),
                };
                let s = load_sound_from_bytes(&bytes).await.ok();
                if let Some(s) = &s {
                    self.music_cache.insert(name.clone(), (spec, s.clone()));
                }
                s
            }
        };
        if let Some(s) = snd {
            play_sound(
                &s,
                PlaySoundParams {
                    looped: true,
                    volume: 0.6,
                },
            );
            crate::log::line(&format!("背景音樂：{name}"));
            self.music = Some(s);
        }
    }
}
