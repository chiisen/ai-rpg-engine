//! 把各種角色參數排成一張圖，檢查產生的角色長怎樣。
//! 用法：cargo run -p rpg-schema --example charsheet > sheet.rgba（寬 16×4×N、高 16）

use rpg_schema::charagen::{render, CharFacing};
use rpg_schema::model::*;

fn main() {
    let specs: Vec<CharacterSpec> =
        serde_json::from_str(&std::env::args().nth(1).unwrap_or_else(|| "[{}]".into()))
            .expect("參數要是 CharacterSpec 陣列的 JSON");
    let faces = [
        CharFacing::Down,
        CharFacing::Left,
        CharFacing::Right,
        CharFacing::Up,
    ];
    let w = specs.len() * 4 * 16;
    let mut img = vec![0u8; w * 16 * 4];
    for (i, s) in specs.iter().enumerate() {
        for (j, f) in faces.iter().enumerate() {
            let px = render(s, *f);
            for y in 0..16 {
                for x in 0..16 {
                    let dst = (y * w + (i * 4 + j) * 16 + x) * 4;
                    let src = (y * 16 + x) * 4;
                    img[dst..dst + 4].copy_from_slice(&px[src..src + 4]);
                }
            }
        }
    }
    eprintln!("{w}x16");
    use std::io::Write;
    std::io::stdout().write_all(&img).unwrap();
}
