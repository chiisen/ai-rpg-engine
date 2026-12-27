//! 數值變數與更多條件（issue #45）。

use rpg_core::Engine;
use rpg_schema::i18n::Translator;
use rpg_schema::model::{Condition, Step, VarOp};
use rpg_schema::{compile, template_project};

fn engine() -> Engine {
    Engine::new(compile(&template_project(None)), 1)
}

fn set(var: &str, op: VarOp, value: i64) -> Step {
    Step::SetVar {
        var: var.into(),
        op,
        value,
    }
}

#[test]
fn set_add_sub_and_compare() {
    let mut e = engine();
    assert_eq!(e.var("coins"), 0, "沒設定過是 0");
    e.run_script(vec![
        set("coins", VarOp::Set, 5),
        set("coins", VarOp::Add, 3),
        set("coins", VarOp::Sub, 1),
    ]);
    assert_eq!(e.var("coins"), 7);
    let c = |at_least: Option<i64>, below: Option<i64>, equals: Option<i64>| Condition {
        var: Some("coins".into()),
        at_least,
        below,
        equals,
        ..Default::default()
    };
    assert!(e.check(&c(Some(7), None, None)));
    assert!(!e.check(&c(Some(8), None, None)));
    assert!(e.check(&c(None, Some(8), None)));
    assert!(!e.check(&c(None, Some(7), None)));
    assert!(e.check(&c(None, None, Some(7))));
    assert!(e.check(&c(Some(1), Some(10), None)), "可以同時寫範圍");
    // 旗標也能當變數讀
    e.run_script(vec![Step::SetFlag {
        flag: "met".into(),
        value: Default::default(),
    }]);
    assert_eq!(e.var("met"), 1);
    // 存檔讀檔保留
    let back = rpg_core::SaveState::from_json(&e.state.to_json()).unwrap();
    assert_eq!(back.flags.get("coins").map(|v| v.truthy()), Some(true));
}

#[test]
fn gold_level_and_text() {
    let mut e = engine();
    e.state.player.gold = 50;
    let gold = |g| Condition {
        gold: Some(g),
        ..Default::default()
    };
    assert!(e.check(&gold(50)));
    assert!(!e.check(&gold(51)));
    let level = |l| Condition {
        level: Some(l),
        ..Default::default()
    };
    assert!(e.check(&level(1)));
    assert!(!e.check(&level(2)));
    e.run_script(vec![set("wins", VarOp::Set, 3)]);
    assert_eq!(
        e.format("贏了 {var:wins} 場，{var:none} 次"),
        "贏了 3 場，0 次"
    );
    // 翻譯保留變數空位
    let t = Translator::new(Some(&e.game.project), "en");
    let line = e.format("你已經在這裡打贏 {var:practice_wins} 場了。");
    assert!(t.t(&line).starts_with("You've won 0"), "{}", t.t(&line));
}

#[test]
fn random_branch_takes_both_paths() {
    let mut hits = 0;
    for seed in 0..40 {
        let mut e = Engine::new(compile(&template_project(None)), seed);
        e.run_script(vec![Step::Random {
            chance: 0.5,
            then: vec![set("r", VarOp::Set, 1)],
            otherwise: vec![set("r", VarOp::Set, 2)],
        }]);
        assert!(matches!(e.var("r"), 1 | 2));
        hits += (e.var("r") == 1) as u32;
    }
    assert!((5..35).contains(&hits), "兩邊都會走到：{hits}/40");
}

#[test]
fn validation_catches_bad_shapes() {
    use rpg_schema::validate;
    let mut p = template_project(None);
    let d = p.dialogues.get_mut("dlg_captain").unwrap();
    d.choices[0].actions.push(Step::If {
        when: Condition {
            at_least: Some(1),
            ..Default::default()
        },
        then: vec![],
        otherwise: vec![],
    });
    let r = validate(&p);
    assert!(
        r.errors.iter().any(|i| i.code == "condition_shape"),
        "{:?}",
        r.errors
    );
}
