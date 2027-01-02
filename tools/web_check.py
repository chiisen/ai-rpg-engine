#!/usr/bin/env python3
"""網頁版瀏覽器檢查：用無頭 Chromium 開網頁版，量實際每秒畫幾張，也檢查 PWA。

更新率超過上限（預設每秒 30 張，容許 15%）就失敗：回合制 RPG 不需要高更新率，跑太快只會吃 CPU、讓電腦卡。
也檢查網頁有沒有 JavaScript 錯誤，以及：
- manifest 可讀、圖示尺寸正確、路徑都是相對路徑
- service worker 啟用並快取遊戲檔案（沒有 game.json 時 404 不影響安裝）
- 第一次載入後斷網重新整理仍能開遊戲
- 換一版檔案後會出現更新提示，玩家沒按之前不自動重整，按下後載入新版，存檔仍在
- 更新提示按「稍後」會收起、不換版、不重整，下次重新整理再提示
- 遊樂場與重播頁和它們直接載入的檔案是同一版（不新舊混用）
- 遊樂場「顯示」各區塊開關、錄影模式進出與設定保留、快捷鍵與窄畫面
- navigator.storage.persist() 被拒絕時照常遊玩、不跳錯誤

用法：python3 tools/web_check.py <網頁資料夾>
需要：pip install playwright && python3 -m playwright install --with-deps chromium
（沒有網路下載 Chromium 時，設 CHROMIUM=/路徑/chromium 用現成的）
"""
import functools
import http.server
import os
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import threading
import time
import urllib.parse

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
TOOLS = os.path.dirname(os.path.abspath(__file__))
CORE_FILES = [
    "index.html",
    "rpg-player.wasm",
    "mq_js_bundle.js",
    "rpg-files.js",
    "manifest.webmanifest",
    "icons/icon-192.png",
    "icons/icon-512.png",
    "icons/icon-maskable-512.png",
]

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
    extensions_map = {
        **getattr(http.server.SimpleHTTPRequestHandler, "extensions_map", {}),
        ".webmanifest": "application/manifest+json",
    }

    def log_message(self, *args):
        pass


def serve(root):
    handler = functools.partial(QuietHandler, directory=root)
    srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    return srv


def png_size(path):
    with open(path, "rb") as f:
        head = f.read(24)
    if head[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"{path} 不是 PNG")
    return struct.unpack(">II", head[16:24])


def wait_drawn(page, minimum=30, timeout=60):
    deadline = time.time() + timeout
    while time.time() < deadline:
        try:
            if page.evaluate("window.__drawnFrames") >= minimum:
                return True
        except Exception:
            pass
        time.sleep(0.5)
    return False


def check_manifest(page, site, problems):
    try:
        data = page.evaluate(
            """async () => {
              const r = await fetch("manifest.webmanifest");
              return { status: r.status, json: await r.json() };
            }"""
        )
    except Exception as e:
        problems.append(f"manifest 讀不到：{e}")
        return
    if data["status"] != 200:
        problems.append(f"manifest 回應 {data['status']}，應該是 200")
        return
    manifest = data["json"]
    for field in ["name", "start_url", "scope", "display", "background_color"]:
        if not manifest.get(field):
            problems.append(f"manifest 缺少 {field}")
    if manifest.get("display") not in ("standalone", "fullscreen"):
        problems.append(f"manifest 的 display 是 {manifest.get('display')!r}，應該是 standalone 或 fullscreen")
    for field in ["start_url", "scope"]:
        value = manifest.get(field, "")
        if not isinstance(value, str) or value.startswith("/") or "://" in value:
            problems.append(f"manifest 的 {field} 不是相對路徑：{value!r}")
    seen = {}
    for icon in manifest.get("icons", []):
        src = icon.get("src", "")
        if not src or src.startswith("/") or "://" in src:
            problems.append(f"manifest 圖示不是相對路徑：{src!r}")
            continue
        rel = urllib.parse.urlparse(src).path
        path = os.path.join(site, *rel.split("/"))
        if not os.path.isfile(path):
            problems.append(f"manifest 圖示不存在：{src}")
            continue
        width, height = png_size(path)
        if icon.get("sizes") != f"{width}x{height}":
            problems.append(f"圖示 {src} 實際是 {width}x{height}，manifest 寫 {icon.get('sizes')}")
        for purpose in icon.get("purpose", "any").split():
            seen.setdefault(purpose, set()).add(f"{width}x{height}")
    for need in ("192x192", "512x512"):
        if need not in seen.get("any", set()):
            problems.append(f"manifest 缺少 {need} 的 any 圖示")
    if "512x512" not in seen.get("maskable", set()):
        problems.append("manifest 缺少 512x512 的 maskable 圖示")


def cache_paths(page, cache_name):
    return page.evaluate(
        """async (name) => {
          const cache = await caches.open(name);
          return (await cache.keys()).map((r) => new URL(r.url).pathname);
        }""",
        cache_name,
    )


