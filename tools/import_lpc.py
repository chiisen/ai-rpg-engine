#!/usr/bin/env python3
"""從「LPC Revised」切出 32×32 格子用的內建圖（assets32/）。

來源：https://github.com/ElizaWy/LPC （OGA-BY 3.0／CC-BY 3.0，要標註作者，見 assets32/CREDITS.md）
用法：python3 tools/import_lpc.py <LPC-main 資料夾>
（原始素材約 500 MB，不放進 repo；這個腳本只切出引擎要用的部分。）

產生：
- assets32/tiles/*.png：草地、泥土、沙地、水、牆、樹、岩石、地板、橋、高草叢、花草裝飾
- assets32/tiles/grass_edge.png、water_edge.png：自動接邊用的圖集（3×6 格：上半是島、下半是洞），
  引擎用四分之一格拼出邊緣與凹凸角（rpg_schema::autotile）
- assets32/sprites/*.png：主角與 NPC 的走路圖（4 列：下、右、上、左 × 4 格，每格 64×64，
  用身體、頭、眼睛、髮型、衣服、褲子、鞋子分層合成）、寶箱、門、柵欄
"""
import sys
from pathlib import Path
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
SRC = Path(sys.argv[1]) if len(sys.argv) > 1 else Path("LPC-main")
OUT = ROOT / "assets32"
(OUT / "tiles").mkdir(parents=True, exist_ok=True)
(OUT / "sprites").mkdir(parents=True, exist_ok=True)


def img(rel):
    return Image.open(SRC / rel).convert("RGBA")


def cell(im, x, y, w=1, h=1, g=32):
    return im.crop((x * g, y * g, (x + w) * g, (y + h) * g))


def save(im, kind, name):
    im.save(OUT / kind / f"{name}.png")
    print(f"{kind}/{name}", im.size)


def on(base, top):
    out = base.copy()
    out.alpha_composite(top)
    return out


terrain = img("Terrain/terrain_summer.png")
grass = cell(terrain, 4, 1)
save(grass, "tiles", "grass")
save(cell(terrain, 3, 1), "tiles", "grass_v1")
save(cell(terrain, 5, 2), "tiles", "grass_v2")
save(cell(terrain, 3, 2), "tiles", "grass_v3")
save(cell(terrain, 4, 3), "tiles", "dirt")
save(cell(terrain, 7, 5), "tiles", "sand")
save(cell(terrain, 1, 11), "tiles", "water")
# 自動接邊圖集：草地（島＋洞，透明處露出底下的地面）、水（在草地裡的島＋洞）
grass_edge = Image.new("RGBA", (96, 192))
grass_edge.paste(cell(terrain, 0, 0, 3, 3), (0, 0))
grass_edge.paste(cell(terrain, 0, 3, 3, 3), (0, 96))
save(grass_edge, "tiles", "grass_edge")
water_edge = Image.new("RGBA", (96, 192))
water_edge.paste(cell(terrain, 0, 10, 3, 3), (0, 0))
hole = cell(terrain, 3, 10, 3, 3)
# 洞的中間是透明的；接邊時只會取用四個角落的凹角
water_edge.paste(hole, (0, 96))
save(water_edge, "tiles", "water_edge")

plants = img("Terrain/plants_summer.png")
save(on(grass, cell(plants, 8, 1)), "tiles", "grass_tall")

walls = img("Structure/Walls/Brick Wall A.png")
save(cell(walls, 4, 1), "tiles", "wall")

save(cell(img("Structure/Floor/Wood Floor A.png"), 1, 1), "tiles", "floor_wood")
save(cell(img("Structure/Floor/Tile B.png"), 1, 1), "tiles", "floor_stone")

bridge = img("Structure/Bridges/Wood Bridge A - Rails.png")
save(cell(bridge, 1, 1), "tiles", "bridge")

rocks = img("Terrain/Rocks, Grasslands.png")
save(on(grass, cell(rocks, 4, 2)), "tiles", "rock")

