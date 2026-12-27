#!/usr/bin/env python3
"""網頁版瀏覽器檢查：用無頭 Chromium 開網頁版，量實際每秒畫幾張。

超過上限（預設每秒 30 張，容許 15%）就失敗：回合制 RPG 不需要高更新率，跑太快只會吃 CPU、讓電腦卡。
也檢查網頁有沒有 JavaScript 錯誤。

用法：python3 tools/web_check.py <網頁資料夾>
需要：pip install playwright && python3 -m playwright install --with-deps chromium
（沒有網路下載 Chromium 時，設 CHROMIUM=/路徑/chromium 用現成的）
"""
import functools
import http.server
import os
import sys
import threading
import time

from playwright.sync_api import sync_playwright

# 無頭瀏覽器沒有顯示卡：用軟體 WebGL（SwiftShader）
ARGS = [
    "--ignore-gpu-blocklist",
    "--use-gl=angle",
    "--use-angle=swiftshader",
    "--enable-unsafe-swiftshader",
    "--no-sandbox",
]
CAP = 30
MEASURE_SECONDS = 5

# 在網頁自己的程式之前裝上：數「真的有畫東西的那幾拍」，不靠 index.html 自己報的數字，
# 這樣更新上限的程式被拿掉或改壞，也量得出來。
COUNT_FRAMES = """
(() => {
  let tick = 0, counted = -1;
  window.__drawnFrames = 0;
  const raf = window.requestAnimationFrame.bind(window);
  window.requestAnimationFrame = (cb) => raf((t) => { tick++; cb(t); });
  for (const P of [WebGLRenderingContext.prototype, WebGL2RenderingContext.prototype]) {
    for (const m of ["drawElements", "drawArrays", "clear"]) {
      const f = P[m];
      P[m] = function (...a) {
        if (counted !== tick) { counted = tick; window.__drawnFrames++; }
        return f.apply(this, a);
      };
    }
  }
})();
"""


class QuietHandler(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass


def serve(root):
    handler = functools.partial(QuietHandler, directory=root)
    srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    return srv


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    srv = serve(sys.argv[1])
    url = f"http://127.0.0.1:{srv.server_address[1]}/index.html"
    problems = []
    with sync_playwright() as p:
        kw = {"args": ARGS, "headless": True}
        if os.environ.get("CHROMIUM"):
            kw["executable_path"] = os.environ["CHROMIUM"]
        browser = p.chromium.launch(**kw)
        # 小視窗：軟體繪圖也跑得到每秒 60 張，沒有上限時才量得出來
        page = browser.new_page(viewport={"width": 640, "height": 360})
        page.add_init_script(COUNT_FRAMES)
        errors = []
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.goto(url)
        # 等遊戲開始畫（wasm 下載、字型快取）
        deadline = time.time() + 60
        while time.time() < deadline and page.evaluate("window.__drawnFrames") < 30:
            time.sleep(0.5)
        cap = page.evaluate("window.rpgFps")
        if cap != CAP:
            problems.append(f"更新上限是 {cap}，應該是 {CAP}（index.html 的更新上限沒載入？）")
        f0 = page.evaluate("window.__drawnFrames")
        time.sleep(MEASURE_SECONDS)
        f1 = page.evaluate("window.__drawnFrames")
        fps = (f1 - f0) / MEASURE_SECONDS
        print(f"網頁版實際更新率：每秒 {fps:.1f} 張（上限 {CAP}）")
        if fps > CAP * 1.15:
            problems.append(f"每秒更新 {fps:.1f} 張，超過上限 {CAP}，會白白吃 CPU")
        if fps < 3:
            problems.append(f"每秒只更新 {fps:.1f} 張，遊戲可能沒有在跑")
        # 換成 ?fps=60 要能改
        page.goto(url + "?fps=60")
        time.sleep(2)
        if page.evaluate("window.rpgFps") != 60:
            problems.append("網址加 ?fps=60 沒有改到更新上限")
        problems += [f"網頁錯誤：{e}" for e in errors]
        browser.close()
    srv.shutdown()
    if problems:
        print("\n".join("✗ " + p for p in problems))
        sys.exit(1)
    print("✓ 網頁版檢查通過")


if __name__ == "__main__":
    main()