def run_gen_web_sw(site):
    return subprocess.run(
        [sys.executable, os.path.join(TOOLS, "gen_web_sw.py"), site],
        check=True,
        capture_output=True,
        text=True,
    ).stdout.strip()


def set_page_test_markers(site, version):
    """在輸出複本裡的頁面與 JS/重播檔加上版本記號，用來檢查同一頁是否新舊混用。"""
    for rel, meta in [
        ("index.html", "rpg-test-index"),
        ("playground.html", "rpg-test-playground"),
        ("replay.html", "rpg-test-replay"),
    ]:
        path = os.path.join(site, rel)
        if not os.path.isfile(path):
            continue
        with open(path, encoding="utf-8") as f:
            html = f.read()
        html = re.sub(rf'<meta name="{meta}" content="[^"]*">\n?', "", html)
        if "</head>" not in html:
            continue
        tag = f'<meta name="{meta}" content="{version}">'
        with open(path, "w", encoding="utf-8", newline="") as f:
            f.write(html.replace("</head>", tag + "\n</head>", 1))
    js = os.path.join(site, "rpg-files.js")
    with open(js, encoding="utf-8") as f:
        text = f.read()
    text = re.sub(r'^window\.__rpgFilesTestVersion = "[^"]*";\n', "", text)
    with open(js, "w", encoding="utf-8", newline="") as f:
        f.write(f'window.__rpgFilesTestVersion = "{version}";\n' + text)
    replay_data = os.path.join(site, "replays", "ring-quest.jsonl")
    if os.path.isfile(replay_data):
        with open(replay_data, encoding="utf-8") as f:
            lines = [line for line in f.read().splitlines() if "rpg-test-replay-file:" not in line]
        lines.append(f'{{"kind":"note","text":"rpg-test-replay-file:{version}"}}')
        with open(replay_data, "w", encoding="utf-8", newline="") as f:
            f.write("\n".join(lines) + "\n")


def wait_iframe_index_marker(page, timeout=20):
    deadline = time.time() + timeout
    while time.time() < deadline:
        try:
            value = page.evaluate(
                """() => {
                  const f = document.getElementById("game");
                  const d = f && f.contentDocument;
                  const m = d && d.querySelector('meta[name="rpg-test-index"]');
                  return m ? m.content : null;
                }"""
            )
            if value:
                return value
        except Exception:
            pass
        time.sleep(0.2)
    return None


def check_pages_same_version(browser, origin, source, tmp, problems):
    """遊樂場與重播頁重新整理後，頁面自己載入的檔案必須同一版（不能 HTML 新、JS 舊）。"""
    site = os.path.join(tmp, "pages", "ai-rpg-engine")
    shutil.copytree(source, site)
    set_page_test_markers(site, "v1")
    run_gen_web_sw(site)
    base = origin + "/pages/ai-rpg-engine/"
    context = browser.new_context(viewport={"width": 640, "height": 360})
    page = context.new_page()
    page_errors = []
    page.on("pageerror", lambda e: page_errors.append(str(e)))
    try:
        page.goto(base + "playground.html")
        try:
            page.evaluate("async () => { await navigator.serviceWorker.ready; }")
            page.wait_for_function("navigator.serviceWorker.controller !== null", timeout=30000)
        except Exception as e:
            problems.append(f"遊樂場的 service worker 沒有啟用：{e}")
            return
        # 部署新版：playground.html 與 rpg-files.js（以及遊戲頁）都換版，重跑 gen_web_sw.py。
        set_page_test_markers(site, "v2")
        run_gen_web_sw(site)
        page.reload()
        try:
            page.wait_for_function("window.__rpgFilesTestVersion !== undefined", timeout=15000)
        except Exception:
            pass
        index_version = wait_iframe_index_marker(page, 20)
        pg = page.evaluate(
            """() => {
              const meta = (sel) => { const el = document.querySelector(sel); return el ? el.content : null; };
              return { playground: meta('meta[name="rpg-test-playground"]'), rpgFiles: window.__rpgFilesTestVersion || null };
            }"""
        )
        if not (pg["playground"] and pg["rpgFiles"] and index_version):
            problems.append(f"遊樂場缺少版本記號：{pg}，iframe index={index_version}")
        elif not (pg["playground"] == pg["rpgFiles"] == index_version):
            problems.append(
                "遊樂場新舊檔混用：playground.html="
                f"{pg['playground']}、rpg-files.js={pg['rpgFiles']}、iframe index.html={index_version}"
            )
        replay_path = os.path.join(site, "replay.html")
        if not os.path.isfile(replay_path):
            print("略過 replay.html 檢查：輸出資料夾沒有 replay.html")
        else:
            page.goto(base + "replay.html")
            try:
                page.wait_for_function("navigator.serviceWorker.controller !== null", timeout=15000)
            except Exception:
                pass
            index_version = wait_iframe_index_marker(page, 20)
            rv = page.evaluate(
                """async () => {
                  const meta = (sel) => { const el = document.querySelector(sel); return el ? el.content : null; };
                  let jsonl = null;
                  try {
                    const r = await fetch("replays/ring-quest.jsonl");
                    if (r.ok) {
                      const t = await r.text();
                      jsonl = t.includes("rpg-test-replay-file:v2") ? "v2"
                        : (t.includes("rpg-test-replay-file:v1") ? "v1" : null);
                    }
                  } catch (e) {}
                  return { replay: meta('meta[name="rpg-test-replay"]'), jsonl };
                }"""
            )
            if not (rv["replay"] and index_version):
                problems.append(f"重播頁缺少版本記號：{rv}，iframe index={index_version}")
            elif rv["replay"] != index_version:
                problems.append(
                    f"重播頁新舊檔混用：replay.html={rv['replay']}、iframe index.html={index_version}"
                )
            if rv["jsonl"] and rv["jsonl"] != rv["replay"]:
                problems.append(
                    f"重播頁新舊檔混用：replay.html={rv['replay']}、replays/ring-quest.jsonl={rv['jsonl']}"
                )
        if page_errors:
            problems.append("遊樂場／重播頁出現網頁錯誤：" + "；".join(page_errors))
    finally:
        context.close()


