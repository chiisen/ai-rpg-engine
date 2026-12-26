#!/usr/bin/env python3
"""從「Zelda-like tilesets and sprites」（ArMM1998，CC0，OpenGameArt）切出內建圖。

來源：https://opengameart.org/content/zelda-like-tilesets-and-sprites
原始檔放在 assets/third_party/zelda-like/。

產生：
- assets/tiles/grass.png、grass_v1～v3.png、grass_tall.png：草地、變化與草叢
- assets/tiles/decor_*.png：散落在草地上的花和石頭
- assets/sprites/enemy_log.png：樹墩怪（24×24）
- assets/tiles/tree.png：32×32 的大樹（播放器會畫成兩倍大、底部對齊格子）
- crates/rpg-schema/src/hero_sheet.rs：主角走路圖（4 方向 × 4 格，16×32），以調色盤索引存，
  讓角色產生器可以換髮色、衣服顏色、膚色
"""
from pathlib import Path
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "assets/third_party/zelda-like"
ow = Image.open(SRC / "Overworld.png").convert("RGBA")


def cell(x, y, w=1, h=1):
    return ow.crop((x * 16, y * 16, (x + w) * 16, (y + h) * 16))


tiles = ROOT / "assets/tiles"
out = {
    "grass": cell(0, 0),
    "grass_v1": cell(0, 9),
    "grass_v2": cell(1, 9),
    "grass_v3": cell(0, 10),
    "grass_tall": cell(12, 5),
    "decor_flower_a": cell(0, 8),
    "decor_flower_b": cell(1, 8),
    "decor_flower_c": cell(3, 11),
    "decor_flower_d": cell(2, 12),
    "decor_rock_a": cell(1, 12),
    "decor_rock_b": cell(0, 12),
    "tree": cell(5, 16, 2, 2),
}
for name, img in out.items():
    img.save(tiles / f"{name}.png")
    print("tiles/" + name, img.size)

# 樹墩怪（森林深處的敵人）：log.png 第一格 32×32，裁掉上下左右的空白
log = Image.open(SRC / "log.png").convert("RGBA").crop((0, 0, 32, 32))
log = log.crop(log.getbbox())
canvas = Image.new("RGBA", (24, 24), (0, 0, 0, 0))
canvas.paste(log, ((24 - log.width) // 2, 24 - log.height))
canvas.save(ROOT / "assets/sprites/enemy_log.png")
print("sprites/enemy_log", canvas.size, log.size)

# 主角走路圖：character.png 左上 64×128（列：下、右、上、左；每列 4 格）
sheet = Image.open(SRC / "character.png").convert("RGBA").crop((0, 0, 64, 128))
palette = []
pixels = []
for y in range(128):
    for x in range(64):
        p = sheet.getpixel((x, y))
        if p[3] == 0:
            p = (0, 0, 0, 0)
        if p not in palette:
            palette.append(p)
        pixels.append(palette.index(p))
assert len(palette) < 256
rows = []
for i in range(0, len(pixels), 64):
    rows.append("    " + ",".join(str(v) for v in pixels[i : i + 64]) + ",")
src = (
    "//! 主角走路圖（Zelda-like tilesets and sprites，ArMM1998，CC0）。由 tools/import_zelda.py 產生，不要手改。\n"
    "//! 64×128：4 列（下、右、上、左）× 4 格，每格 16×32。\n\n"
    "pub const W: usize = 64;\npub const H: usize = 128;\n\n"
    f"pub const PALETTE: [[u8; 4]; {len(palette)}] = [\n"
    + "".join(f"    [{p[0]}, {p[1]}, {p[2]}, {p[3]}],\n" for p in palette)
    + "];\n\n"
    "#[rustfmt::skip]\n"
    f"pub const PIXELS: [u8; {len(pixels)}] = [\n" + "\n".join(rows) + "\n];\n"
)
(ROOT / "crates/rpg-schema/src/hero_sheet.rs").write_text(src)
print("palette", palette)
