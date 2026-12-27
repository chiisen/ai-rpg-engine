//! 除錯快照與重播。
//!
//! 引擎一直記著「最近一次平靜時刻」（走路畫面、沒有待執行指令）的完整狀態與亂數狀態，
//! 以及之後的每個輸入。按 F12 時把這些連同專案資料寫成一個檔案；在別台電腦載入起點、
//! 重播輸入，就能得到一模一樣的遊戲狀態。

use serde::{Deserialize, Serialize};

use crate::{Engine, Input, Mode, SaveState};

/// 累積到這麼多個輸入、而且回到平靜時刻，就把起點往後移。
pub const KEEP_INPUTS: usize = 200;
/// 一直沒有平靜時刻時最多記這麼多個輸入，超過就無法重播。
pub const MAX_INPUTS: usize = 5000;
pub const REPORT_VERSION: u32 = 1;

#[derive(Debug, Clone, Default)]
pub struct Recorder {
    pub base: Option<SaveState>,
    pub base_rng: u64,
    pub inputs: Vec<Input>,
    pub overflow: bool,
}

impl Recorder {
    pub fn reset(&mut self, state: &SaveState, rng: u64) {
        self.base = Some(state.clone());
        self.base_rng = rng;
        self.inputs.clear();
        self.overflow = false;
    }
    pub fn push(&mut self, input: Input) {
        if self.inputs.len() >= MAX_INPUTS {
            self.overflow = true;
            self.inputs.remove(0);
        }
        self.inputs.push(input);
    }
}

pub fn input_name(i: Input) -> &'static str {
    match i {
        Input::Up => "up",
        Input::Down => "down",
        Input::Left => "left",
        Input::Right => "right",
        Input::Confirm => "confirm",
        Input::Cancel => "cancel",
    }
}

pub fn parse_input(s: &str) -> Option<Input> {
    Some(match s {
        "up" => Input::Up,
        "down" => Input::Down,
        "left" => Input::Left,
        "right" => Input::Right,
        "confirm" => Input::Confirm,
        "cancel" => Input::Cancel,
        _ => return None,
    })
}