PANEL_KEY = "ai-rpg-engine:playground-panels"
PANEL_DEFAULTS = {"files": True, "edit": True, "issues": True, "mcp": False, "ai": True, "bar": True}
RECORD_PANELS = {"files": False, "edit": False, "issues": False, "mcp": False, "ai": True, "bar": False}
PANEL_STATE = """() => {
  const vis = (id) => {
    const e = document.getElementById(id);
    if (!e) return false;
    const s = getComputedStyle(e);
    const r = e.getBoundingClientRect();
    return s.display !== "none" && s.visibility !== "hidden" && r.width > 0 && r.height > 0;
  };
  const header = document.querySelector("header");
  const hr = header.getBoundingClientRect();
  const checks = {};
  document.querySelectorAll("#showlist input[type=checkbox]").forEach((cb) => {
    checks[cb.id.slice(5)] = cb.checked;
  });
  const gr = document.getElementById("game").getBoundingClientRect();
  const game = document.getElementById("game");
  let innerFocus = null;
  try { innerFocus = game.contentDocument && game.contentDocument.activeElement && game.contentDocument.activeElement.id; } catch (e) {}
  return {
    checks,
    header: getComputedStyle(header).display !== "none" && hr.height > 0,
    headerFixed: getComputedStyle(header).position === "fixed",
    files: vis("files"), edit: vis("edit"), issues: vis("issues"), console: vis("console"), game: vis("game"),
    gameW: gr.width, gameH: gr.height, viewportW: innerWidth, viewportH: innerHeight,
    recordLabel: document.getElementById("record").textContent,
    mcpLabel: document.getElementById("mcp").textContent,
    peek: document.body.classList.contains("peek-bar"),
    outerFocus: document.activeElement === game,
    innerFocus,
    scrollW: document.documentElement.scrollWidth,
    stored: localStorage.getItem("ai-rpg-engine:playground-panels"),
  };
}"""


def panel_state(page):
    return page.evaluate(PANEL_STATE)


