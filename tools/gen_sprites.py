"""產生內建像素圖（16×16 PNG）。

用法：python3 tools/gen_sprites.py
輸出：assets/tiles/*.png、assets/sprites/*.png

全部由程式繪製，沒有使用外部素材，可自由使用。
角色用調色盤字元圖定義，圖塊用固定種子的雜訊產生，所以每次產生的結果相同。
"""

import os
import random

from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TILES = os.path.join(ROOT, "assets", "tiles")
SPRITES = os.path.join(ROOT, "assets", "sprites")

# 調色盤（參考 Sweetie 16 的色調）
PAL = {
    ".": None,
    "k": (26, 28, 44),
    "s": (244, 197, 154),
    "h": (93, 58, 26),
    "b": (59, 93, 201),
    "B": (41, 54, 111),
    "w": (244, 244, 244),
    "W": (194, 194, 210),
    "y": (255, 205, 117),
    "Y": (239, 125, 87),
    "g": (148, 176, 194),
    "G": (86, 108, 134),
    "r": (177, 62, 83),
    "n": (138, 90, 43),
    "N": (91, 58, 30),
    "e": (26, 28, 44),
    "p": (106, 61, 154),
    "P": (74, 40, 110),
    "v": (56, 183, 100),
    "V": (37, 113, 121),
    "l": (167, 240, 112),
    "m": (56, 183, 100),
    "M": (37, 113, 121),
}


def from_art(rows, swap=None):
    assert len(rows) == 16, len(rows)
    img = Image.new("RGBA", (16, 16), (0, 0, 0, 0))
    for y, row in enumerate(rows):
        assert len(row) == 16, (y, row, len(row))
        for x, ch in enumerate(row):
            if swap and ch in swap:
                ch = swap[ch]
            c = PAL[ch]
            if c:
                img.putpixel((x, y), c + (255,))
    return img


HERO_BODY = [
    "...kbbbyybbbk...",
    "..ksbbbbbbbbsk..",
    "..ksbbbbbbbbsk..",
    "...kBBBnnBBBk...",
    "...kbbbbbbbbk...",
    "...kbbbkkbbbk...",
    "...kNNk..kNNk...",
    "...kkkk..kkkk...",
]

HERO_DOWN = [
    "................",
    ".....kkkkkk.....",
    "....khhhhhhk....",
    "...khhhhhhhhk...",
    "...khsssssshk...",
    "...ksesssssesk..",
    "...kssssssssk...",
    "....kssssssk....",
] + HERO_BODY

HERO_UP = [
    "................",
    ".....kkkkkk.....",
    "....khhhhhhk....",
    "...khhhhhhhhk...",
    "...khhhhhhhhk...",
    "...khhhhhhhhk...",
    "...khhhhhhhhk...",
    "....khhhhhhk....",
    "...kbbbbbbbbk...",
] + HERO_BODY[1:]

HERO_LEFT = [
    "................",
    ".....kkkkkk.....",
    "....khhhhhhk....",
    "...khhhhhhhhk...",
    "...khsssshhhhk..",
    "...ksessssssk...",
    "...kssssssssk...",
    "....kssssssk....",
] + HERO_BODY

ELDER = [
    "................",
    ".....kkkkkk.....",
    "....kwwwwwwk....",
    "...kwwwwwwwwk...",
    "...kwsssssswk...",
    "...ksesssssesk..",
    "...kswwwwwwsk...",
    "....kwwwwwwk....",
    "...kppwwwwppk...",
    "..kppppwwppppk..",
    "..kppppppppppk..",
    ".nkPPPPPPPPPPk..",
    ".nkppppppppppk..",
    ".nkppppppppppk..",
    ".n.kpppppppk....",
    ".n..kkkkkkk.....",
]

SLIME = [
    "................",
    "................",
    "................",
    "......kkkk......",
    "....kkmmmmkk....",
    "...kmmllmmmmk...",
    "..kmmllmmmmmmk..",
    "..kmlmmmmmmmmk..",
    ".kmmmwemmmwemmk.",
    ".kmmmeemmmeemmk.",
    ".kmmmmmmmmmmmmk.",
    ".kmmmmkkkkmmmmk.",
    ".kMmmmmmmmmmmMk.",
    "..kMMMMMMMMMMk..",
    "...kkkkkkkkkk...",
    "................",
]

CHEST_CLOSED = [
    "................",
    "................",
    "................",
    "................",
    "..kkkkkkkkkkkk..",
    ".knnnnnnnnnnnnk.",
    ".knNNNNNNNNNNnk.",
    ".knnnnnnnnnnnnk.",
    ".kyyyyykkyyyyyk.",
    ".knnnnkyyknnnnk.",
    ".knnnnnkknnnnnk.",
    ".knNNNNNNNNNNnk.",
    ".knnnnnnnnnnnnk.",
    ".kkkkkkkkkkkkkk.",
    "................",
    "................",
]

