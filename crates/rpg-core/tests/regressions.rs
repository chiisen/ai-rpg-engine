//! 回歸快照庫與黃金破關紀錄：每次 cargo test（CI 也會跑）都重播。

use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests")
}

#[test]
fn regression_snapshots_replay_cleanly() {
    let results = rpg_core::regress::run_regressions(&root().join("regressions"));
    assert!(
        !results.is_empty(),
        "tests/regressions 裡應該至少有一個快照"
    );
    let bad: Vec<_> = results.iter().filter(|r| !r.ok).collect();
    assert!(bad.is_empty(), "回歸快照失敗：{bad:#?}");
}

#[test]
fn golden_playthrough_matches() {
    let text = std::fs::read_to_string(root().join("golden/sample.json"))
        .expect("讀不到 tests/golden/sample.json");
    let g: rpg_core::regress::Golden = serde_json::from_str(&text).expect("黃金紀錄格式錯誤");
    let game = rpg_schema::compile(&rpg_schema::template_project(None));
    let diff = rpg_core::regress::check_golden(game, &g);
    assert!(
        diff.is_empty(),
        "黃金破關紀錄不一致（遊戲行為改變了；如果是刻意的，執行 rpg-player golden 重新產生）：\n{}",
        diff.join("\n")
    );
}
