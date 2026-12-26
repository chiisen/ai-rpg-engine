//! 把音效或背景音樂輸出成 WAV 檔，試聽用。
//! 用法：cargo run -p rpg-schema --example synth_wav -- <輸出資料夾>

use rpg_schema::synth::*;

fn main() {
    let dir = std::env::args().nth(1).unwrap_or_else(|| ".".into());
    std::fs::create_dir_all(&dir).unwrap();
    for n in SOUND_EVENTS {
        let w = render_sound(&builtin_sound(n).unwrap());
        std::fs::write(format!("{dir}/sfx_{n}.wav"), w).unwrap();
    }
    for n in ["town_peaceful", "forest_quiet", "battle", "title"] {
        let w = render_music(n, &default_music(n));
        std::fs::write(format!("{dir}/music_{n}.wav"), w).unwrap();
    }
    println!("已輸出到 {dir}");
}
