#!/usr/bin/env bash
# 打包發行用的 zip：Windows、Linux、macOS（有編好才打包）與網頁版。
# 用法：tools/package_release.sh <版本，例如 v0.8.3> <輸出資料夾>
# 需要先編譯好：
#   target/x86_64-pc-windows-gnu/release/rpg-player.exe、rpg-mcp.exe
#   target/release/rpg-player、rpg-mcp（Linux 版，也用來產生範例專案）
#   dist/web（tools/build_web.sh）
#   macOS 版放在 $MAC_BIN（預設 mac_bin/），可省略
# 以及本機（Linux）的 target/release/rpg-player，用來產生範例專案 slime_quest。
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
VERSION="${1:?要給版本，例如 v0.8.3}"
OUT="$(mkdir -p "${2:?要給輸出資料夾}" && cd "$2" && pwd)"
cd "$ROOT"

WIN_BIN="$ROOT/target/x86_64-pc-windows-gnu/release"
NATIVE_DIR="$ROOT/target/release"
NATIVE="$NATIVE_DIR/rpg-player"
# macOS 版由 Release 流程的 macOS 工作編好、放在這個資料夾（沒有就不打包 macOS 版）
MAC_BIN="${MAC_BIN:-$ROOT/mac_bin}"
for f in "$WIN_BIN/rpg-player.exe" "$WIN_BIN/rpg-mcp.exe" "$NATIVE" "$NATIVE_DIR/rpg-mcp" "$ROOT/dist/web/rpg-player.wasm"; do
  [ -f "$f" ] || { echo "找不到 $f，請先編譯" >&2; exit 1; }
done

# 打包一個平台：pkg <zip 名稱> <執行檔資料夾> <副檔名（.exe 或空）>
pkg() {
  local zip_name="$1" bin="$2" ext="$3"
  local STAGE PKG
  STAGE="$(mktemp -d)"
  PKG="$STAGE/ai-rpg-engine"
  mkdir -p "$PKG"
  cp "$bin/rpg-player$ext" "$bin/rpg-mcp$ext" LICENSE-MIT LICENSE-APACHE "$PKG/"
  chmod +x "$PKG/rpg-player$ext" "$PKG/rpg-mcp$ext"
  cp assets/CREDITS.md "$PKG/素材來源.md"
  cp assets32/CREDITS.md "$PKG/素材作者-LPC-Revised.txt"
  cp assets/fonts/OFL.txt "$PKG/字型授權-OFL.txt"
  sed "s/{{VERSION}}/$VERSION/" packaging/快速開始.txt > "$PKG/快速開始.txt"
  cp -r dist/web "$PKG/web"
  mkdir -p "$PKG/skills" && cp -r skills/ai-rpg-engine "$PKG/skills/"
  "$NATIVE" new "$PKG/slime_quest" >/dev/null
  "$NATIVE" verify "$PKG/slime_quest/game_data" | tail -1
  rm -f "$OUT/$zip_name"
  (cd "$STAGE" && zip -qry "$OUT/$zip_name" ai-rpg-engine)
  rm -rf "$STAGE"
}

pkg ai-rpg-engine-windows-x64.zip "$WIN_BIN" .exe
pkg ai-rpg-engine-linux-x64.zip "$NATIVE_DIR" ""
if [ -f "$MAC_BIN/rpg-player" ]; then
  pkg ai-rpg-engine-macos.zip "$MAC_BIN" ""
else
  echo "沒有 macOS 執行檔（$MAC_BIN），略過 macOS 版"
fi
rm -f "$OUT/ai-rpg-engine-web.zip"
(cd "$ROOT/dist" && zip -qr "$OUT/ai-rpg-engine-web.zip" web)
ls -la "$OUT"/*.zip