CHEST_OPEN = [
    "................",
    "................",
    "..kkkkkkkkkkkk..",
    ".knnnnnnnnnnnnk.",
    ".kyyyyyyyyyyyyk.",
    ".kkkkkkkkkkkkkk.",
    ".kNNNNNNNNNNNNk.",
    ".kNNNNNNNNNNNNk.",
    ".kyyyyyyyyyyyyk.",
    ".knnnnnnnnnnnnk.",
    ".knnnnnnnnnnnnk.",
    ".knNNNNNNNNNNnk.",
    ".knnnnnnnnnnnnk.",
    ".kkkkkkkkkkkkkk.",
    "................",
    "................",
]


def noise_tile(base, dots, seed, density=0.18):
    rnd = random.Random(seed)
    img = Image.new("RGBA", (16, 16), base + (255,))
    for y in range(16):
        for x in range(16):
            if rnd.random() < density:
                img.putpixel((x, y), rnd.choice(dots) + (255,))
    return img


def grass(seed=1):
    return noise_tile((90, 168, 61), [(74, 145, 52), (112, 190, 74)], seed)


def grass_tall():
    img = noise_tile((64, 140, 52), [(52, 118, 46)], 2, 0.1)
    rnd = random.Random(22)
    for _ in range(14):
        x = rnd.randrange(1, 15)
        y = rnd.randrange(4, 16)
        for d in range(3):
            if y - d >= 0:
                img.putpixel((x, y - d), (130, 200, 80, 255) if d == 2 else (90, 170, 60, 255))
    return img


def bricks(base, mortar, shade, seed):
    img = Image.new("RGBA", (16, 16), base + (255,))
    rnd = random.Random(seed)
    for y in range(16):
        for x in range(16):
            row = y // 4
            off = 0 if row % 2 == 0 else 4
            if y % 4 == 3 or (x + off) % 8 == 7:
                img.putpixel((x, y), mortar + (255,))
            elif rnd.random() < 0.12:
                img.putpixel((x, y), shade + (255,))
    return img