def check_playground_panels(browser, origin, problems):
    """遊樂場區塊開關、錄影模式進出、設定保留、快捷鍵與窄畫面。"""
    context = browser.new_context(viewport={"width": 1280, "height": 720})
    page = context.new_page()
    errors = []
    page.on("pageerror", lambda e: errors.append(str(e)))
    url = origin + "/ai-rpg-engine/playground.html"

    def wait_panels():
        page.wait_for_function("document.getElementById('show-files') !== null", timeout=15000)

    def reload_panels():
        page.reload(wait_until="domcontentloaded")
        wait_panels()

    def open_menu():
        if page.evaluate("() => document.getElementById('showlist').hidden"):
            page.click("#showbtn")

    def set_switch(key, on):
        open_menu()
        cb = page.locator(f"#show-{key}")
        if cb.is_checked() != on:
            cb.click()
        page.wait_for_function(f"() => document.getElementById('show-{key}').checked === {str(on).lower()}", timeout=5000)

    def expect_checks(state, expected, where):
        got = {k: state["checks"].get(k) for k in PANEL_DEFAULTS}
        if got != expected:
            problems.append(f"遊樂場開關狀態不對（{where}）：{got}，應該是 {expected}")

    def expect_layout(state, expected, where):
        want_edit = expected["mcp"] or expected["edit"]
        if state["files"] != expected["files"]:
            problems.append(f"檔案清單顯示狀態不對（{where}）：{state['files']}")
        if (state["edit"] or state["console"]) != want_edit:
            problems.append(f"編輯區／工具台顯示狀態不對（{where}）：edit={state['edit']} console={state['console']}，應該是 {want_edit}")
        if state["issues"] != expected["issues"]:
            problems.append(f"檢查結果顯示狀態不對（{where}）：{state['issues']}")
        if state["header"] != expected["bar"]:
            problems.append(f"工具列顯示狀態不對（{where}）：{state['header']}，應該是 {expected['bar']}")
        if expected["mcp"] and state["mcpLabel"] != "回到編輯器":
            problems.append(f"MCP 工具台開著時按鈕文字不對（{where}）：{state['mcpLabel']}")
        if not expected["mcp"] and state["mcpLabel"] != "MCP 工具台":
            problems.append(f"MCP 工具台關著時按鈕文字不對（{where}）：{state['mcpLabel']}")

    try:
        page.goto(url, wait_until="domcontentloaded")
        wait_panels()
        page.wait_for_function("document.querySelector('#files div') !== null", timeout=60000)
        s = panel_state(page)
        expect_checks(s, PANEL_DEFAULTS, "預設")
        expect_layout(s, PANEL_DEFAULTS, "預設")
        if s["recordLabel"] != "錄影模式":
            problems.append(f"預設錄影模式按鈕文字不對：{s['recordLabel']}")

        # 逐一測試每個開關的開／關與重新整理後保留
        for key in ["files", "edit", "issues", "mcp", "ai", "bar"]:
            default = PANEL_DEFAULTS[key]
            target = not default
            with_target = dict(PANEL_DEFAULTS)
            with_target[key] = target
            set_switch(key, target)
            s = panel_state(page)
            expect_checks(s, with_target, f"{key} 關卡")
            expect_layout(s, with_target, f"{key} 關卡")
            stored = s["stored"] or ""
            if f'"{key}":{str(target).lower()}' not in stored:
                problems.append(f"開關 {key} 沒有寫進 localStorage：{stored}")
            reload_panels()
            s = panel_state(page)
            expect_checks(s, with_target, f"{key} 重新整理後")
            expect_layout(s, with_target, f"{key} 重新整理後")
            if key == "bar":
                # 工具列隱藏時可用快捷鍵叫出來，再從「顯示」選單把工具列打開
                page.keyboard.press("Control+Shift+Backquote")
                page.wait_for_function("() => document.body.classList.contains('peek-bar')", timeout=3000)
                page.keyboard.press("Control+Shift+Backquote")
                page.wait_for_function("() => !document.body.classList.contains('peek-bar')", timeout=3000)
                page.keyboard.press("Control+Shift+Backquote")
                page.wait_for_function("() => document.body.classList.contains('peek-bar')", timeout=3000)
            set_switch(key, default)
            s = panel_state(page)
            expect_checks(s, PANEL_DEFAULTS, f"{key} 還原")
            expect_layout(s, PANEL_DEFAULTS, f"{key} 還原")

        # 既有的「MCP 工具台」按鈕要和選單開關同步
        page.click("#mcp")
        s = panel_state(page)
        if not s["checks"]["mcp"] or not s["console"] or s["mcpLabel"] != "回到編輯器":
            problems.append(f"按「MCP 工具台」按鈕沒有和選單開關同步：{s}")
        page.click("#mcp")
        s = panel_state(page)
        if s["checks"]["mcp"] or s["console"] or s["mcpLabel"] != "MCP 工具台":
            problems.append(f"再按「MCP 工具台」按鈕沒有關掉工具台：{s}")
        # 切換後鍵盤焦點回到遊戲 iframe 裡的畫布
        set_switch("ai", False)
        s = panel_state(page)
        if not s["outerFocus"] or s["innerFocus"] != "glcanvas":
            problems.append(f"切換開關後鍵盤焦點沒有回到遊戲畫面：outer={s['outerFocus']} inner={s['innerFocus']}")
        set_switch("ai", True)

        # 只開編輯區加遊戲：遊戲至少占寬度約六成
        set_switch("files", False)
        set_switch("issues", False)
        set_switch("bar", False)
        s = panel_state(page)
        if s["gameW"] < s["viewportW"] * 0.6 - 1:
            problems.append(f"只開編輯區加遊戲時遊戲寬度只有 {s['gameW']:.0f}／{s['viewportW']}，不到六成")
        if s["gameH"] < s["viewportH"] - 1:
            problems.append(f"工具列藏起來後遊戲沒有用滿高度：{s['gameH']:.0f}／{s['viewportH']}")
        if s["files"] or s["issues"] or s["header"]:
            problems.append(f"關掉的區塊還占著位置：{s}")
        # 全部關掉只剩遊戲時，遊戲填滿整個畫面
        page.keyboard.press("Control+Shift+Backquote")
        page.wait_for_function("() => document.body.classList.contains('peek-bar')", timeout=3000)
        set_switch("edit", False)
        page.keyboard.press("Control+Shift+Backquote")
        page.wait_for_function("() => !document.body.classList.contains('peek-bar')", timeout=3000)
        s = panel_state(page)
        if abs(s["gameW"] - s["viewportW"]) > 1 or abs(s["gameH"] - s["viewportH"]) > 1:
            problems.append(f"只剩遊戲時沒有填滿畫面：{s['gameW']:.0f}x{s['gameH']:.0f}")
        page.keyboard.press("Control+Shift+Backquote")
        page.wait_for_function("() => document.body.classList.contains('peek-bar')", timeout=3000)
        set_switch("bar", True)
        set_switch("edit", True)
        set_switch("files", True)
        set_switch("issues", True)

        # 設定內容壞掉時用預設值，不可報錯
        page.evaluate("(k) => localStorage.setItem(k, '{not json')", PANEL_KEY)
        reload_panels()
        s = panel_state(page)
        expect_checks(s, PANEL_DEFAULTS, "設定壞掉")
        expect_layout(s, PANEL_DEFAULTS, "設定壞掉")
        page.evaluate(
            "(k) => localStorage.setItem(k, JSON.stringify({show: {files: 'bad', edit: 0, issues: null, mcp: 1, bar: false, ai: true}}))",
            PANEL_KEY,
        )
        reload_panels()
        s = panel_state(page)
        mixed = dict(PANEL_DEFAULTS)
        mixed["bar"] = False
        expect_checks(s, mixed, "設定部分壞掉")
        expect_layout(s, mixed, "設定部分壞掉")
        # 舊版存過手機方向鍵開關的設定：忽略 dpad，其他選擇保留，不可報錯
        page.evaluate(
            "(k) => localStorage.setItem(k, JSON.stringify({show: {files: false, edit: true, issues: true, mcp: false, dpad: false, ai: true, bar: true}}))",
            PANEL_KEY,
        )
        reload_panels()
        s = panel_state(page)
        old_with_dpad = dict(PANEL_DEFAULTS)
        old_with_dpad["files"] = False
        expect_checks(s, old_with_dpad, "舊設定含 dpad")
        expect_layout(s, old_with_dpad, "舊設定含 dpad")
        page.evaluate("(k) => localStorage.removeItem(k)", PANEL_KEY)
        reload_panels()

        # 錄影模式：套用錄影欄位、重新整理保留、快捷鍵／上緣叫出工具列、離開回到進入前設定
        before_state = {"files": True, "edit": False, "issues": True, "mcp": False, "ai": True, "bar": True}
        page.evaluate(
            "([k, s]) => localStorage.setItem(k, JSON.stringify({show: s, recording: false, before: null}))",
            [PANEL_KEY, before_state],
        )
        reload_panels()
        s = panel_state(page)
        expect_checks(s, before_state, "錄影前設定")
        page.wait_for_function(
            "(() => { const d = document.getElementById('game').contentDocument; return d && d.getElementById('glcanvas') && /embed=1/.test(d.location.search); })()",
            timeout=30000,
        )
        page.evaluate("() => { document.getElementById('game').contentWindow.__panelStay = 'stay'; }")
        page.click("#record")
        s = panel_state(page)
        expect_checks(s, RECORD_PANELS, "進入錄影模式")
        expect_layout(s, RECORD_PANELS, "進入錄影模式")
        if s["recordLabel"] != "結束錄影模式":
            problems.append(f"錄影模式按鈕文字不對：{s['recordLabel']}")
        if abs(s["gameW"] - s["viewportW"]) > 1 or abs(s["gameH"] - s["viewportH"]) > 1:
            problems.append(f"錄影模式沒有讓遊戲填滿畫面：{s['gameW']:.0f}x{s['gameH']:.0f}")
        if s["peek"] or s["header"]:
            problems.append("進入錄影模式後工具列沒有隱藏")
        if page.evaluate("() => document.getElementById('game').contentWindow.__panelStay") != "stay":
            problems.append("切換錄影模式時 iframe 被重新載入了")

        reload_panels()
        s = panel_state(page)
        expect_checks(s, RECORD_PANELS, "錄影模式重新整理後")
        expect_layout(s, RECORD_PANELS, "錄影模式重新整理後")
        if s["recordLabel"] != "結束錄影模式":
            problems.append(f"重新整理後錄影模式狀態沒保留：{s['recordLabel']}")
        page.wait_for_function(
            "(() => { const d = document.getElementById('game').contentDocument; return d && d.getElementById('glcanvas') && /embed=1/.test(d.location.search); })()",
            timeout=30000,
        )
        page.evaluate("() => { document.getElementById('game').contentWindow.__panelStay = 'stay2'; }")
        page.evaluate("() => { document.getElementById('game').contentDocument.getElementById('glcanvas').focus(); }")
        page.keyboard.press("Escape")
        time.sleep(0.2)
        s = panel_state(page)
        if s["peek"] or s["header"]:
            problems.append("按 Esc 不應該叫出工具列（那是遊戲的選單鍵）")
        page.keyboard.press("Control+Shift+Backquote")
        page.wait_for_function("() => document.body.classList.contains('peek-bar')", timeout=3000)
        s = panel_state(page)
        if not s["header"] or not s["headerFixed"]:
            problems.append(f"錄影模式下在 iframe 裡按快捷鍵沒有叫出工具列：{s}")
        if page.evaluate("() => document.getElementById('game').contentWindow.__panelStay") != "stay2":
            problems.append("叫出工具列時 iframe 被重新載入了")
        page.keyboard.press("Control+Shift+Backquote")
        page.wait_for_function("() => !document.body.classList.contains('peek-bar')", timeout=3000)
        page.mouse.move(2, 2)
        page.wait_for_function("() => document.body.classList.contains('peek-bar')", timeout=3000)
        if not panel_state(page)["header"]:
            problems.append("滑鼠移到畫面最上緣沒有叫出工具列")
        page.mouse.move(2, 300)
        page.wait_for_function("() => !document.body.classList.contains('peek-bar')", timeout=3000)
        # 快捷鍵叫出時滑鼠還在遊戲中間：遲到的 mouseleave 和往上移的途中都不可收起工具列
        page.keyboard.press("Control+Shift+Backquote")
        page.wait_for_function("() => document.body.classList.contains('peek-bar')", timeout=3000)
        page.evaluate("() => document.querySelector('header').dispatchEvent(new MouseEvent('mouseleave'))")
        time.sleep(0.6)  # 自動收起會等 350 毫秒，要等過它才看得出有沒有收起
        if not panel_state(page)["peek"]:
            problems.append("快捷鍵叫出工具列後，遲到的 mouseleave 把它收起了")
            page.keyboard.press("Control+Shift+Backquote")
        page.mouse.move(2, 200)
        time.sleep(0.2)
        if not panel_state(page)["peek"]:
            problems.append("快捷鍵叫出工具列後，滑鼠還沒移到工具列就把它收起了")
            page.keyboard.press("Control+Shift+Backquote")
        # 滑鼠進過工具列之後，離開就照常收起
        page.hover("#record")
        page.mouse.move(2, 300)
        page.wait_for_function("() => !document.body.classList.contains('peek-bar')", timeout=3000)
        page.keyboard.press("Control+Shift+Backquote")
        page.wait_for_function("() => document.body.classList.contains('peek-bar')", timeout=3000)
        page.click("#record")
        s = panel_state(page)
        expect_checks(s, before_state, "離開錄影模式")
        expect_layout(s, before_state, "離開錄影模式")
        if s["recordLabel"] != "錄影模式":
            problems.append(f"離開錄影模式後按鈕文字不對：{s['recordLabel']}")
        if s["peek"] or s["headerFixed"]:
            problems.append("離開錄影模式後工具列還停在浮動狀態")
        if page.evaluate("() => document.getElementById('game').contentWindow.__panelStay") != "stay2":
            problems.append("切換開關或進出錄影模式時 iframe 被重新載入了")
        if not s["outerFocus"] or s["innerFocus"] != "glcanvas":
            problems.append(f"離開錄影模式後鍵盤焦點沒有回到遊戲畫面：outer={s['outerFocus']} inner={s['innerFocus']}")

        # 900px 以下的窄畫面沒有被改壞
        page.evaluate("(k) => localStorage.removeItem(k)", PANEL_KEY)
        reload_panels()
        page.set_viewport_size({"width": 800, "height": 600})
        time.sleep(0.3)
        s = panel_state(page)
        if s["scrollW"] > s["viewportW"]:
            problems.append(f"800px 窄畫面出現橫向捲動：{s['scrollW']} > {s['viewportW']}")
        if not (s["files"] and s["edit"] and s["issues"] and s["header"] and s["game"]):
            problems.append(f"800px 窄畫面預設區塊沒有正常顯示：{s}")
        if abs(s["gameW"] - s["viewportW"]) > 1:
            problems.append(f"800px 窄畫面遊戲寬度不對：{s['gameW']:.0f}")
    except Exception as e:
        problems.append(f"遊樂場開關／錄影模式檢查失敗：{e}")
    finally:
        if errors:
            problems.append("遊樂場開關／錄影模式出現網頁錯誤：" + "；".join(errors))
        context.close()


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    source = os.path.abspath(sys.argv[1])
    problems = []
    with tempfile.TemporaryDirectory(prefix="rpg_web_check_") as tmp:
        # 用暫存複本跑，更新測試會改裡面的 index.html 與 sw.js，不能動到原本的輸出資料夾。
        # 放在 /ai-rpg-engine/ 子路徑下，跟 GitHub Pages 的網址一樣，才測得到相對路徑與 scope。
        site = os.path.join(tmp, "ai-rpg-engine")
        shutil.copytree(source, site)
        srv = serve(tmp)
        origin = f"http://127.0.0.1:{srv.server_address[1]}"
        url = origin + "/ai-rpg-engine/index.html"
        with sync_playwright() as p:
            kw = {"args": ARGS, "headless": True}
            if os.environ.get("CHROMIUM"):
                kw["executable_path"] = os.environ["CHROMIUM"]
            browser = p.chromium.launch(**kw)
            # 小視窗：軟體繪圖也跑得到每秒 60 張，沒有上限時才量得出來
            context = browser.new_context(viewport={"width": 640, "height": 360})
            page = context.new_page()
            page.add_init_script(COUNT_FRAMES)
            errors = []
            page.on("pageerror", lambda e: errors.append(str(e)))
            page.goto(url)
            # 等遊戲開始畫（wasm 下載、字型快取）
            if not wait_drawn(page, 30, 60):
                problems.append("遊戲沒有開始畫（60 秒內畫不滿 30 張）")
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

            # ───── PWA：manifest 與圖示 ─────
            check_manifest(page, site, problems)

            # ───── PWA：service worker 啟用與快取內容 ─────
            sw_cache = None
            try:
                page.wait_for_function(
                    "window.isSecureContext && 'serviceWorker' in navigator && navigator.serviceWorker.controller !== null",
                    timeout=20000,
                )
            except Exception as e:
                problems.append(f"service worker 沒有接管頁面：{e}")
            try:
                sw = page.evaluate(
                    """async () => {
                      const reg = await navigator.serviceWorker.ready;
                      return {
                        active: !!reg.active,
                        scope: reg.scope,
                        controller: !!navigator.serviceWorker.controller,
                        caches: await caches.keys(),
                      };
                    }"""
                )
                expected_scope = origin + "/ai-rpg-engine/"
                if sw["scope"] != expected_scope:
                    problems.append(f"service worker 的 scope 是 {sw['scope']}，應該只到自己子路徑 {expected_scope}")
                names = [k for k in sw["caches"] if k.startswith("ai-rpg-engine-")]
                if not sw["active"] or not sw["controller"]:
                    problems.append("service worker 沒有啟用或沒有接管頁面")
                if len(names) != 1:
                    problems.append(f"專案快取應該只有 1 個，實際：{names}")
                elif sw["active"] and sw["controller"]:
                    sw_cache = names[0]
                    paths = cache_paths(page, sw_cache)
                    for need in CORE_FILES:
                        if not any(path.endswith("/" + need) for path in paths):
                            problems.append(f"service worker 快取缺少 {need}")
                    has_game = os.path.isfile(os.path.join(site, "game.json"))
                    cached_game = any(path.endswith("/game.json") for path in paths)
                    if has_game and not cached_game:
                        problems.append("有 game.json 但 service worker 沒有快取")
                    if not has_game and cached_game:
                        problems.append("沒有 game.json 卻快取了 game.json")
            except Exception as e:
                problems.append(f"讀取 service worker 狀態失敗：{e}")

            # 換成 ?fps=60 要能改
            page.goto(url + "?fps=60")
            time.sleep(2)
            if page.evaluate("window.rpgFps") != 60:
                problems.append("網址加 ?fps=60 沒有改到更新上限")

            # ───── PWA：記一個存檔見證資料，第一次載入後斷網重新整理仍能玩 ─────
            page.goto(url)
            try:
                page.wait_for_function("navigator.serviceWorker.controller !== null", timeout=20000)
            except Exception as e:
                problems.append(f"切回遊戲頁後 service worker 沒有接管：{e}")
            save_key = "ai-rpg-engine:web-check-save"
            page.evaluate("([k, v]) => localStorage.setItem(k, v)", [save_key, "keep-me"])
            context.set_offline(True)
            try:
                page.reload()
                if not wait_drawn(page, 30, 30):
                    problems.append("第一次載入後斷網重新整理，遊戲沒有開始畫")
                if page.evaluate("(k) => localStorage.getItem(k)", save_key) != "keep-me":
                    problems.append("斷網重新整理後存檔見證資料不見了")
            except Exception as e:
                problems.append(f"斷網重新整理失敗：{e}")
            finally:
                context.set_offline(False)

            # ───── PWA：部署新版後顯示提示，按下才重新載入，且是同一個版本 ─────
            index_path = os.path.join(site, "index.html")
            with open(index_path, encoding="utf-8") as f:
                html = f.read()
            marker = '<meta name="rpg-test-version" content="updated">'
            if "</head>" not in html or marker in html:
                problems.append("測試用 index.html 找不到 </head>，無法模擬新版")
            else:
                with open(index_path, "w", encoding="utf-8", newline="") as f:
                    f.write(html.replace("</head>", marker + "\n</head>", 1))
                # 別的網站存在同一個來源的快取不能被清掉。
                page.evaluate(
                    """async () => {
                      const cache = await caches.open("other-site-test");
                      await cache.put("/ai-rpg-engine/other-site-test.txt", new Response("keep"));
                    }"""
                )
                print("模擬新版：" + run_gen_web_sw(site))
                page.reload()
                if page.evaluate("() => !!document.querySelector('meta[name=\"rpg-test-version\"]')"):
                    problems.append("重新整理後直接變成新版，沒有先給舊版與更新提示")
                page.evaluate("() => { window.__stayOld = true; }")
                prompted = True
                try:
                    page.wait_for_selector("#rpg-update.show", state="visible", timeout=30000)
                except Exception as e:
                    prompted = False
                    problems.append(f"部署新版後重新整理沒有出現更新提示：{e}")
                if prompted:
                    banner_text = page.inner_text("#rpg-update")
                    if "存檔" not in banner_text:
                        problems.append("更新提示沒有提醒玩家先存檔再更新")
                    viewport_h = page.viewport_size["height"]
                    banner_box = page.locator("#rpg-update").bounding_box()
                    if banner_box and banner_box["y"] + banner_box["height"] > viewport_h / 2:
                        problems.append("更新提示在畫面下半部，會擋住對話框或觸控按鍵")
                    for selector, label in [("#rpg-update-later", "稍後"), ("#rpg-update-btn", "重新載入")]:
                        button = page.locator(selector)
                        if button.count() == 0:
                            problems.append(f"更新提示缺少「{label}」按鈕")
                            continue
                        box = button.bounding_box()
                        if not box or box["width"] < 44 or box["height"] < 44:
                            problems.append(f"更新提示的「{label}」按鈕太小，手機不好按：{box}")

                    time.sleep(1.5)
                    if page.evaluate("() => window.__stayOld") is not True:
                        problems.append("出現更新提示後、玩家按下前就自動重新載入了")
                    if page.evaluate("() => !!document.querySelector('meta[name=\"rpg-test-version\"]')"):
                        problems.append("玩家按下重新載入前就換到新版頁面了")

                    # 按「稍後」：收起、不換版、不重整，這次開啟期間不再出現。
                    if page.locator("#rpg-update-later").count() > 0:
                        try:
                            page.click("#rpg-update-later", timeout=5000)
                            page.wait_for_function(
                                "() => !document.getElementById('rpg-update').classList.contains('show')",
                                timeout=5000,
                            )
                        except Exception as e:
                            problems.append(f"按更新提示的「稍後」失敗：{e}")
                        time.sleep(1.0)
                        if page.evaluate("() => window.__stayOld") is not True:
                            problems.append("按下「稍後」後頁面自動重整了")
                        if page.evaluate("() => !!document.querySelector('meta[name=\"rpg-test-version\"]')"):
                            problems.append("按下「稍後」後仍換到了新版")
                        if page.evaluate("() => document.getElementById('rpg-update').classList.contains('show')"):
                            problems.append("按下「稍後」後更新提示沒有收起")

                        # 下次重開（重新整理）要再提示，且還是舊版直到玩家按重新載入。
                        page.reload()
                        if page.evaluate("() => !!document.querySelector('meta[name=\"rpg-test-version\"]')"):
                            problems.append("按「稍後」後重新整理直接變成新版，沒有再提示")
                        page.evaluate("() => { window.__stayOld = true; }")
                        try:
                            page.wait_for_selector("#rpg-update.show", state="visible", timeout=15000)
                        except Exception as e:
                            problems.append(f"按「稍後」後下次重開沒有再顯示更新提示：{e}")

                    try:
                        page.click("#rpg-update-btn")
                        page.wait_for_function(
                            "() => !!document.querySelector('meta[name=\"rpg-test-version\"]')",
                            timeout=30000,
                        )
                    except Exception as e:
                        problems.append(f"按下更新提示後沒有載入新版：{e}")
                    if wait_drawn(page, 30, 30):
                        pass
                    else:
                        problems.append("更新後遊戲沒有開始畫")
                    if page.evaluate("(k) => localStorage.getItem(k)", save_key) != "keep-me":
                        problems.append("更新後原有存檔見證資料不見了")
                    caches_now = page.evaluate("async () => await caches.keys()")
                    mine = [k for k in caches_now if k.startswith("ai-rpg-engine-")]
                    if len(mine) != 1 or (sw_cache and mine[0] == sw_cache):
                        problems.append(f"更新後專案快取沒有換成唯一的新版：{mine}（舊版 {sw_cache}）")
                    if "other-site-test" not in caches_now:
                        problems.append("更新時清掉了不是自己前綴的快取")

            # ───── PWA：persist() 被拒絕時照常遊玩、不跳錯誤 ─────
            fallback = browser.new_context(viewport={"width": 320, "height": 200})
            fpage = fallback.new_page()
            fpage.add_init_script(
                """(() => {
                  window.__persistCalls = 0;
                  try {
                    Object.defineProperty(navigator.storage, "persist", {
                      configurable: true,
                      value: () => { window.__persistCalls++; return Promise.reject(new Error("denied")); },
                    });
                  } catch (e) {}
                })();"""
            )
            ferrors = []
            fpage.on("pageerror", lambda e: ferrors.append(str(e)))
            fpage.goto(url, wait_until="domcontentloaded")
            try:
                fpage.wait_for_function("window.__persistCalls > 0", timeout=5000)
            except Exception:
                problems.append("index.html 沒有呼叫 navigator.storage.persist()")
            time.sleep(0.5)
            if ferrors:
                problems.append("persist() 被拒絕時出現網頁錯誤：" + "；".join(ferrors))
            fallback.close()

            # ───── PWA：遊樂場與重播頁不能新舊檔混用 ─────
            check_pages_same_version(browser, origin, source, tmp, problems)

            # ───── 遊樂場：區塊開關、錄影模式、設定保留 ─────
            check_playground_panels(browser, origin, problems)

            problems += [f"網頁錯誤：{e}" for e in errors]
            browser.close()
        srv.shutdown()
    if problems:
        print("\n".join("✗ " + p for p in problems))
        sys.exit(1)
    print("✓ 網頁版檢查通過（更新率、PWA manifest、離線、版本更新、存檔保留、遊樂場與重播頁同版、區塊開關與錄影模式）")


if __name__ == "__main__":
    main()
