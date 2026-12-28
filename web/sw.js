// AI RPG Engine 網頁版的 service worker（原生 API，沒有用 Workbox）。
// 建置時 tools/gen_web_sw.py 會把下面的版本代號佔位符換成遊戲檔案內容的雜湊；
// 快取名稱帶專案前綴，清理舊快取時只刪自己前綴的，不碰 localStorage 或其他網站。
const PREFIX = "ai-rpg-engine-";
const CACHE = PREFIX + "__BUILD_VERSION__";
// 全部用相對路徑：網站放在子路徑（例如 GitHub Pages 的 /ai-rpg-engine/）也能用。
const SCOPE = new URL("./", self.location.href);
// 建置時填入輸出資料夾實際的網頁檔清單（沒有 game.json、replay.html 時不會列進來）。
const PRECACHE = __PRECACHE__;

function resolve(path) {
  return new URL(path, SCOPE).href;
}

self.addEventListener("install", function (event) {
  event.waitUntil((async function () {
    const cache = await caches.open(CACHE);
    for (const path of PRECACHE) {
      const url = resolve(path);
      // cache: "reload" 確保拿到伺服器上最新的檔案，不會把 HTTP 快取的舊檔放進來。
      const res = await fetch(new Request(url, { cache: "reload" }));
      if (!res.ok) throw new Error("預先快取失敗：" + path + "（HTTP " + res.status + "）");
      await cache.put(url, res);
    }
  })());
});

self.addEventListener("message", function (event) {
  if (event.data && event.data.type === "SKIP_WAITING") self.skipWaiting();
});

self.addEventListener("activate", function (event) {
  event.waitUntil((async function () {
    const keys = await caches.keys();
    await Promise.all(keys.map(function (key) {
      if (key.startsWith(PREFIX) && key !== CACHE) return caches.delete(key);
    }));
    await self.clients.claim();
  })());
});

self.addEventListener("fetch", function (event) {
  const req = event.request;
  if (req.method !== "GET") return;
  const url = new URL(req.url);
  // 只處理同來源、同子路徑的 GET；跨網域（包含連本機 127.0.0.1 的 rpg-mcp）與 WebSocket 不攔截。
  if (url.origin !== self.location.origin) return;
  if (url.protocol !== "http:" && url.protocol !== "https:") return;
  if (!url.pathname.startsWith(SCOPE.pathname)) return;
  if (req.headers.has("upgrade")) return;
  // 頁面導覽（含 iframe 的 index.html?embed=1）：有快取就用同一版快取，沒有才走網路。
  // 遊樂場、重播頁也一起用同一份版本快取，頁面與它載入的 JS、iframe 不會新舊混用。
  if (req.mode === "navigate") {
    const rel = url.pathname.slice(SCOPE.pathname.length) || "index.html";
    event.respondWith((async function () {
      const cache = await caches.open(CACHE);
      const cached = await cache.match(resolve(rel));
      if (cached) return cached;
      return fetch(req);
    })());
    return;
  }
  event.respondWith((async function () {
    const cache = await caches.open(CACHE);
    const cached = await cache.match(req, { ignoreSearch: true });
    if (cached) return cached;
    return fetch(req);
  })());
});
