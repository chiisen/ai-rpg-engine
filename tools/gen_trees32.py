#!/usr/bin/env python3
"""從 32 格子的大樹（assets32/tiles/tree.png，LPC Revised）縮出小樹與灌木（issue #72）。

用法：python3 tools/gen_trees32.py
輸出：assets32/tiles/tree_small.png（約 1.5 格寬）、bush.png（一格）
縮小後把顏色對回大樹原本的調色盤，保持像素風格；授權跟原圖一樣是 OGA-BY 3.0。
"""
import os

from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TILES = os.path.join(ROOT, "assets32", "tiles")


def palette(im):
    cols = {}
    for y in range(im.height):
        for x in range(im.width):
            p = im.getpixel((x, y))
            if p[3] > 200:
                cols[p[:3]] = cols.get(p[:3], 0) + 1
    return [c for c, n in sorted(cols.items(), key=lambda x: -x[1]) if n > 25]


def snap(im, pal):
    out = Image.new("RGBA", im.size, (0, 0, 0, 0))
    for y in range(im.height):
        for x in range(im.width):
            r, g, b, a = im.getpixel((x, y))
            if a < 110:
                continue
            c = min(pal, key=lambda p: (p[0] - r) ** 2 + (p[1] - g) ** 2 + (p[2] - b) ** 2)
            out.putpixel((x, y), (*c, 255))
    return out


def main():
    tree = Image.open(os.path.join(TILES, "tree.png")).convert("RGBA")
    pal = palette(tree)
    small = snap(tree.resize((48, 50), Image.BOX), pal)
    small.save(os.path.join(TILES, "tree_small.png"))
    print("tree_small", small.size)
    # 灌木：只取樹冠，縮成一格寬，底部留一點影子
    crown = tree.crop((0, 0, 96, 76))
    bush = Image.new("RGBA", (32, 32), (0, 0, 0, 0))
    for y in range(26, 31):
        for x in range(5, 27):
            if ((x - 16) / 11) ** 2 + ((y - 28) / 2.5) ** 2 <= 1:
                bush.putpixel((x, y), (0, 0, 0, 70))
    part = snap(crown.resize((32, 25), Image.BOX), pal)
    bush.alpha_composite(part, (0, 5))
    bush.save(os.path.join(TILES, "bush.png"))
    print("bush", bush.size)


if __name__ == "__main__":
    main()
