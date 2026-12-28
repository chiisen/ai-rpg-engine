#!/usr/bin/env python3
"""產生 PWA 圖示（web/icons）。用內建存檔水晶 sprites/save_crystal.png 放大，加上深色底。

用法：python3 tools/gen_web_icons.py
來源與授權：assets/sprites/save_crystal.png 由 tools/gen_sprites.py 繪製（本專案，見 assets/CREDITS.md）。
maskable 圖示的水晶縮得比較小，放在中央安全區內，外圍用同一底色填滿。
"""
import os

from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SRC = os.path.join(ROOT, "assets", "sprites", "save_crystal.png")
OUT = os.path.join(ROOT, "web", "icons")
BG = (20, 24, 34)  # 跟 index.html 訊息框一樣的深藍色


def main():
    os.makedirs(OUT, exist_ok=True)
    src = Image.open(SRC).convert("RGBA")
    assert src.size == (16, 16), src.size
    for name, size, art_size in [
        ("icon-192.png", 192, 128),
        ("icon-512.png", 512, 384),
        ("icon-maskable-512.png", 512, 256),
    ]:
        art = src.resize((art_size, art_size), Image.NEAREST)
        img = Image.new("RGB", (size, size), BG)
        offset = ((size - art_size) // 2, (size - art_size) // 2)
        img.paste(art, offset, art)
        img.save(os.path.join(OUT, name), optimize=True)
    print("完成：web/icons")


if __name__ == "__main__":
    main()
