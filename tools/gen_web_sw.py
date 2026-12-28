#!/usr/bin/env python3
"""網頁版建置時產生 sw.js 與快取版本。

用法：python3 tools/gen_web_sw.py <網頁輸出資料夾>
把 web/sw.js 的版本代號佔位符換成輸出資料夾所有網頁檔內容的 SHA-256 前 12 碼，並把實際檔案清單
填進預先快取清單，寫成輸出資料夾的 sw.js。任何一個網頁檔換版，快取名稱就會跟著換；同一頁載入的
HTML、JS、wasm 與資料都來自同一份版本快取，不會新舊混用。沒有 game.json、replay.html 時不會列進清單。
"""
import hashlib
import json
import os
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TEMPLATE = os.path.join(ROOT, "web", "sw.js")
REQUIRED = [
    "index.html",
    "rpg-player.wasm",
    "mq_js_bundle.js",
    "rpg-files.js",
    "manifest.webmanifest",
    "icons/icon-192.png",
    "icons/icon-512.png",
    "icons/icon-maskable-512.png",
]
ASSET_EXTENSIONS = {
    ".html", ".js", ".wasm", ".json", ".jsonl", ".webmanifest", ".png", ".ttf",
    ".css", ".jpg", ".jpeg", ".webp", ".svg", ".mp3", ".ogg", ".wav", ".ico",
}
SKIP_FILES = {"sw.js", "404.html"}


def list_precache(out):
    files = []
    for current, dirs, names in os.walk(out):
        dirs.sort()
        for name in sorted(names):
            rel = os.path.relpath(os.path.join(current, name), out).replace(os.sep, "/")
            if rel in SKIP_FILES:
                continue
            if os.path.splitext(name)[1].lower() in ASSET_EXTENSIONS:
                files.append(rel)
    return sorted(files)


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    out = sys.argv[1]
    with open(TEMPLATE, "rb") as f:
        template = f.read()
    for placeholder in (b"__BUILD_VERSION__", b"__PRECACHE__"):
        if placeholder not in template:
            sys.exit(f"web/sw.js 裡找不到 {placeholder.decode()} 佔位符")
    files = list_precache(out)
    for name in REQUIRED:
        if name not in files:
            sys.exit(f"找不到 {os.path.join(out, *name.split('/'))}，無法產生 sw.js")
    digest = hashlib.sha256()
    digest.update(template)
    for name in files:
        digest.update(name.encode("utf-8"))
        with open(os.path.join(out, *name.split("/")), "rb") as f:
            digest.update(f.read())
    version = digest.hexdigest()[:12]
    precache = json.dumps(files, ensure_ascii=False).encode("utf-8")
    data = template.replace(b"__BUILD_VERSION__", version.encode("ascii"))
    data = data.replace(b"__PRECACHE__", precache)
    with open(os.path.join(out, "sw.js"), "wb") as f:
        f.write(data)
    print(f"sw.js 快取版本：ai-rpg-engine-{version}（{len(files)} 個檔案）")


if __name__ == "__main__":
    main()
