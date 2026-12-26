# 回歸快照庫

這裡的每個 `.json` 都是一份除錯快照（遊戲中按 F12 產生的 `debug_report_*.json`，或亂按測試發現問題時產生的 `fuzz_report_*.json`）。

- 修好一個 bug 之後，把重現它的快照放進來，檔名寫清楚是什麼問題，例如 `hp_negative_after_poison.json`。
- `cargo test` 與 CI 每次都會重播全部快照：**不能當機、不能有不變量違反**。最終狀態可以和快照不同（修 bug 本來就會改變結果）。
- 手動執行：`rpg-player regress tests/regressions`（也會順便檢查 `tests/golden/sample.json`）。
- `example_random_walk.json` 是範例（亂走 400 步），用 `cargo test -p rpg-core write_example_regression -- --ignored` 產生。

`tests/golden/sample.json` 是範例專案用固定種子的完整破關按鍵序列，重播後的最終狀態雜湊必須一致；遊戲行為刻意改變時，用 `rpg-player golden` 重新產生並一起 commit。
