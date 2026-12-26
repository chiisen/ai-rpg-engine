#!/usr/bin/env bash
# 打包發行用的兩個 zip：Windows 版與網頁版。
# 用法：tools/package_release.sh <版本，例如 v0.8.3> <輸出資料夾>
# 需要先編譯好：
#   target/x86_64-pc-windows-gnu/release/rpg-player.exe、rpg-mcp.exe
#   dist/web（tools/build_web.sh）
# 以及本機（Linux）的 target/release/rpg-player，用來產生範例專案 slime_quest。
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
VERSION="${1:?要給版本，例如 v0.8.3}"
OUT="$(mkdir -p "${2:?要給輸出資料夾}" && cd "$2" && pwd)"
cd "$ROOT"

WIN_BIN="$ROOT/target/x86_64-pc-windows-gnu/release"
NATIVE="$ROOT/target/release/rpg-player"
for f in "$WIN_BIN/rpg-player.exe" "$WIN_BIN/rpg-mcp.exe" "$NATIVE" "$ROOT/dist/web/rpg-player.wasm"; do
  [ -f "$f" ] || { echo "找不到 $f，請先編譯" >&2; exit 1; }
done

STAGE="$(mktemp -d)"
PKG="$STAGE/ai-rpg-engine"
mkdir -p "$PKG"
cp "$WIN_BIN/rpg-player.exe" "$WIN_BIN/rpg-mcp.exe" LICENSE-MIT LICENSE-APACHE "$PKG/"
cp assets/CREDITS.md "$PKG/素材來源.md"
cp assets32/CREDITS.md "$PKG/素材作者-LPC-Revised.txt"
cp assets/fonts/OFL.txt "$PKG/字型授權-OFL.txt"
sed "s/{{VERSION}}/$VERSION/" packaging/快速開始.txt > "$PKG/快速開始.txt"
cp -r dist/web "$PKG/web"
mkdir -p "$PKG/skills" && cp -r skills/ai-rpg-engine "$PKG/skills/"
"$NATIVE" new "$PKG/slime_quest" >/dev/null
"$NATIVE" verify "$PKG/slime_quest/game_data" | tail -1

rm -f "$OUT/ai-rpg-engine-windows-x64.zip" "$OUT/ai-rpg-engine-web.zip"
(cd "$STAGE" && zip -qr "$OUT/ai-rpg-engine-windows-x64.zip" ai-rpg-engine)
(cd "$ROOT/dist" && zip -qr "$OUT/ai-rpg-engine-web.zip" web)
rm -rf "$STAGE"
ls -la "$OUT"/*.zip