pub fn mode_name(m: &Mode) -> &'static str {
    match m {
        Mode::Explore => "explore",
        Mode::Dialogue(_) => "dialogue",
        Mode::Battle(_) => "battle",
        Mode::Menu(_) => "menu",
        Mode::Message(_) => "message",
        Mode::Shop(_) => "shop",
        Mode::NameInput(_) => "name_input",
        Mode::NumberInput(_) => "number_input",
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DebugReport {
    pub report_version: u32,
    pub engine_version: String,
    /// 產生時間（Unix 秒）。
    pub created_unix: u64,
    pub title: String,
    /// 當下的專案資料（rpg_schema::bundle 的格式，不含圖片）。
    pub project_bundle: String,
    /// 重播起點。
    pub base_state: SaveState,
    pub base_rng: u64,
    /// 起點之後的輸入。
    pub inputs: Vec<String>,
    /// false 代表輸入太多被截掉，無法完整重播，只能看當下狀態。
    pub replayable: bool,
    /// 按 F12 當下的狀態。
    pub current_state: SaveState,
    pub current_rng: u64,
    pub mode: String,
    /// 目前畫面（對話、戰鬥、商店…）在記憶體裡的完整內容。
    pub mode_detail: String,
    pub toasts: Vec<String>,
    /// 記錄檔最後幾行。
    pub log_tail: Vec<String>,
    /// 存快照當下的不變量違反（空的代表狀態正常）。
    #[serde(default)]
    pub violations: Vec<crate::invariants::Violation>,
    /// 播放器的效能統計（最近 600 幀）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub perf: Option<serde_json::Value>,
}

pub fn make_report(
    e: &Engine,
    project_bundle: String,
    log_tail: Vec<String>,
    engine_version: &str,
    created_unix: u64,
) -> DebugReport {
    let r = &e.recorder;
    DebugReport {
        report_version: REPORT_VERSION,
        engine_version: engine_version.to_string(),
        created_unix,
        title: e.game.project.config.title.clone(),
        project_bundle,
        base_state: r.base.clone().unwrap_or_else(|| e.state.clone()),
        base_rng: r.base_rng,
        inputs: r
            .inputs
            .iter()
            .map(|i| input_name(*i).to_string())
            .collect(),
        replayable: r.base.is_some() && !r.overflow,
        current_state: e.state.clone(),
        current_rng: e.rng_state(),
        mode: mode_name(&e.mode).to_string(),
        mode_detail: format!("{:#?}", e.mode),
        toasts: e.toasts.iter().map(|t| t.text.clone()).collect(),
        log_tail,
        violations: crate::invariants::check(e),
        perf: None,
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ReplayStep {
    pub n: usize,
    pub input: String,
    pub mode: &'static str,
    pub map: String,
    pub x: i32,
    pub y: i32,
    pub hp: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReplayResult {
    pub replayed: usize,
    /// 重播結果和快照當下完全一致。
    pub matches: bool,
    /// 不一致的欄位。
    pub differences: Vec<String>,
    pub steps: Vec<ReplayStep>,
    pub final_mode: &'static str,
    pub final_mode_detail: String,
    pub final_state: SaveState,
    /// 重播過程中的不變量違反（第幾步、代碼、說明）；正常應該是空的。
    #[serde(default)]
    pub violations: Vec<String>,
}

/// 載入起點、重播輸入。`stop_at` 給了就只重播前幾個輸入（逐步檢查用）。
pub fn replay(r: &DebugReport, stop_at: Option<usize>) -> Result<ReplayResult, String> {
    if !r.replayable {
        return Err(
            "這份快照的輸入太多被截掉了，無法重播；只能看 current_state 與 mode_detail".into(),
        );
    }
    let project = rpg_schema::unbundle(&r.project_bundle).map_err(|errs| {
        format!(
            "快照裡的專案資料讀不出來：{}",
            errs.iter()
                .map(|e| e.message.clone())
                .collect::<Vec<_>>()
                .join("；")
        )
    })?;
    let mut e = Engine::from_save(rpg_schema::compile(&project), r.base_state.clone(), 0);
    e.set_rng_state(r.base_rng);
    let n = stop_at.unwrap_or(r.inputs.len()).min(r.inputs.len());
    let mut steps = Vec::with_capacity(n);
    let mut watcher = crate::invariants::Watcher::default();
    let mut violations = Vec::new();
    for (i, name) in r.inputs.iter().take(n).enumerate() {
        let input =
            parse_input(name).ok_or_else(|| format!("第 {} 個輸入「{name}」看不懂", i + 1))?;
        let prev_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| e.press(input)));
        std::panic::set_hook(prev_hook);
        if let Err(p) = res {
            let msg = p
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_default();
            return Err(format!("重播到第 {} 步（{name}）時程式當機：{msg}", i + 1));
        }
        for bad in watcher.after_press(&e) {
            if violations.len() < 50 {
                violations.push(format!("第 {} 步 {}：{}", i + 1, bad.code, bad.message));
            }
        }
        steps.push(ReplayStep {
            n: i + 1,
            input: name.clone(),
            mode: mode_name(&e.mode),
            map: e.state.map.clone(),
            x: e.state.x,
            y: e.state.y,
            hp: e.state.player.hp,
        });
    }
    let mut differences = Vec::new();
    if n == r.inputs.len() {
        let mut a = serde_json::to_value(&e.state).unwrap_or_default();
        let mut b = serde_json::to_value(&r.current_state).unwrap_or_default();
        // 遊玩時間跟著真實時間走，重播不會一樣
        for v in [&mut a, &mut b] {
            if let Some(o) = v.as_object_mut() {
                o.remove("play_seconds");
            }
        }
        if let (Some(a), Some(b)) = (a.as_object(), b.as_object()) {
            for (k, va) in a {
                if b.get(k) != Some(va) {
                    differences.push(format!(
                        "{k}：重播 {va}，快照 {}",
                        b.get(k).cloned().unwrap_or_default()
                    ));
                }
            }
        }
        if mode_name(&e.mode) != r.mode {
            differences.push(format!(
                "mode：重播 {}，快照 {}",
                mode_name(&e.mode),
                r.mode
            ));
        }
        if e.rng_state() != r.current_rng {
            differences.push("亂數狀態不同".into());
        }
    }
    Ok(ReplayResult {
        replayed: n,
        matches: n == r.inputs.len() && differences.is_empty(),
        differences,
        steps,
        final_mode: mode_name(&e.mode),
        final_mode_detail: format!("{:#?}", e.mode),
        final_state: e.state,
        violations,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rpg_schema::{bundle, compile, template_project};

    fn play(e: &mut Engine, keys: &[Input]) {
        for k in keys {
            e.press(*k);
        }
    }

    #[test]
    fn replay_reproduces_state() {
        let p = template_project(None);
        let mut e = Engine::new(compile(&p), 7);
        use Input::*;
        // 走去跟村長說話、在村子裡亂走
        let mut keys = vec![
            Left, Left, Up, Up, Up, Up, Confirm, Confirm, Confirm, Confirm, Confirm,
        ];
        for _ in 0..60 {
            keys.extend([Right, Down, Left, Up]);
        }
        keys.extend([Cancel, Down, Down]);
        play(&mut e, &keys);
        let r = make_report(&e, bundle(&p), vec!["測試".into()], "test", 0);
        assert!(r.replayable);
        assert!(r.inputs.len() < keys.len(), "起點應該往後移過");
        let text = serde_json::to_string(&r).unwrap();
        let back: DebugReport = serde_json::from_str(&text).unwrap();
        let res = replay(&back, None).unwrap();
        assert!(res.matches, "{:?}", res.differences);
        assert_eq!(res.replayed, back.inputs.len());
    }

    #[test]
    fn replay_into_a_battle() {
        let mut p = template_project(None);
        p.config.start.map = "forest_01".into();
        p.config.start.spawn = "from_village".into();
        let mut e = Engine::new(compile(&p), 3);
        let mut n = 0;
        while !matches!(e.mode, Mode::Battle(_)) && n < 400 {
            e.press(if n % 2 == 0 { Input::Up } else { Input::Down });
            n += 1;
        }
        assert!(matches!(e.mode, Mode::Battle(_)), "應該遇到怪");
        play(&mut e, &[Input::Confirm, Input::Confirm, Input::Confirm]);
        let r = make_report(&e, bundle(&p), vec![], "test", 0);
        assert_eq!(r.mode, "battle");
        assert!(r.mode_detail.contains("enemy"));
        let res = replay(&r, None).unwrap();
        assert!(res.matches, "{:?}", res.differences);
        let half = replay(&r, Some(1)).unwrap();
        assert_eq!(half.replayed, 1);
        assert!(!half.matches);
    }
}
