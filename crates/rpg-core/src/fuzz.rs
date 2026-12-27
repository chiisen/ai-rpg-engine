//! 亂按測試：隨機輸入大量按鍵，抓當機與不變量違反；找到後自動縮小成最短的重現步驟。

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::{Duration, Instant};

use serde::Serialize;

use rpg_schema::CompiledGame;

use crate::debug::{input_name, mode_name, DebugReport, REPORT_VERSION};
use crate::invariants::Watcher;
use crate::{Engine, Input, Rng};

#[derive(Debug, Clone, Serialize)]
pub struct Finding {
    /// panic（當機）或不變量代碼。
    pub code: String,
    pub message: String,
    pub seed: u64,
    /// 原本第幾步出問題。
    pub found_at: usize,
    /// 縮小後的步數。
    pub minimized_steps: usize,
    #[serde(skip)]
    pub inputs: Vec<Input>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FuzzSummary {
    pub runs: u32,
    pub presses: u64,
    pub seconds: f64,
    pub findings: Vec<Finding>,
}

pub struct FuzzOptions {
    pub seeds: u32,
    pub first_seed: u64,
    pub steps: usize,
    /// 時間上限（秒），到了就停。
    pub seconds: Option<f64>,
}

impl Default for FuzzOptions {
    fn default() -> Self {
        Self {
            seeds: 20,
            first_seed: 1,
            steps: 5000,
            seconds: None,
        }
    }
}

/// 檢查器：回傳 Some((代碼, 說明)) 代表出問題。預設是不變量檢查。
pub type Checker<'a> = dyn FnMut(&Engine) -> Option<(String, String)> + 'a;

fn random_input(r: &mut Rng) -> Input {
    match r.range(20) {
        0..=3 => Input::Up,
        4..=7 => Input::Down,
        8..=10 => Input::Left,
        11..=13 => Input::Right,
        14..=17 => Input::Confirm,
        _ => Input::Cancel,
    }
}

/// 從新遊戲開始按 `inputs`，回傳第一個問題（第幾步、代碼、說明）。
fn run(
    game: &CompiledGame,
    seed: u64,
    inputs: &[Input],
    check: &mut Checker,
) -> Option<(usize, String, String)> {
    let mut e = Engine::new(game.clone(), seed);
    let mut w = Watcher::default();
    for (i, inp) in inputs.iter().enumerate() {
        if let Err(p) = catch_unwind(AssertUnwindSafe(|| e.press(*inp))) {
            let msg = p
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_else(|| "未知原因".into());
            return Some((i + 1, "panic".into(), format!("程式當機：{msg}")));
        }
        e.sounds.clear();
        e.toasts.clear();
        if e.game_over {
            e.rescue();
        }
        if let Some(bad) = w.after_press(&e).into_iter().next() {
            return Some((i + 1, bad.code.to_string(), bad.message));
        }
        if let Some((c, m)) = check(&e) {
            return Some((i + 1, c, m));
        }
    }
    None
}

/// Delta debugging：在問題代碼不變的前提下，盡量刪掉輸入。
fn shrink(
    game: &CompiledGame,
    seed: u64,
    inputs: Vec<Input>,
    code: &str,
    check: &mut Checker,
) -> Vec<Input> {
    let mut cur = inputs;
    let same = |v: &[Input], check: &mut Checker| {
        run(game, seed, v, check).is_some_and(|(_, c, _)| c == code)
    };
    let mut n = 2usize;
    let deadline = Instant::now() + Duration::from_secs(20);
    while cur.len() >= 2 && Instant::now() < deadline {
        let chunk = cur.len().div_ceil(n);
        let mut removed = false;
        let mut start = 0;
        while start < cur.len() {
            let end = (start + chunk).min(cur.len());
            let mut cand = cur[..start].to_vec();
            cand.extend_from_slice(&cur[end..]);
            if !cand.is_empty() && same(&cand, check) {
                cur = cand;
                removed = true;
                n = (n - 1).max(2);
                break;
            }
            start = end;
        }
        if !removed {
            if chunk <= 1 {
                break;
            }
            n = (n * 2).min(cur.len());
        }
    }
    // 截到出問題的那一步
    if let Some((at, _, _)) = run(game, seed, &cur, check) {
        cur.truncate(at);
    }
    cur
}

/// 用不變量檢查亂按。
pub fn fuzz(game: &CompiledGame, opts: &FuzzOptions) -> FuzzSummary {
    fuzz_with(game, opts, &mut |_| None)
}

/// 亂按，另外加上自訂檢查。
pub fn fuzz_with(game: &CompiledGame, opts: &FuzzOptions, check: &mut Checker) -> FuzzSummary {
    let started = Instant::now();
    // 縮小時會重跑很多次，不要讓每次當機都把訊息印滿畫面
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let mut findings: Vec<Finding> = Vec::new();
    let (mut runs, mut presses) = (0u32, 0u64);
    for k in 0..opts.seeds {
        if opts
            .seconds
            .is_some_and(|s| started.elapsed().as_secs_f64() > s)
        {
            break;
        }
        let seed = opts.first_seed + k as u64;
        let mut r = Rng::new(seed.wrapping_mul(7919));
        let inputs: Vec<Input> = (0..opts.steps).map(|_| random_input(&mut r)).collect();
        runs += 1;
        match run(game, seed, &inputs, check) {
            None => presses += inputs.len() as u64,
            Some((at, code, message)) => {
                presses += at as u64;
                if findings.iter().any(|f| f.code == code) {
                    continue;
                }
                let small = shrink(game, seed, inputs[..at].to_vec(), &code, check);
                findings.push(Finding {
                    code,
                    message,
                    seed,
                    found_at: at,
                    minimized_steps: small.len(),
                    inputs: small,
                });
            }
        }
    }
    std::panic::set_hook(prev_hook);
    FuzzSummary {
        runs,
        presses,
        seconds: started.elapsed().as_secs_f64(),
        findings,
    }
}

/// 把發現的問題轉成 F12 格式的快照，可以用 replay 重現。
pub fn finding_report(
    game: &CompiledGame,
    bundle: String,
    f: &Finding,
    version: &str,
) -> DebugReport {
    let start = Engine::new(game.clone(), f.seed);
    let base_state = start.state.clone();
    let base_rng = start.rng_state();
    let mut e = Engine::new(game.clone(), f.seed);
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    // 停在出問題前一步（當機的話那一步本身會當）
    for inp in &f.inputs[..f
        .inputs
        .len()
        .saturating_sub(usize::from(f.code == "panic"))]
    {
        let _ = catch_unwind(AssertUnwindSafe(|| e.press(*inp)));
        if e.game_over {
            e.rescue();
        }
    }
    std::panic::set_hook(prev_hook);
    DebugReport {
        report_version: REPORT_VERSION,
        engine_version: version.to_string(),
        created_unix: 0,
        title: game.project.config.title.clone(),
        project_bundle: bundle,
        base_state,
        base_rng,
        inputs: f
            .inputs
            .iter()
            .map(|i| input_name(*i).to_string())
            .collect(),
        replayable: true,
        current_state: e.state.clone(),
        current_rng: e.rng_state(),
        mode: mode_name(&e.mode).to_string(),
        mode_detail: format!("{:#?}", e.mode),
        toasts: Vec::new(),
        log_tail: vec![format!(
            "亂按測試發現：{}：{}（種子 {}，原本第 {} 步，縮小成 {} 步）",
            f.code, f.message, f.seed, f.found_at, f.minimized_steps
        )],
        violations: crate::invariants::check(&e),
        perf: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rpg_schema::{compile, template_project};

    #[test]
    fn template_survives_fuzzing() {
        let g = compile(&template_project(None));
        let s = fuzz(
            &g,
            &FuzzOptions {
                seeds: 5,
                steps: 3000,
                ..Default::default()
            },
        );
        assert!(s.findings.is_empty(), "{:?}", s.findings);
        assert!(s.presses >= 15000);
    }

    #[test]
    fn finds_and_shrinks_a_planted_bug() {
        // 假裝「拿到鐵劍」是 bug，看亂按能不能找到並縮短步驟
        let g = compile(&template_project(None));
        let mut planted = |e: &Engine| {
            e.state
                .inventory
                .contains_key("sword_iron")
                .then(|| ("planted".to_string(), "拿到了鐵劍".to_string()))
        };
        let s = fuzz_with(
            &g,
            &FuzzOptions {
                seeds: 30,
                steps: 4000,
                ..Default::default()
            },
            &mut planted,
        );
        let f = s.findings.first().expect("應該找得到");
        assert_eq!(f.code, "planted");
        assert!(
            f.minimized_steps < f.found_at,
            "{} → {}",
            f.found_at,
            f.minimized_steps
        );
        assert!(
            f.minimized_steps <= 40,
            "縮小後還有 {} 步",
            f.minimized_steps
        );
        // 縮小後的步驟真的能重現
        assert!(run(&g, f.seed, &f.inputs, &mut planted).is_some());
    }
}
