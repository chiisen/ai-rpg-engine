//! 用參數產生 16×16 像素角色圖（對應 RPG Reactor 的 Character Builder）。
//! AI 在 project.json 的 characters 寫外觀參數，播放器就會畫出四個方向的角色，不用準備 PNG。

use crate::model::{Accessory, CharacterSpec, HairStyle, Outfit, Palette, Skin};

/// 角色朝向。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharFacing {
    Down,
    Up,
    Left,
    Right,
}

impl CharFacing {
    /// 從圖片名稱的後綴判斷方向：`npc_x_up` → (npc_x, Up)。沒有後綴時是 Down。
    pub fn split(name: &str) -> (&str, CharFacing) {
        for (suffix, f) in [
            ("_down", CharFacing::Down),
            ("_up", CharFacing::Up),
            ("_left", CharFacing::Left),
            ("_right", CharFacing::Right),
        ] {
            if let Some(base) = name.strip_suffix(suffix) {
                return (base, f);
            }
        }
        (name, CharFacing::Down)
    }
}

type Grid = [[u8; 16]; 16];

fn rows(src: &[&str]) -> Vec<[u8; 16]> {
    src.iter()
        .map(|r| {
            let b = r.as_bytes();
            assert_eq!(b.len(), 16, "像素圖每列要 16 格：{r}");
            let mut a = [b'.'; 16];
            a.copy_from_slice(b);
            a
        })
        .collect()
}

fn head(f: CharFacing) -> Vec<[u8; 16]> {
    let top = [
        "................",
        ".....kkkkkk.....",
        "....khhhhhhk....",
        "...khhhhhhhhk...",
    ];
    let face: [&str; 4] = match f {
        CharFacing::Up => [
            "...khhhhhhhhk...",
            "...khhhhhhhhk...",
            "...khhhhhhhhk...",
            "....khhhhhhk....",
        ],
        CharFacing::Down => [
            "...khsssssshk...",
            "...ksessssesk...",
            "...kssssssssk...",
            "....kssssssk....",
        ],
        _ => [
            "...khsssshhhk...",
            "...kesssssshk...",
            "...kssssssssk...",
            "....kssssssk....",
        ],
    };
    rows(&top.iter().chain(face.iter()).copied().collect::<Vec<_>>())
}

fn body(o: Outfit, f: CharFacing) -> Vec<[u8; 16]> {
    let up = f == CharFacing::Up;
    let art: [&str; 8] = match o {
        Outfit::Tunic => [
            if up {
                "...kOOOOOOOOk..."
            } else {
                "...kOOOssOOOk..."
            },
            "..ksOOOOOOOOsk..",
            "..ksOOOOOOOOsk..",
            "...kooonnoook...",
            "...kOOOOOOOOk...",
            "...kOOOkkOOOk...",
            "...kNNk..kNNk...",
            "...kkkk..kkkk...",
        ],
        Outfit::Robe => [
            if up {
                "...kOOOOOOOOk..."
            } else {
                "...kOOOssOOOk..."
            },
            "..ksOOOOOOOOsk..",
            "..ksOOOOOOOOsk..",
            "...kOOOnnOOOk...",
            "...kOOOOOOOOk...",
            "..kOOOOOOOOOOk..",
            "..kooooooooook..",
            "..kkkkkkkkkkkk..",
        ],
        Outfit::Dress => [
            if up {
                "...kOOOOOOOOk..."
            } else {
                "...kOOOssOOOk..."
            },
            "..ksOOOOOOOOsk..",
            "..ksOOOOOOOOsk..",
            "...kOOOnnOOOk...",
            "...kOOOOOOOOk...",
            "..kOOOOOOOOOOk..",
            ".kooooooooooook.",
            ".kkkkkkkkkkkkkk.",
        ],
        Outfit::Armor => [
            if up {
                "...kmmmmmmmmk..."
            } else {
                "...kmmmssmmmk..."
            },
            "..kmMmmmmmmMmk..",
            "..ksmmmOOmmmsk..",
            "...kOOOOOOOOk...",
            "...kmmmmmmmmk...",
            "...kMMMkkMMMk...",
            "...kNNk..kNNk...",
            "...kkkk..kkkk...",
        ],
        Outfit::Vest => {
            if up {
                [
                    "...kOOOOOOOOk...",
                    "..ksOOOOOOOOsk..",
                    "..ksOOOOOOOOsk..",
                    "...kOOOnnOOOk...",
                    "...kooooooook...",
                    "...koookkoook...",
                    "...kNNk..kNNk...",
                    "...kkkk..kkkk...",
                ]
            } else {
                [
                    "...kOwwsswwOk...",
                    "..ksOwwwwwwOsk..",
                    "..ksOOwwwwOOsk..",
                    "...kOOOnnOOOk...",
                    "...kooooooook...",
                    "...koookkoook...",
                    "...kNNk..kNNk...",
                    "...kkkk..kkkk...",
                ]
            }
        }
    };
    rows(&art)
}