trees = img("Terrain/trees_summer.png")
tree = trees.crop((128, 0, 224, 128))
tree = tree.crop(tree.getbbox())
shadow = trees.crop((0, 32, 96, 64))
canvas = Image.new("RGBA", (96, tree.height + 6))
canvas.alpha_composite(shadow, (0, canvas.height - 26))
canvas.alpha_composite(tree, ((96 - tree.width) // 2, 0))
save(canvas, "tiles", "tree")

# 花草裝飾：16×16 的小花放在 32×32 格子中間偏下
wild = img("Terrain/wildflowers_summer.png")
for i, (x, y) in enumerate([(0, 0), (3, 2), (2, 4), (6, 6)]):
    d = Image.new("RGBA", (32, 32))
    d.alpha_composite(cell(wild, x, y, g=16), (8, 12))
    save(d, "tiles", f"decor_flower_{'abcd'[i]}")
for i, (x, y) in enumerate([(5, 3), (5, 2)]):
    d = Image.new("RGBA", (32, 32))
    small = cell(rocks, x, y)
    d.alpha_composite(small, (0, 0))
    save(d, "tiles", f"decor_rock_{'ab'[i]}")

# 物件
chest = img("Objects/Furniture/Chest.png")
save(cell(chest, 0, 0), "sprites", "chest_closed")
save(cell(chest, 0, 1), "sprites", "chest_open")
doors = img("Structure/Doors/32x64px Doors/15 Panel Door A.png")
door = doors.crop((224, 32, 256, 96))
door = door.crop(door.getbbox())
# 地圖上的門只佔一格：取門板下半（把手那段）
save(door.crop((0, door.height - 32, 32, door.height)), "sprites", "door")
fence = img("Structure/Fences/Plain Fence A.png")
# 柵欄門：一根柱子加兩側橫木，一格見方
save(fence.crop((32, 0, 64, 32)), "sprites", "gate_closed")

# 角色：分層合成走路圖
C = "Characters/"


def char(name, body, head, skin, eyes, hair, hair_color, torso, torso_color, legs, legs_color,
         feet, feet_color, extra=()):
    form = "Masculine, Thin" if "Masculine" in body else "Feminine, Thin"
    layers = [
        f"{C}Body/{body}/{skin}/Walk.png",
        f"{C}Head/{head}/{skin}/Walk.png",
        f"{C}Head/Head Overlay - Eyes/{eyes}/Walk.png",
        f"{C}Clothing/{form}/Feet/{feet}/{feet_color}/Walk.png",
        f"{C}Clothing/{form}/Legs/{legs}/{legs_color}/Walk.png",
        f"{C}Clothing/{form}/Torso/{torso}/{torso_color}/Walk.png",
        f"{C}Hair/{hair}/{hair_color}/Walk.png",
    ] + [f"{C}{e}/Walk.png" for e in extra]

    def compose(anim, width):
        out = Image.new("RGBA", (width, 256))
        for rel in layers:
            p = SRC / rel.replace("/Walk.png", f"/{anim}.png")
            if not p.exists():
                raise SystemExit(f"找不到 {p.relative_to(SRC)}")
            out.alpha_composite(Image.open(p).convert("RGBA"))
        return out

    walk = compose("Walk", 512)
    idle = compose("Idle", 192)
    # LPC Revised 的列：上、左、下、右；引擎要：下、右、上、左。
    # 第 0 格站立（Idle 第 0 格），第 1、3 格跨步（Walk 第 2、6 格），第 2 格兩腳交會（Walk 第 4 格）
    sheet = Image.new("RGBA", (256, 256))
    for out_row, src_row in enumerate([2, 3, 0, 1]):
        for out_col, (src, src_col) in enumerate([(idle, 0), (walk, 2), (walk, 4), (walk, 6)]):
            y = src_row * 64
            frame = src.crop((src_col * 64, y, src_col * 64 + 64, y + 64))
            sheet.alpha_composite(frame, (out_col * 64, out_row * 64))
    save(sheet, "sprites", name)


M, F = "Body 02 - Masculine, Thin", "Body 01 - Feminine, Thin"
HM, HF, HE = "Head 02 - Masculine", "Head 01 - Feminine", "Head 03 - Elderly"
char("hero", M, HM, "Peach", "Brown", "Short 02 - Parted", "Brown",
     "Shirt 04 - T-shirt", "Blue", "Pants 03 - Pants", "Brown", "Shoes 02 - Boots", "Brown")
char("npc_elder", M, HE, "Tan", "Gray", "Short 06 - Balding", "Gray",
     "Shirt 07 - Buttoned Longsleeve Shirt", "Purple", "Pants 03 - Pants", "Gray",
     "Shoes 01 - Shoes", "Black", extra=["Hair/Facial Hair 07 - Medium Beard/Gray"])
char("npc_villager", F, HF, "Honey", "Green", "Medium 07 - Bob, Side Part", "Black",
     "Shirt 06 - Scoop T-shirt", "Green", "Pants 04 - Cuffed Pants", "Denim",
     "Shoes 01 - Shoes", "Brown")
char("npc_merchant", M, HM, "Bronze", "Brown", "Short 05 - Natural", "Black",
     "Shirt 09 - Polo", "Amber", "Pants 03 - Pants", "Black", "Shoes 01 - Shoes", "Black")
char("npc_innkeeper", F, HF, "Peach", "Blue", "Medium 04 - Bangs & Bun", "Chestnut",
     "Shirt 07 - Buttoned Longsleeve Shirt", "Red", "Pants 03 - Pants", "Brown",
     "Shoes 01 - Shoes", "Brown")
char("npc_traveler", M, HM, "Coffee", "Brown", "Short 03 - Curly", "Black",
     "Shirt 02 - V-neck Longsleeve Shirt", "Teal", "Pants 04 - Cuffed Pants", "Leather",
     "Shoes 02 - Boots", "Black")
char("npc_lina", F, HF, "Porcelain", "Purple", "Medium 03 - Idol", "Raven",
     "Shirt 03 - Scoop Longsleeve Shirt", "Purple", "Pants 02 - Leggings", "Black",
     "Shoes 02 - Boots", "Brown")
