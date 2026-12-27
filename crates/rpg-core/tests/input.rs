//! 輸入名字與數字（issue #59）。

use rpg_core::{Engine, Input, Mode, NameKey};
use rpg_schema::model::Step;
use rpg_schema::{compile, template_project};

fn engine() -> Engine {
    Engine::new(compile(&template_project(None)), 1)
}

fn name_step(suggestions: &[&str]) -> Step {
    Step::InputName {
        who: "player".into(),
        max: Some(6),
        suggestions: suggestions.iter().map(|s| s.to_string()).collect(),
    }
}

#[test]
fn pick_suggestion_then_done() {
    let mut e = engine();
    e.run_script(vec![name_step(&["亞倫", "莉莉"])]);
    let Mode::NameInput(v) = &e.mode else {
        panic!()
    };
    assert_eq!(v.text, "勇者", "一開始是目前的名字");
    assert_eq!(v.keys()[v.cursor], NameKey::Done, "游標預設在確定");
    // 往上到建議名字那一列，選第二個
    for _ in 0..10 {
        let Mode::NameInput(v) = &e.mode else {
            panic!()
        };
        if v.cursor < 2 {
            break;
        }
        e.press(Input::Up);
    }
    let Mode::NameInput(v) = &e.mode else {
        panic!()
    };
    assert_eq!(v.cursor, 0, "往上到建議名字那一列");
    e.press(Input::Right);
    e.press(Input::Confirm);
    let Mode::NameInput(v) = &e.mode else {
        panic!()
    };
    assert_eq!(v.text, "莉莉");
    // 走到確定：從最後一個往左繞回去
    e.press(Input::Left);
    e.press(Input::Left);
    let Mode::NameInput(v) = &e.mode else {
        panic!()
    };
    let done = v.keys().len() - 1;
    let mut cur = v.cursor;
    while cur != done {
        e.press(Input::Left);
        let Mode::NameInput(v) = &e.mode else {
            panic!()
        };
        cur = v.cursor;
    }
    e.press(Input::Confirm);
    assert!(matches!(e.mode, Mode::Explore));
    assert_eq!(e.state.player.name, "莉莉");
    assert_eq!(e.format("{player}"), "莉莉");
}

#[test]
fn typing_limits_and_cancel_keeps_name() {
    let mut e = engine();
    e.run_script(vec![name_step(&[])]);
    for _ in 0..2 {
        e.name_input_backspace();
    }
    for c in "Arthur99".chars() {
        e.name_input_type(c);
    }
    let Mode::NameInput(v) = &e.mode else {
        panic!()
    };
    assert_eq!(v.text, "Arthur", "最多 6 個字");
    e.press(Input::Confirm); // 游標在確定
    assert_eq!(e.state.player.name, "Arthur");
    // 再開一次，取消到底：保持原名
    e.run_script(vec![name_step(&[])]);
    for _ in 0..20 {
        if !matches!(e.mode, Mode::NameInput(_)) {
            break;
        }
        e.press(Input::Cancel);
    }
    assert!(matches!(e.mode, Mode::Explore));
    assert_eq!(e.state.player.name, "Arthur");
}

#[test]
fn number_input_sets_variable() {
    let mut e = engine();
    e.run_script(vec![Step::InputNumber {
        var: "code".into(),
        digits: Some(3),
    }]);
    let Mode::NumberInput(v) = &e.mode else {
        panic!()
    };
    assert_eq!(v.digits, vec![0, 0, 0]);
    e.press(Input::Up); // 100 位：1
    e.press(Input::Right);
    e.press(Input::Down); // 10 位：9
    e.press(Input::Right);
    e.press(Input::Up);
    e.press(Input::Up); // 個位：2
    e.press(Input::Confirm);
    assert!(matches!(e.mode, Mode::Explore));
    assert_eq!(e.var("code"), 192);
    // 取消不改變數
    e.run_script(vec![Step::InputNumber {
        var: "code".into(),
        digits: Some(3),
    }]);
    e.press(Input::Up);
    e.press(Input::Cancel);
    assert_eq!(e.var("code"), 192);
}

#[test]
fn script_continues_after_input() {
    let mut e = engine();
    e.run_script(vec![
        name_step(&[]),
        Step::SetVar {
            var: "after".into(),
            op: Default::default(),
            value: 1,
        },
    ]);
    assert_eq!(e.var("after"), 0, "輸入時還沒執行下一步");
    e.press(Input::Confirm);
    assert_eq!(e.var("after"), 1, "輸入完繼續執行");
}
