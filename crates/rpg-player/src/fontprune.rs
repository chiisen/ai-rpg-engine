//! 字型瘦身：把內建字型裡用不到的字的外框清空，只留指定的字。
//!
//! 字型庫載入時會把每個字的外框都展開，內建的 6,883 個中文字會吃掉 30 多 MB；
//! 一個遊戲實際只用到幾百個字。清空的字仍在字型裡（字碼對應不變），只是沒有外框，
//! 所以字型結構不用重排，風險很低。

use std::collections::BTreeSet;

/// 引擎與播放器原始碼裡出現的所有非 ASCII 字（build.rs 產生）。
const UI_CHARS: &str = include_str!(concat!(env!("OUT_DIR"), "/ui_chars.txt"));

fn be16(d: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*d.get(o)?, *d.get(o + 1)?]))
}
fn be32(d: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_be_bytes([
        *d.get(o)?,
        *d.get(o + 1)?,
        *d.get(o + 2)?,
        *d.get(o + 3)?,
    ]))
}

/// 一定要保留的字：ASCII、常用標點與介面文字。
pub fn base_chars() -> BTreeSet<char> {
    let mut s: BTreeSet<char> = (0x20u8..0x7f).map(char::from).collect();
    s.extend(UI_CHARS.chars());
    s.extend("，。、：；？！「」『』（）【】《》〈〉…—～·×÷％＋－＝／".chars());
    s.extend('０'..='９');
    s
}

/// 回傳只保留 `keep` 這些字的字型；失敗就回傳 None（呼叫端改用完整字型）。
pub fn prune(font: &[u8], keep: &BTreeSet<char>) -> Option<Vec<u8>> {
    let face = ttf_parser::Face::parse(font, 0).ok()?;
    let n = face.number_of_glyphs() as usize;
    let num_tables = be16(font, 4)? as usize;
    let mut tables: Vec<([u8; 4], usize, usize)> = Vec::with_capacity(num_tables);
    for i in 0..num_tables {
        let r = 12 + i * 16;
        let tag: [u8; 4] = font.get(r..r + 4)?.try_into().ok()?;
        let off = be32(font, r + 8)? as usize;
        let len = be32(font, r + 12)? as usize;
        font.get(off..off + len)?;
        tables.push((tag, off, len));
    }
    let table = |t: &[u8; 4]| {
        tables
            .iter()
            .find(|x| &x.0 == t)
            .map(|x| &font[x.1..x.1 + x.2])
    };
    let head = table(b"head")?;
    let loca = table(b"loca")?;
    let glyf = table(b"glyf")?;
    let long = be16(head, 50)? == 1;
    let loc = |g: usize| -> Option<(usize, usize)> {
        if long {
            Some((be32(loca, g * 4)? as usize, be32(loca, g * 4 + 4)? as usize))
        } else {
            Some((
                be16(loca, g * 2)? as usize * 2,
                be16(loca, g * 2 + 2)? as usize * 2,
            ))
        }
    };

    // 要保留的字形編號（含組合字形用到的零件）
    let mut want: BTreeSet<u16> = BTreeSet::from([0]);
    for c in keep {
        if let Some(g) = face.glyph_index(*c) {
            want.insert(g.0);
        }
    }
    let mut stack: Vec<u16> = want.iter().copied().collect();
    while let Some(g) = stack.pop() {
        let (a, b) = loc(g as usize)?;
        let data = glyf.get(a..b)?;
        if data.len() >= 10 && (be16(data, 0)? as i16) < 0 {
            let mut o = 10;
            loop {
                let flags = be16(data, o)?;
                let comp = be16(data, o + 2)?;
                if want.insert(comp) {
                    stack.push(comp);
                }
                o += 4 + if flags & 1 != 0 { 4 } else { 2 };
                o += if flags & 0x8 != 0 {
                    2
                } else if flags & 0x40 != 0 {
                    4
                } else if flags & 0x80 != 0 {
                    8
                } else {
                    0
                };
                if flags & 0x20 == 0 {
                    break;
                }
            }
        }
    }

    // 新的 glyf 與 loca（長格式）
    let mut new_glyf = Vec::new();
    let mut new_loca = Vec::with_capacity((n + 1) * 4);
    for g in 0..n {
        new_loca.extend_from_slice(&(new_glyf.len() as u32).to_be_bytes());
        if want.contains(&(g as u16)) {
            let (a, b) = loc(g)?;
            new_glyf.extend_from_slice(glyf.get(a..b)?);
            while new_glyf.len() % 4 != 0 {
                new_glyf.push(0);
            }
        }
    }
    new_loca.extend_from_slice(&(new_glyf.len() as u32).to_be_bytes());
    let mut new_head = head.to_vec();
    new_head[50..52].copy_from_slice(&1u16.to_be_bytes());
    new_head[8..12].copy_from_slice(&[0; 4]);

    // 重新組字型檔
    let mut out = font[..12].to_vec();
    let mut body = Vec::new();
    let dir_len = 12 + num_tables * 16;
    for (tag, off, len) in &tables {
        let data: &[u8] = match tag {
            b"glyf" => &new_glyf,
            b"loca" => &new_loca,
            b"head" => &new_head,
            _ => &font[*off..*off + *len],
        };
        let mut sum: u32 = 0;
        for ch in data.chunks(4) {
            let mut w = [0u8; 4];
            w[..ch.len()].copy_from_slice(ch);
            sum = sum.wrapping_add(u32::from_be_bytes(w));
        }
        out.extend_from_slice(tag);
        out.extend_from_slice(&sum.to_be_bytes());
        out.extend_from_slice(&((dir_len + body.len()) as u32).to_be_bytes());
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        body.extend_from_slice(data);
        while body.len() % 4 != 0 {
            body.push(0);
        }
    }
    out.extend_from_slice(&body);
    // 確認新字型讀得回來
    ttf_parser::Face::parse(&out, 0).ok()?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pruned_font_keeps_wanted_glyphs() {
        let full = crate::assets::FONT_BYTES;
        let mut keep = base_chars();
        keep.extend("史萊姆討伐".chars());
        let small = prune(full, &keep).expect("瘦身失敗");
        assert!(
            small.len() < full.len() / 2,
            "{} → {}",
            full.len(),
            small.len()
        );
        let a = ttf_parser::Face::parse(full, 0).unwrap();
        let b = ttf_parser::Face::parse(&small, 0).unwrap();
        for c in "史萊姆討伐存檔A1".chars() {
            let ga = a.glyph_index(c).unwrap();
            let gb = b.glyph_index(c).unwrap();
            assert_eq!(ga, gb);
            assert_eq!(a.glyph_bounding_box(ga), b.glyph_bounding_box(gb), "{c}");
        }
        // 沒保留的字沒有外框（用跳脫寫法，免得 build.rs 從這個檔案收集到它）
        let g = b.glyph_index('\u{947C}').unwrap();
        assert!(b.glyph_bounding_box(g).is_none());
    }
}
