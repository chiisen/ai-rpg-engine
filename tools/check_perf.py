#!/usr/bin/env python3
"""檢查自動遊玩的效能統計是否在門檻內。用法：check_perf.py <perf.json> [名稱]

門檻都是跟硬體無關的計數器（CI 的虛擬顯示卡很慢，FPS 只記錄不判斷）：
- 暖機後新建的貼圖數不可超過圖片快取數量太多（每幀重新建貼圖是最常見的掉幀原因）
- 每幀記憶體配置次數平均 < 600
- 記憶體每 1000 幀增加 < 64 KB（越用越多）
- 整段最高記憶體 < 環境變數 PERF_MAX_HEAP_MB（預設 16 MB；抓字型快取一次撐大四倍這類問題）
"""
import os
import json
import sys

path = sys.argv[1]
name = sys.argv[2] if len(sys.argv) > 2 else path
d = json.load(open(path))
problems = []
if d["textures_after_warmup"] > d["sprite_cache"] + 10:
    problems.append(f"暖機後新建了 {d['textures_after_warmup']} 張貼圖，但快取只有 {d['sprite_cache']} 張：可能每幀重建貼圖")
if d["allocs_avg"] >= 600:
    problems.append(f"每幀平均配置 {d['allocs_avg']:.0f} 次（門檻 600）")
max_mb = float(os.environ.get("PERF_MAX_HEAP_MB", "16"))
if d.get("heap_kb_max", 0) / 1024 >= max_mb:
    problems.append(f"最高記憶體 {d['heap_kb_max'] / 1024:.1f} MB（門檻 {max_mb:.0f} MB）：可能字型快取或圖片快取一次撐大")
if d["heap_kb_per_1000_frames"] >= 64:
    problems.append(f"記憶體每 1000 幀增加 {d['heap_kb_per_1000_frames']:.1f} KB（門檻 64）：可能有東西越存越多")
print(f"== {name}：{d['frames']} 幀，平均 {d['ms_avg']:.1f} ms（約 {d['fps_avg']:.0f} FPS），"
      f"繪圖 {d['draws_avg']:.0f} 次／幀，配置 {d['allocs_avg']:.0f} 次／幀，"
      f"記憶體 {d['heap_kb_last'] / 1024:.1f} MB（最高 {d.get('heap_kb_max', 0) / 1024:.1f} MB，字型快取重建 {d.get('font_rebuilds', 0)} 次，每 1000 幀 {d['heap_kb_per_1000_frames']:+.2f} KB）")
for p in problems:
    print("  效能問題：" + p)
sys.exit(1 if problems else 0)
