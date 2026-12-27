# Android 版評估（issue #63）

結論：做得到，但要改幾個地方，先不放進 Release；另外開 #83 追蹤。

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
