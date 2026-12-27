//! 擴充腳本（issue #64）：外掛指令、外掛條件、錯誤與停不下來的保護。
use rpg_core::Engine;
use rpg_schema::model::{Condition, PluginCall, Step};
use rpg_schema::{compile, template_project, validate};
use serde_json::json;

fn args(v: serde_json::Value) -> serde_json::Map<String, serde_json::Value> {
    v.as_object().cloned().unwrap_or_default()
}

#[test]
fn template_plugin_gives_bonus_once() {
    let p = template_project(None);
    assert!(p.plugins.contains_key("guide"), "範例專案有 guide 外掛");
    let mut e = Engine::new(compile(&p), 1);
    let gold = e.state.player.gold;
    let when = Condition {
        plugin: Some(PluginCall {
            run: "guide.can_bonus".into(),
            args: Default::default(),
        }),
        ..Default::default()
    };
    assert!(e.check(&when));
    let bonus = Step::Plugin {
        run: "guide.bonus".into(),
        args: args(json!({"per_level": 7})),
    };
    e.run_script(vec![Step::If {
        when: when.clone(),
        then: vec![bonus.clone()],
        otherwise: vec![],
    }]);
    let lv = e.state.player.level as i64;
    assert_eq!(e.state.player.gold, gold + 7 * lv);
    assert!(!e.check(&when), "領過就不能再領");
    e.run_script(vec![Step::If {
        when,
        then: vec![bonus],
        otherwise: vec![],
    }]);
    assert_eq!(e.state.player.gold, gold + 7 * lv);
}

#[test]
fn script_errors_show_a_toast_and_do_not_crash() {
    let mut p = template_project(None);
    p.plugins.insert(
        "bad".into(),
        "fn boom(game, args) { 1 / 0 } fn loop_me(game, args) { [#{cmd: \"plugin\", run: \"bad.loop_me\"}] }".into(),
    );
    let mut e = Engine::new(compile(&p), 1);
    e.run_script(vec![Step::Plugin {
        run: "bad.boom".into(),
        args: Default::default(),
    }]);
    assert!(e.toasts.iter().any(|t| t.text.contains("外掛錯誤")));
    // 外掛一直呼叫自己：跑到上限就停
    e.run_script(vec![Step::Plugin {
        run: "bad.loop_me".into(),
        args: Default::default(),
    }]);
    let all: Vec<_> = e.toasts.iter().map(|t| t.text.clone()).collect();
    assert!(all.iter().any(|t| t.contains("太多次")), "{all:?}");
}

#[test]
fn validation_checks_plugin_calls() {
    let mut p = template_project(None);
    p.plugins
        .insert("broken".into(), "fn x(game, args) {".into());
    let r = validate(&p);
    assert!(
        r.errors.iter().any(|e| e.code == "plugin_error"),
        "{:?}",
        r.errors
    );

    let mut p = template_project(None);
    let d = p.dialogues.get_mut("dlg_elder_idle").unwrap();
    d.choices[0].actions.push(Step::Plugin {
        run: "guide.nope".into(),
        args: Default::default(),
    });
    d.choices[0].actions.push(Step::Plugin {
        run: "missing.fn".into(),
        args: Default::default(),
    });
    let r = validate(&p);
    let n = r
        .errors
        .iter()
        .filter(|e| e.code == "unknown_reference" && e.path.ends_with(".run"))
        .count();
    assert_eq!(n, 2, "{:?}", r.errors);
}