fn set(g: &mut Grid, x: usize, y: usize, c: u8) {
    if x < 16 && y < 16 {
        g[y][x] = c;
    }
}

/// 產生左邊或下、上方向的字元圖（右邊由左邊鏡像）。
fn layout(spec: &CharacterSpec, f: CharFacing) -> Grid {
    let mut g: Grid = [[b'.'; 16]; 16];
    for (y, r) in head(f).into_iter().chain(body(spec.outfit, f)).enumerate() {
        g[y] = r;
    }
    let left = f == CharFacing::Left;
    // 披風畫在身體後面
    if spec.accessory == Accessory::Cape {
        match f {
            CharFacing::Up => {
                for y in 8..=14 {
                    for x in 3..=12 {
                        set(&mut g, x, y, b'c');
                    }
                    set(&mut g, 2, y, b'k');
                    set(&mut g, 13, y, b'k');
                }
            }
            CharFacing::Down => {
                for y in 9..=14 {
                    set(&mut g, 1, y, b'k');
                    set(&mut g, 14, y, b'k');
                    if g[y][2] == b'.' || y > 10 {
                        set(&mut g, 2, y, b'c');
                    }
                    if g[y][13] == b'.' || y > 10 {
                        set(&mut g, 13, y, b'c');
                    }
                }
            }
            _ => {
                for y in 9..=14 {
                    set(&mut g, 13, y, b'c');
                    set(&mut g, 14, y, b'k');
                }
            }
        }
    }
    // 髮型
    match spec.hair {
        HairStyle::Short => {}
        HairStyle::Long => {
            for y in 4..=10 {
                if left {
                    set(&mut g, 12, y, b'h');
                    set(&mut g, 13, y, b'k');
                } else {
                    set(&mut g, 3, y, b'h');
                    set(&mut g, 12, y, b'h');
                    set(&mut g, 2, y, b'k');
                    set(&mut g, 13, y, b'k');
                }
            }
            if f == CharFacing::Up {
                for y in 8..=10 {
                    for x in 4..=11 {
                        set(&mut g, x, y, b'h');
                    }
                }
            }
        }
        HairStyle::Spiky => {
            g[0] = rows(&["....k.k..k.k...."])[0];
            g[1] = rows(&["...khkhkkhkhk..."])[0];
        }
        HairStyle::Ponytail => match f {
            CharFacing::Up => {
                for y in 7..=10 {
                    set(&mut g, 6, y, b'k');
                    set(&mut g, 7, y, b'h');
                    set(&mut g, 8, y, b'h');
                    set(&mut g, 9, y, b'k');
                }
                set(&mut g, 7, 11, b'k');
                set(&mut g, 8, 11, b'k');
            }
            CharFacing::Left => {
                for y in 4..=8 {
                    set(&mut g, 13, y, b'h');
                    set(&mut g, 14, y, b'k');
                }
                set(&mut g, 13, 9, b'k');
            }
            _ => {}
        },
        HairStyle::Bald | HairStyle::Hood | HairStyle::Helmet => {
            let to = match spec.hair {
                HairStyle::Bald => b's',
                HairStyle::Hood => b'O',
                _ => b'm',
            };
            for row in g.iter_mut().take(8) {
                for c in row.iter_mut() {
                    if *c == b'h' {
                        *c = to;
                    }
                }
            }
            if spec.hair == HairStyle::Hood {
                for y in 3..=8 {
                    if left {
                        set(&mut g, 12, y, b'O');
                        set(&mut g, 13, y, b'k');
                    } else {
                        set(&mut g, 3, y, b'O');
                        set(&mut g, 12, y, b'O');
                        set(&mut g, 2, y, b'k');
                        set(&mut g, 13, y, b'k');
                    }
                }
            }
            if spec.hair == HairStyle::Helmet && f != CharFacing::Up {
                for x in 4..=11 {
                    set(&mut g, x, 4, b'm');
                }
                set(&mut g, 4, 3, b'M');
                set(&mut g, 11, 3, b'M');
            }
        }
    }
    // 配件
    match spec.accessory {
        Accessory::Beard => match f {
            CharFacing::Down => {
                for x in 4..=11 {
                    set(&mut g, x, 7, b'h');
                }
                for x in 5..=10 {
                    set(&mut g, x, 8, b'h');
                }
                set(&mut g, 4, 6, b'h');
                set(&mut g, 11, 6, b'h');
                for x in 6..=9 {
                    set(&mut g, x, 9, b'h');
                }
            }
            CharFacing::Left => {
                for x in 4..=9 {
                    set(&mut g, x, 7, b'h');
                }
                for x in 4..=8 {
                    set(&mut g, x, 8, b'h');
                }
            }
            _ => {}
        },
        Accessory::Glasses => match f {
            CharFacing::Down => {
                for (x, c) in [
                    (4, b'k'),
                    (5, b'g'),
                    (6, b'k'),
                    (7, b'k'),
                    (8, b'k'),
                    (9, b'k'),
                    (10, b'g'),
                    (11, b'k'),
                ] {
                    set(&mut g, x, 5, c);
                }
            }
            CharFacing::Left => {
                set(&mut g, 4, 5, b'g');
                set(&mut g, 5, 5, b'k');
                set(&mut g, 6, 5, b'k');
            }
            _ => {}
        },
        Accessory::Crown => {
            g[0] = rows(&["....y.yy.yy.y..."])[0];
            for x in 4..=11 {
                set(&mut g, x, 1, b'y');
            }
        }
        Accessory::Cape | Accessory::None => {}
    }
    g
}

