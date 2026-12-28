#!/usr/bin/env bash
# 編譯網頁版到 dist/web。用法：tools/build_web.sh [game_data 目錄]
# 給了 game_data 就一起打包成 game.json；沒給就玩內建範例。
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
rustup target add wasm32-unknown-unknown >/dev/null
cargo build --release -p rpg-player --target wasm32-unknown-unknown
mkdir -p "$ROOT/dist/web"
cp "$ROOT/target/wasm32-unknown-unknown/release/rpg-player.wasm" "$ROOT/dist/web/"
cp "$ROOT/web/index.html" "$ROOT/web/playground.html" "$ROOT/web/rpg-files.js" "$ROOT/web/mq_js_bundle.js" "$ROOT/web/manifest.webmanifest" "$ROOT/web/serve.bat" "$ROOT/web/serve.ps1" "$ROOT/web/網頁版說明.txt" "$ROOT/dist/web/"
mkdir -p "$ROOT/dist/web/icons"
cp "$ROOT/web/icons/"*.png "$ROOT/dist/web/icons/"
if [ "${1:-}" != "" ]; then
  cargo run --release -p rpg-player -- pack "$1" -o "$ROOT/dist/web/game.json"
fi
if [ -n "${PYTHON:-}" ]; then
  PY=("$PYTHON")
elif command -v python3 >/dev/null 2>&1 && python3 -c "" >/dev/null 2>&1; then
  PY=(python3)
elif command -v python >/dev/null 2>&1 && python -c "" >/dev/null 2>&1; then
  PY=(python)
elif command -v py >/dev/null 2>&1 && py -3 -c "" >/dev/null 2>&1; then
  PY=(py -3)
else
  echo "找不到 Python 3，無法產生 sw.js；可用 PYTHON=... 指定" >&2
  exit 1
fi
"${PY[@]}" "$ROOT/tools/gen_web_sw.py" "$ROOT/dist/web"
echo "完成：dist/web（Windows 雙擊 serve.bat；其他系統用 python3 -m http.server -d dist/web）"
