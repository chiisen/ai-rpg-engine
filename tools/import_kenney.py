"""把 Kenney 的 CC0 素材包換成引擎的內建圖。

用法：python3 tools/import_kenney.py <Tiny Town 解壓縮資料夾> <Tiny Dungeon 解壓縮資料夾>
來源：Kenney（www.kenney.nl）的 Tiny Town 1.1 與 Tiny Dungeon，CC0 授權，
這次是從 OpenGameArt 的 Kenney 頁面下載（opengameart.org/content/tiny-town、tiny-dungeon）。

先跑 tools/gen_sprites.py 產生全部內建圖，再跑這支覆蓋有對應素材的圖；
素材包沒有的（水、橋、岩石、存檔水晶）維持程式產生的圖。
"""

import os
import sys

from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TILES = os.path.join(ROOT, "assets", "tiles")
SPRITES = os.path.join(ROOT, "assets", "sprites")

# 圖塊：(引擎名稱, 素材包, 編號, 墊底圖塊)。有墊底的會先畫底再疊上去（樹的背景是透明的）。
TILE_MAP = [
    ("grass", "town", 0, None),
    ("grass_tall", "town", 1, None),
    ("dirt", "town", 25, None),
    ("sand", "dungeon", 48, None),
    ("floor_wood", "dungeon", 0, None),
    ("floor_stone", "town", 109, None),
    ("wall", "town", 126, None),
    ("tree", "town", 16, ("town", 0)),
]

# 角色與物件（背景透明，畫在圖塊上面）
SPRITE_MAP = [
    ("hero", "dungeon", 85),
    ("npc_elder", "dungeon", 84),
    ("npc_villager", "dungeon", 88),
    ("npc_merchant", "dungeon", 98),
    ("npc_innkeeper", "dungeon", 99),
    ("enemy_slime", "dungeon", 108),
    ("chest_closed", "dungeon", 89),
    ("chest_open", "dungeon", 91),
    ("door", "town", 86),
    ("gate_closed", "town", 45),
    ("sign", "town", 83),
]


def load(packs, pack, n):
    path = os.path.join(packs[pack], "Tiles", f"tile_{n:04d}.png")
    return Image.open(path).convert("RGBA")


def main():
    if len(sys.argv) != 3:
        print(__doc__)
        sys.exit(2)
    packs = {"town": sys.argv[1], "dungeon": sys.argv[2]}
    for name, pack, n, under in TILE_MAP:
        img = load(packs, pack, n)
        if under:
            base = load(packs, *under)
            base.alpha_composite(img)
            img = base
        img.save(os.path.join(TILES, f"{name}.png"))
    for name, pack, n in SPRITE_MAP:
        img = load(packs, pack, n)
        img.save(os.path.join(SPRITES, f"{name}.png"))
        if name == "hero":
            # 素材只有正面：上、下、左用正面，右邊用鏡像，讓轉身時看得出方向
            img.save(os.path.join(SPRITES, "hero_down.png"))
            img.save(os.path.join(SPRITES, "hero_up.png"))
            img.save(os.path.join(SPRITES, "hero_left.png"))
            img.transpose(Image.FLIP_LEFT_RIGHT).save(os.path.join(SPRITES, "hero_right.png"))
    print(f"已換上 {len(TILE_MAP)} 個圖塊、{len(SPRITE_MAP)} 個角色與物件")


if __name__ == "__main__":
    main()
