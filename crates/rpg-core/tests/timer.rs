//! 計時器（issue #65）。

use rpg_core::{Engine, Mode};
use rpg_schema::model::{Step, TimerAction};
use rpg_schema::{compile, template_project};

fn engine() -> Engine {
    Engine::new(compile(&template_project(None)), 1)
}

fn start(seconds: f32) -> Step {
    Step::Timer {
        action: TimerAction::Start,
        seconds: Some(seconds),
        on_end: vec![Step::SetVar {
            var: "rang".into(),
            op: Default::default(),
            value: 1,
        }],
    }
}

#[test]
fn counts_down_and_runs_on_end() {
    let mut e = engine();
    e.run_script(vec![start(2.0)]);
    assert_eq!(e.timer_left(), Some(2.0));
    e.tick(1.5);
    assert!((e.timer_left().unwrap() - 0.5).abs() < 1e-4);
    assert_eq!(e.var("rang"), 0);
    e.tick(1.0);
    assert_eq!(e.timer_left(), None, "時間到就清掉");
    assert_eq!(e.var("rang"), 1, "執行 on_end");
}

#[test]
fn stop_cancels_without_on_end() {
    let mut e = engine();
    e.run_script(vec![start(2.0)]);
    e.run_script(vec![Step::Timer {
        action: TimerAction::Stop,
        seconds: None,
        on_end: vec![],
    }]);
    e.tick(5.0);
    assert_eq!(e.timer_left(), None);
    assert_eq!(e.var("rang"), 0);
}

#[test]
fn pauses_outside_explore_and_dialogue() {
    let mut e = engine();
    e.run_script(vec![start(2.0)]);
    e.press(rpg_core::Input::Cancel);
    assert!(!matches!(e.mode, Mode::Explore));
    e.tick(5.0);
    assert_eq!(e.timer_left(), Some(2.0), "選單中暫停");
}

#[test]
fn survives_save_and_load() {
    let mut e = engine();
    e.run_script(vec![start(30.0)]);
    e.tick(10.0);
    let json = e.state.to_json();
    let back = rpg_core::SaveState::from_json(&json).unwrap();
    let t = back.timer.unwrap();
    assert!((t.left - 20.0).abs() < 1e-3);
    assert_eq!(t.on_end.len(), 1);
}
