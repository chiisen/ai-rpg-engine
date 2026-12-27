//! 共用事件（issue #46）。

use rpg_core::Engine;
use rpg_schema::model::{CommonEvent, Condition, Step, VarOp};
use rpg_schema::{compile, template_project, validate};

#[test]
fn call_runs_the_steps_and_reward_fires_on_third_win() {
    let p = template_project(None);
    let mut e = Engine::new(compile(&p), 1);
    let before = e.item_count("ether");
    for _ in 0..3 {
        e.run_script(vec![
            Step::SetVar {
                var: "practice_wins".into(),
                op: VarOp::Add,
                value: 1,
            },
            Step::Call {
                event: "practice_reward".into(),
            },
        ]);
    }
    assert_eq!(e.var("practice_wins"), 3);
    assert_eq!(e.item_count("ether"), before + 1, "第三場才送");
}

#[test]
fn auto_when_runs_on_map_enter() {
    let mut p = template_project(None);
    p.config.common_events.insert(
        "count_visits".into(),
        CommonEvent {
            steps: vec![Step::SetVar {
                var: "visits".into(),
                op: VarOp::Add,
                value: 1,
            }],
            auto_when: Some(Condition::default()),
        },
    );
    assert!(validate(&p).ok());
    let e = Engine::new(compile(&p), 1);
    assert_eq!(e.var("visits"), 1, "開新遊戲進到第一張地圖就執行");
}

#[test]
fn unknown_event_and_loops_are_rejected() {
    let mut p = template_project(None);
    p.config.common_events.insert(
        "a".into(),
        CommonEvent {
            steps: vec![Step::Call { event: "b".into() }],
            auto_when: None,
        },
    );
    p.config.common_events.insert(
        "b".into(),
        CommonEvent {
            steps: vec![Step::If {
                when: Condition::default(),
                then: vec![Step::Call { event: "a".into() }],
                otherwise: vec![],
            }],
            auto_when: None,
        },
    );
    let r = validate(&p);
    assert!(
        r.errors.iter().any(|i| i.code == "call_loop"),
        "{:?}",
        r.errors
    );
    let mut p = template_project(None);
    p.config.common_events.insert(
        "x".into(),
        CommonEvent {
            steps: vec![Step::Call {
                event: "nope".into(),
            }],
            auto_when: None,
        },
    );
    assert!(validate(&p)
        .errors
        .iter()
        .any(|i| i.code == "unknown_reference"));
    // 執行期也有保險：真的無限呼叫會停下來，不會當掉
    let mut p = template_project(None);
    p.config.common_events.insert(
        "loop".into(),
        CommonEvent {
            steps: vec![Step::Call {
                event: "loop".into(),
            }],
            auto_when: None,
        },
    );
    let mut e = Engine::new(compile(&p), 1);
    e.run_script(vec![Step::Call {
        event: "loop".into(),
    }]);
    assert!(e.toasts.iter().any(|t| t.text.contains("無限迴圈")));
}