def planks(base, line, horizontal=True, seed=5):
    img = Image.new("RGBA", (16, 16), base + (255,))
    rnd = random.Random(seed)
    for y in range(16):
        for x in range(16):
            a, b = (y, x) if horizontal else (x, y)
            if a % 4 == 3 or (a // 4 % 2 == 0 and b == 9) or (a // 4 % 2 == 1 and b == 3):
                img.putpixel((x, y), line + (255,))
            elif rnd.random() < 0.08:
                img.putpixel((x, y), tuple(max(0, c - 18) for c in base) + (255,))
    return img


def water():
    img = Image.new("RGBA", (16, 16), (59, 93, 201, 255))
    for (x, y) in [(2, 3), (3, 3), (4, 2), (10, 6), (11, 6), (12, 5), (5, 11), (6, 11), (7, 10), (12, 13), (13, 13)]:
        img.putpixel((x, y), (115, 239, 247, 255))
    for (x, y) in [(1, 4), (9, 7), (4, 12), (11, 14)]:
        img.putpixel((x, y), (41, 54, 111, 255))
    return img


def tree():
    img = grass(7)
    trunk = (91, 58, 30, 255)
    for y in range(11, 15):
        for x in range(7, 9):
            img.putpixel((x, y), trunk)
    for y in range(1, 12):
        for x in range(1, 15):
            dx, dy = x - 7.5, y - 6
            d = dx * dx / 42 + dy * dy / 28
            if d <= 1:
                c = (37, 113, 70) if d > 0.7 else (56, 150, 80)
                if dx < -1 and dy < -1 and d < 0.5:
                    c = (110, 190, 100)
                img.putpixel((x, y), c + (255,))
            elif d <= 1.15:
                img.putpixel((x, y), (26, 60, 44, 255))
    return img


def rock():
    img = grass(9)
    for y in range(4, 15):
        for x in range(2, 14):
            dx, dy = x - 7.5, y - 9.5
            d = dx * dx / 32 + dy * dy / 26
            if d <= 1:
                c = (86, 108, 134) if d > 0.6 or dy > 1 else (148, 176, 194)
                img.putpixel((x, y), c + (255,))
            elif d <= 1.2:
                img.putpixel((x, y), (26, 28, 44, 255))
    return img


def door():
    img = bricks((120, 120, 132), (70, 70, 84), (100, 100, 112), 11)
    for y in range(2, 16):
        for x in range(3, 13):
            edge = x in (3, 12) or y == 2
            c = (26, 28, 44) if edge else ((138, 90, 43) if (x - 4) % 3 else (110, 70, 34))
            img.putpixel((x, y), c + (255,))
    img.putpixel((10, 9), (255, 205, 117, 255))
    return img


def gate_closed():
    img = Image.new("RGBA", (16, 16), (0, 0, 0, 0))
    post = (91, 58, 30, 255)
    for y in range(1, 16):
        for x in (1, 2, 13, 14):
            img.putpixel((x, y), post)
    for yb in (4, 5, 10, 11):
        for x in range(0, 16):
            stripe = ((x + yb) // 3) % 2 == 0
            img.putpixel((x, yb), (177, 62, 83, 255) if stripe else (244, 244, 244, 255))
    for x in range(0, 16):
        img.putpixel((x, 3), (26, 28, 44, 255))
        img.putpixel((x, 12), (26, 28, 44, 255))
    return img


def save(img, folder, name):
    os.makedirs(folder, exist_ok=True)
    img.save(os.path.join(folder, name + ".png"))


SIGN = [
    "................",
    "................",
    "..kkkkkkkkkkkk..",
    ".knnnnnnnnnnnnk.",
    ".knyyyyyyyyyynk.",
    ".knnNNNNNNNNnnk.",
    ".knyyyyyyyyyynk.",
    ".knnNNNNNnnnnnk.",
    ".knnnnnnnnnnnnk.",
    "..kkkkknnkkkkk..",
    "......knNk......",
    "......knNk......",
    "......knNk......",
    "......knNk......",
    ".....kknNkk.....",
    "....kkkkkkkk....",
]

BOAT = [
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "..kkkkkkkkkkkk..",
    ".knnnnnnnnnnnnk.",
    ".knyyyyyyyyyynk.",
    ".knNNNNNNNNNNnk.",
    "..knnnnnnnnnnk..",
    "...kNNNNNNNNk...",
    "....kkkkkkkk....",
    "................",
]


SAVE_CRYSTAL = [
    "................",
    ".......kk.......",
    "......kwbk......",
    ".....kwwbBk.....",
    "....kwwbbbBk....",
    "...kwwbbbbbBk...",
    "...kwbbbbbbBk...",
    "....kbbbbbBk....",
    ".....kbbbBk.....",
    "......kbBk......",
    ".......kk.......",
    "................",
    "....kkkkkkkk....",
    "...kGGGGGGGGk...",
    "..kggggggggggk..",
    "...kkkkkkkkkk...",
]


def main():
    save(grass(), TILES, "grass")
    save(grass_tall(), TILES, "grass_tall")
    save(noise_tile((168, 120, 72), [(140, 98, 58), (190, 140, 90)], 3), TILES, "dirt")
    save(noise_tile((230, 210, 140), [(210, 188, 120), (245, 228, 170)], 4), TILES, "sand")
    save(planks((176, 120, 70), (110, 70, 34), True), TILES, "floor_wood")
    save(bricks((150, 150, 160), (110, 110, 122), (135, 135, 146), 6), TILES, "floor_stone")
    save(planks((160, 110, 60), (91, 58, 30), False, 8), TILES, "bridge")
    save(bricks((120, 120, 132), (70, 70, 84), (100, 100, 112), 10), TILES, "wall")
    save(water(), TILES, "water")
    save(tree(), TILES, "tree")
    save(rock(), TILES, "rock")

    hero_left = from_art(HERO_LEFT)
    save(from_art(HERO_DOWN), SPRITES, "hero")
    save(from_art(HERO_DOWN), SPRITES, "hero_down")
    save(from_art(HERO_UP), SPRITES, "hero_up")
    save(hero_left, SPRITES, "hero_left")
    save(hero_left.transpose(Image.FLIP_LEFT_RIGHT), SPRITES, "hero_right")
    save(from_art(ELDER), SPRITES, "npc_elder")
    save(from_art(HERO_DOWN, {"b": "v", "B": "V", "y": "v", "h": "N"}), SPRITES, "npc_villager")
    save(from_art(SLIME), SPRITES, "enemy_slime")
    save(from_art(CHEST_CLOSED), SPRITES, "chest_closed")
    save(from_art(CHEST_OPEN), SPRITES, "chest_open")
    save(door(), SPRITES, "door")
    save(gate_closed(), SPRITES, "gate_closed")
    save(from_art(HERO_DOWN, {"b": "n", "B": "N", "y": "y", "h": "k"}), SPRITES, "npc_merchant")
    save(from_art(HERO_DOWN, {"b": "r", "B": "P", "y": "w", "h": "Y"}), SPRITES, "npc_innkeeper")
    save(from_art(SIGN), SPRITES, "sign")
    save(from_art(SAVE_CRYSTAL), SPRITES, "save_crystal")
    save(from_art(BOAT), SPRITES, "boat")
    print("done")


if __name__ == "__main__":
    main()