fn skin_rgb(s: Skin) -> [u8; 3] {
    match s {
        Skin::Light => [255, 224, 196],
        Skin::Fair => [244, 197, 154],
        Skin::Tan => [214, 160, 110],
        Skin::Brown => [160, 104, 64],
        Skin::Dark => [102, 64, 40],
    }
}

fn palette_rgb(p: Palette) -> [u8; 3] {
    match p {
        Palette::Black => [40, 40, 52],
        Palette::Brown => [93, 58, 26],
        Palette::Blonde => [240, 200, 96],
        Palette::Red => [177, 62, 83],
        Palette::Orange => [239, 125, 87],
        Palette::Yellow => [255, 205, 117],
        Palette::Green => [56, 150, 80],
        Palette::Teal => [37, 113, 121],
        Palette::Blue => [59, 93, 201],
        Palette::Purple => [106, 61, 154],
        Palette::Pink => [235, 130, 170],
        Palette::White => [236, 236, 240],
        Palette::Gray => [128, 134, 148],
    }
}

fn shade(c: [u8; 3], f: f32) -> [u8; 3] {
    c.map(|v| (v as f32 * f) as u8)
}

/// 產生一張 16×16 RGBA（每像素 4 bytes，列優先）。
pub fn render(spec: &CharacterSpec, f: CharFacing) -> Vec<u8> {
    let g = layout(
        spec,
        if f == CharFacing::Right {
            CharFacing::Left
        } else {
            f
        },
    );
    let outfit = palette_rgb(spec.outfit_color);
    let hair = palette_rgb(spec.hair_color);
    let mut out = vec![0u8; 16 * 16 * 4];
    for (y, row) in g.iter().enumerate() {
        for x in 0..16 {
            let sx = if f == CharFacing::Right { 15 - x } else { x };
            let rgb = match row[sx] {
                b'k' | b'e' => Some([26, 28, 44]),
                b's' => Some(skin_rgb(spec.skin)),
                b'h' => Some(hair),
                b'O' => Some(outfit),
                b'o' => Some(shade(outfit, 0.7)),
                b'c' => Some(shade(outfit, 0.55)),
                b'w' => Some([244, 244, 244]),
                b'n' => Some([138, 90, 43]),
                b'N' => Some([91, 58, 30]),
                b'm' => Some([170, 180, 196]),
                b'M' => Some([110, 118, 134]),
                b'g' => Some([160, 220, 255]),
                b'y' => Some([255, 205, 60]),
                _ => None,
            };
            if let Some([r, gg, b]) = rgb {
                let i = (y * 16 + x) * 4;
                out[i..i + 4].copy_from_slice(&[r, gg, b, 255]);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::*;

    #[test]
    fn every_combination_renders() {
        let hairs = [
            HairStyle::Short,
            HairStyle::Long,
            HairStyle::Spiky,
            HairStyle::Ponytail,
            HairStyle::Bald,
            HairStyle::Hood,
            HairStyle::Helmet,
        ];
        let outfits = [
            Outfit::Tunic,
            Outfit::Robe,
            Outfit::Armor,
            Outfit::Dress,
            Outfit::Vest,
        ];
        let accs = [
            Accessory::None,
            Accessory::Beard,
            Accessory::Glasses,
            Accessory::Cape,
            Accessory::Crown,
        ];
        for hair in hairs {
            for outfit in outfits {
                for accessory in accs {
                    let spec = CharacterSpec {
                        hair,
                        outfit,
                        accessory,
                        ..Default::default()
                    };
                    for f in [
                        CharFacing::Down,
                        CharFacing::Up,
                        CharFacing::Left,
                        CharFacing::Right,
                    ] {
                        let px = render(&spec, f);
                        assert_eq!(px.len(), 1024);
                        assert!(px.chunks(4).filter(|p| p[3] == 255).count() > 60);
                    }
                }
            }
        }
        assert_eq!(CharFacing::split("npc_a_left"), ("npc_a", CharFacing::Left));
        assert_eq!(CharFacing::split("npc_a"), ("npc_a", CharFacing::Down));
    }
}
