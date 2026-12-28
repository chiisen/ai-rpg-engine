# Android 改用 PWA，不打包 APK（2026-12-28 決定）

結論（2026-12-28，issue #63／#83）：Android 改用 PWA，不打包 APK。原本的 APK 評估保留在後面當參考。

## 原因

- 網頁版已有觸控、手把與存檔，一份程式各平台都能用，不需要另外維護 Android 版。

## 安裝方法

- 用 Android Chrome 開 https://chiisen.github.io/ai-rpg-engine/ ，從瀏覽器選單安裝應用程式或加到主畫面。
- 要等包含 PWA 的改動合併並部署後才能用；目前還沒有在 Android 實機確認過安裝與操作。

## 已知限制

- 清除瀏覽器資料會刪掉存檔（存檔放在 localStorage）。
- 引擎匯出的網頁版遊戲還沒有 PWA 功能。
- 遊樂場和重播頁不會跳更新提示，要關掉這個網站的所有分頁再打開才會換成新版。

## 什麼時候重新評估 APK

- 需要匯出 Android 安裝檔（APK），或 Android 實機效能不足時，再重新評估打包 APK。

---

以下保留原本的 APK 評估內容，不刪除，僅供參考。

## 可以直接沿用的

- macroquad 支援 Android（官方的 cargo-quad-apk，用 Docker 映像 `notfl3/cargo-apk` 打包 APK）。
- 觸控按鍵、直拿自動轉向（網頁版做過）、點擊移動都已經有，手機操作不用重做。
- 遊戲資料：APK 的 assets 資料夾放 `game.json`，macroquad 的 `load_file` 讀得到，和網頁版一樣。

## 要改的

1. **進入點**：`main.rs` 現在先解析命令列（verify、export、simulate……）再開視窗；Android 只要開遊戲，要用 `cfg(target_os = "android")` 直接進 `app::run`。
2. **存檔位置**：桌面版寫在專案或執行檔旁邊，Android 要寫到 App 自己的資料夾（`ANDROID_APP_DATA_DIR` 這類位置），否則沒有權限。設定檔、記錄檔、除錯快照同理。
3. **檔案監看**：notify（熱重載）在 Android 沒有用，要關掉。
4. **音效**：macroquad 在 Android 用 OpenSL ES，參數產生的 wav 可以播；ogg 音檔要實機確認。
5. **手把**：gilrs 在 Android 不支援，Android 的藍牙手把會送鍵盤或方向鍵事件，要另外對應。
6. **字型**：中文字型子集約 4 MB，APK 可以接受。

## CI

GitHub Actions 的 ubuntu 機器可以跑 Docker 打包 APK（約 10～15 分鐘），但沒辦法開模擬器確認畫面。可行的檢查是「能打包出 APK」，啟動要用實機或 Firebase Test Lab。
