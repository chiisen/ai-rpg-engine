//! 音效與背景音樂：全部用 rpg_schema::synth 依參數即時產生，不需要音檔。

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
        self.music_specs.contains_key(name)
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
                let s = load_sound_from_bytes(&render_music(&name, &spec))
                    .await
                    .ok();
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
