//! 結局指令與全滅遊戲結束（issue #58）。
use rpg_core::{Engine, Input, Mode};
use rpg_schema::model::{DefeatRule, Step};
use rpg_schema::{compile, template_project};

#[test]
fn ending_step_sets_flag() {
    let p = template_project(None);
    let mut e = Engine::new(compile(&p), 1);
    e.run_script(vec![Step::Ending {
        lines: vec!["完".into()],
    }]);
    assert_eq!(e.ending, Some(vec!["完".to_string()]));
}

fn lose(rule: DefeatRule) -> Engine {
    let mut p = template_project(None);
    p.config.on_defeat = rule;
    let mut e = Engine::new(compile(&p), 1);
    e.state.player.hp = 1;
    e.state.player.attack = 1;
    e.run_script(vec![Step::Battle {
        encounter: "enc_boss_demo".into(),
    }]);
    for _ in 0..2000 {
        if e.game_over || matches!(e.mode, Mode::Explore) {
            break;
        }
        e.press(Input::Confirm);
    }
    e
}

#[test]
fn game_over_rule_stops_instead_of_rescue() {
    let start = template_project(None).config.start.map;
    let e0 = Engine::new(compile(&template_project(None)), 1);
    let gold = e0.state.player.gold;
    let mut e = lose(DefeatRule::GameOver);
    assert!(e.game_over, "應該遊戲結束");
    assert!(matches!(e.mode, Mode::Explore));
    assert_eq!(e.state.player.gold, gold, "遊戲結束不扣錢");
    // 遊戲結束時引擎不收按鍵
    let before = (e.state.x, e.state.y);
    e.press(Input::Left);
    e.press(Input::Up);
    assert_eq!((e.state.x, e.state.y), before);
    // 試玩用的救回
    e.rescue();
    assert!(!e.game_over);
    assert_eq!(e.state.map, start);
    assert!(e.state.player.hp > 1);
}

#[test]
fn rescue_is_default() {
    let e = lose(DefeatRule::Rescue);
    assert!(!e.game_over);
    assert!(matches!(e.mode, Mode::Explore));
    assert!(e.state.player.hp > 1, "救回後補滿");
    assert!(!template_project(None).config.credits.is_empty());
}
