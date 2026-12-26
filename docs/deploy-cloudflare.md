# 網頁版自動部署到 Cloudflare Pages

推到 main 且引擎、播放器、範例、素材或 `web/` 有改時，CI 的「網頁版編譯與部署」會把內建範例（引擎導覽）上傳到 Cloudflare Pages。沒設定下面兩個密鑰時只編譯、不部署，CI 照樣通過。

## 一次性設定

1. Cloudflare 後台 → 右上角頭像 → **My Profile** → **API Tokens** → **Create Token** → **Create Custom Token**。
   - 權限（Permissions）：`Account` ／ `Cloudflare Pages` ／ `Edit`。
   - 帳號範圍（Account Resources）：選你的帳號。
   - 建立後複製 Token（只會顯示一次）。
2. 帳號 ID（Account ID）：Cloudflare 後台 **Workers & Pages** 頁面右側，或任一網域的 Overview 頁面右下角。
3. GitHub repo → **Settings** → **Secrets and variables** → **Actions** → **New repository secret**，新增：
   - `CLOUDFLARE_API_TOKEN`：第 1 步的 Token
   - `CLOUDFLARE_ACCOUNT_ID`：第 2 步的帳號 ID
4. （選用）想改 Pages 專案名稱，在同一頁的 **Variables** 加 `CLOUDFLARE_PAGES_PROJECT`，預設是 `ai-rpg-engine`。

第一次部署會自動建立 Pages 專案，網址是 `https://ai-rpg-engine.pages.dev`（名稱被占用時 Cloudflare 會加後綴，以 Actions 紀錄最後一行為準）。想立刻部署可以到 Actions 頁面手動執行 CI（`workflow_dispatch`）。

## 自訂網域

Pages 專案 → **Custom domains** → **Set up a custom domain**，輸入例如 `rpg.example.com`，照畫面加 CNAME 即可。
