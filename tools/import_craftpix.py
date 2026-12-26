#!/usr/bin/env python3
"""從 CraftPix.net 在 OpenGameArt 釋出的怪物（OGA-BY 3.0）切出戰鬥用的敵人圖（assets32/sprites/）。

來源（作者 CraftPix.net 2D Game Assets，要標註作者，見 assets32/CREDITS.md）：
- https://opengameart.org/content/top-down-rpg-slime-creatures-pixel-art（slime1.zip）
- https://opengameart.org/content/pixel-predator-plant-mob-character（pixel_predator_plant_mob_character.zip）

用法：python3 tools/import_craftpix.py <slime1 解壓資料夾> <plant 解壓資料夾>
取 Idle 第一列（面向下）第 0 格，切成正方形，戰鬥畫面放大時才是整數倍或接近整數倍。
"""
import sys
from pathlib import Path
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "assets32" / "sprites"
OUT.mkdir(parents=True, exist_ok=True)


def frame(path, box, name):
    im = Image.open(path).convert("RGBA")
    out = im.crop(box)
    out.save(OUT / f"{name}.png")
    print(name, out.size)


slime, plant = Path(sys.argv[1]), Path(sys.argv[2])
# 史萊姆在 64×64 格子裡約 22×25，切 32×32（戰鬥畫面 128 點，剛好 4 倍）
frame(slime / "Idle" / "Slime1_Idle_full.png", (17, 11, 49, 43), "enemy_slime")
# 食人花約 30×38，切 40×40
frame(plant / "Idle" / "Plant3_Idle_full.png", (12, 12, 52, 52), "enemy_plant")
