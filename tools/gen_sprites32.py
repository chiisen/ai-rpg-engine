#!/usr/bin/env python3
"""畫 32 格子用的告示牌、存檔水晶、小船（issue #71）。

用法：python3 tools/gen_sprites32.py
輸出：assets32/sprites/sign.png、save_crystal.png、boat.png（32×32）

全部由程式繪製（本專案，跟引擎同授權），色調與描邊照 LPC Revised 的風格：
深色描邊、左上亮右下暗的三階陰影、腳下半透明影子。
"""
import math
import os

from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "assets32", "sprites")
OUTLINE = (40, 28, 24, 255)


def new():
    return Image.new("RGBA", (32, 32), (0, 0, 0, 0))


def px(im, x, y, c):
    if 0 <= x < 32 and 0 <= y < 32:
        im.putpixel((x, y), c)


def rect(im, x0, y0, x1, y1, c):
    for y in range(y0, y1 + 1):
        for x in range(x0, x1 + 1):
            px(im, x, y, c)


def shadow(im, cx, cy, rx, ry):
    for y in range(32):
        for x in range(32):
            if ((x - cx) / rx) ** 2 + ((y - cy) / ry) ** 2 <= 1 and im.getpixel((x, y))[3] == 0:
                px(im, x, y, (0, 0, 0, 70))


def outline(im):
    a = im.copy()
    for y in range(32):
        for x in range(32):
            if a.getpixel((x, y))[3] >= 200:
                continue
            for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                nx, ny = x + dx, y + dy
                if 0 <= nx < 32 and 0 <= ny < 32 and a.getpixel((nx, ny))[3] >= 200:
                    px(im, x, y, OUTLINE)
                    break


def sign():
    im = new()
    wood = [(196, 140, 84, 255), (160, 106, 60, 255), (118, 76, 42, 255)]
    # 柱子
    rect(im, 15, 16, 16, 28, wood[1])
    px(im, 16, 16, wood[2])
    rect(im, 16, 17, 16, 28, wood[2])
    # 板子（兩片木板）
    rect(im, 6, 6, 25, 17, wood[0])
    rect(im, 6, 12, 25, 12, wood[2])
    for x in range(6, 26):
        px(im, x, 6, (220, 170, 110, 255))
    rect(im, 24, 7, 25, 17, wood[1])
    rect(im, 6, 17, 25, 17, wood[2])
    # 釘子與字痕
    for (x, y) in ((8, 8), (23, 8), (8, 15), (23, 15)):
        px(im, x, y, (80, 70, 70, 255))
    for x in range(10, 22, 2):
        px(im, x, 9, wood[2])
        px(im, x + 1, 14, wood[2])
    outline(im)
    shadow(im, 16, 29, 5, 1.6)
    return im


def save_crystal():
    im = new()
    stone = [(170, 170, 186, 255), (128, 128, 146, 255), (90, 90, 108, 255)]
    # 底座
    rect(im, 9, 24, 22, 27, stone[1])
    rect(im, 9, 24, 22, 24, stone[0])
    rect(im, 21, 25, 22, 27, stone[2])
    rect(im, 11, 22, 20, 23, stone[0])
    # 水晶（菱形，左亮右暗）
    for y in range(3, 22):
        half = 7 - abs(y - 11) * 0.75 if y <= 11 else 7 - (y - 11) * 0.7
        half = max(1, int(half))
        for x in range(16 - half, 16 + half):
            if x < 15:
                c = (150, 225, 255, 255)
            elif x < 17:
                c = (100, 190, 245, 255)
            else:
                c = (60, 130, 220, 255)
            px(im, x, y, c)
    # 亮點
    for (x, y) in ((13, 7), (13, 8), (14, 6), (12, 10)):
        px(im, x, y, (240, 252, 255, 255))
    outline(im)
    # 柔光（存檔點會發光，#70 的光源也會用到）
    for y in range(32):
        for x in range(32):
            d = math.hypot(x - 16, (y - 12) * 1.1)
            if 8 < d < 13 and im.getpixel((x, y))[3] == 0:
                px(im, x, y, (120, 210, 255, int(60 * (13 - d) / 5)))
    shadow(im, 16, 28, 7, 1.6)
    return im


def boat():
    im = new()
    rim = (186, 128, 70, 255)
    rim_dark = (120, 78, 40, 255)
    floor = [(122, 80, 44, 255), (104, 66, 36, 255)]
    seat = (200, 150, 92, 255)

    # 由上往下看的小船：上面是尖的船頭，下面是圓的船尾
    def half_width(y):
        t = (y - 2) / 27  # 0 船頭 ～ 1 船尾
        if t < 0 or t > 1:
            return 0
        if t < 0.55:
            return 9.5 * math.sin(t / 0.55 * math.pi / 2)
        return 9.5 * math.sqrt(max(0, 1 - ((t - 0.55) / 0.45) ** 2 * 0.6))

    for y in range(2, 30):
        w = half_width(y)
        for x in range(32):
            d = abs(x + 0.5 - 16)
            if d <= w:
                inner = d <= w - 2 and 4 <= y <= 27
                if inner:
                    c = floor[(x // 3) % 2]
                else:
                    c = rim if x < 16 else rim_dark
                px(im, x, y, c)
    # 兩塊座板
    for y0 in (11, 20):
        w = int(half_width(y0)) - 1
        rect(im, 16 - w, y0, 15 + w, y0 + 1, seat)
        rect(im, 16 - w, y0 + 2, 15 + w, y0 + 2, rim_dark)
    outline(im)
    return im


def main():
    os.makedirs(OUT, exist_ok=True)
    for name, f in (("sign", sign), ("save_crystal", save_crystal), ("boat", boat)):
        im = f()
        im.save(os.path.join(OUT, f"{name}.png"))
        print(name, im.size)


if __name__ == "__main__":
    main()
