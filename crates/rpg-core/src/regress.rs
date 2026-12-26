//! 回歸測試：
//! - 回歸快照庫（`tests/regressions/*.json`）：修好的 bug 留下 F12 或亂按測試的快照，
//!   之後每次都重播，確認不會當機、沒有不變量違反，bug 不會回來。
//! - 黃金破關紀錄（`tests/golden/*.json`）：範例專案用固定種子的完整按鍵序列，
//!   重播後的最終狀態雜湊必須和紀錄一致，任何改變遊戲行為的修改都會被發現。

use serde::{Deserialize, Serialize};
use std::path::Path;

use crate::debug::{parse_input, replay, DebugReport};
use crate::sim::{simulate_full_traced, Goal, SimOptions};
use crate::{CompiledGame, Engine, SaveState};

/// 最終狀態的雜湊（不含遊玩時間，因為它跟著真實時間走）。
pub fn state_hash(st: &SaveState) -> String {
    let mut v = serde_json::to_value(st).unwrap_or_default();
    if let Some(o) = v.as_object_mut() {
        o.remove("play_seconds");
    }
    crate::savefile::checksum(&serde_json::to_string(&v).unwrap_or_default())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Golden {
    pub format: String,
    pub note: String,
    pub seed: u64,
    pub goal: String,
    pub inputs: Vec<String>,
    pub final_map: String,
    pub final_level: u32,
    pub final_gold: i64,
    pub state_hash: String,
}

/// 用自動試玩產生黃金破關紀錄。
pub fn make_golden(game: CompiledGame, seed: u64, goal: &str) -> Result<Golden, String> {
    let opts = SimOptions {
        seed,
        goal: Goal::parse(goal)?,
        ..SimOptions::default()
    };
    let (rep, mut e) = simulate_full_traced(game, &opts);
    let inputs = e.trace.take().unwrap_or_default();
    if !rep.goal_reached {
        return Err(format!("自動試玩沒有達成目標「{goal}」：{:?}", rep.stuck));
    }
    Ok(Golden {
        format: "rpg-golden".into(),
        note: "範例專案的固定破關路線。行為刻意改變時，用 rpg-player golden 重新產生".into(),
        seed,
        goal: goal.into(),
        inputs,
        final_map: e.state.map.clone(),
        final_level: e.state.player.level,
        final_gold: e.state.player.gold,
        state_hash: state_hash(&e.state),
    })
}

/// 重播黃金紀錄，回傳不一致的地方（空的代表一致）。
pub fn check_golden(game: CompiledGame, g: &Golden) -> Vec<String> {
    let mut e = Engine::new(game, g.seed);
    e.toasts.clear();
    let mut watcher = crate::invariants::Watcher::default();
    let mut out = Vec::new();
    for (i, name) in g.inputs.iter().enumerate() {
        if let Some(rest) = name.strip_prefix("use:") {
            let (id, battle) = rest.rsplit_once(':').unwrap_or((rest, "false"));
            e.use_item(id, battle == "true");
            continue;
        }
        let Some(input) = parse_input(name) else {
            return vec![format!("第 {} 個輸入「{name}」看不懂", i + 1)];
        };
        e.press(input);
        e.sounds.clear();
        for bad in watcher.after_press(&e) {
            out.push(format!(
                "第 {} 步不變量違反 {}：{}",
                i + 1,
                bad.code,
                bad.message
            ));
        }
    }
    let h = state_hash(&e.state);
    if h != g.state_hash {
        out.push(format!(
            "最終狀態和黃金紀錄不同：地圖 {}（紀錄 {}）、等級 {}（紀錄 {}）、金錢 {}（紀錄 {}）、雜湊 {h}（紀錄 {}）",
            e.state.map, g.final_map, e.state.player.level, g.final_level,
            e.state.player.gold, g.final_gold, g.state_hash
        ));
    }
    out
}

/// 一個回歸快照的結果。
#[derive(Debug, Clone, Serialize)]
pub struct RegressionResult {
    pub file: String,
    pub ok: bool,
    pub problems: Vec<String>,
}

/// 重播一個資料夾裡所有的快照（F12 的 debug_report 或亂按測試的 fuzz_report）。
/// 判斷標準：不當機、沒有不變量違反。最終狀態可以和快照不同（修 bug 本來就會改變結果）。
pub fn run_regressions(dir: &Path) -> Vec<RegressionResult> {
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|path| {
            let file = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            let problems = match std::fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|t| serde_json::from_str::<DebugReport>(&t).map_err(|e| e.to_string()))
            {
                Err(e) => vec![format!("讀不出快照：{e}")],
                Ok(r) => match replay(&r, None) {
                    Err(e) => vec![e],
                    Ok(res) => res.violations,
                },
            };
            RegressionResult {
                file,
                ok: problems.is_empty(),
                problems,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rpg_schema::{compile, template_project};

    #[test]
    fn golden_roundtrip() {
        let game = compile(&template_project(None));
        let g = make_golden(game.clone(), 1, "all_quests").unwrap();
        assert!(!g.inputs.is_empty());
        assert_eq!(check_golden(game.clone(), &g), Vec::<String>::new());
        let mut bad = g.clone();
        bad.inputs.truncate(bad.inputs.len() / 2);
        assert!(!check_golden(game, &bad).is_empty());
    }

    /// 產生範例回歸快照：cargo test -p rpg-core write_example_regression -- --ignored
    #[test]
    #[ignore]
    fn write_example_regression() {
        use crate::{debug::make_report, Input};
        let p = template_project(None);
        let mut e = Engine::new(compile(&p), 7);
        let keys = [
            Input::Up,
            Input::Right,
            Input::Confirm,
            Input::Down,
            Input::Left,
        ];
        let mut rng = crate::rng::Rng::new(7);
        for _ in 0..400 {
            e.press(keys[rng.range(keys.len())]);
        }
        let r = make_report(
            &e,
            rpg_schema::bundle(&p),
            vec![],
            env!("CARGO_PKG_VERSION"),
            0,
        );
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/regressions");
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(
            format!("{dir}/example_random_walk.json"),
            serde_json::to_string_pretty(&r).unwrap(),
        )
        .unwrap();
    }
}
