//! 時間制戰鬥：依速度輪流行動（issue #53）。

use rpg_core::battle::Turn;
use rpg_core::{Engine, Input, Mode};
use rpg_schema::model::{BattleMode, Step};
use rpg_schema::{compile, template_project};

fn battle(agility: i64) -> Engine {
    let mut p = template_project(None);
    p.config.battle_mode = Some(BattleMode::Time);
    for e in p.enemies.values_mut() {
        e.agility = Some(agility);
    }
    let mut e = Engine::new(compile(&p), 3);
    e.run_script(vec![Step::Battle {
        encounter: "enc_forest_slime".into(),
    }]);
    e
}

#[test]
fn fast_enemy_acts_more_often() {
    let e = battle(30);
    let Mode::Battle(b) = &e.mode else { panic!() };
    assert!(b.time);
    let order = b.time_order(&e, 8);
    let foe = order.iter().filter(|t| matches!(t, Turn::Foe(_))).count();
    let me = order
        .iter()
        .filter(|t| matches!(t, Turn::Member(_)))
        .count();
    assert!(
        foe >= me * 2,
        "速度 30 對 10，怪物行動次數要多很多：{order:?}"
    );
}

#[test]
fn slow_enemy_waits() {
    let e = battle(4);
    let Mode::Battle(b) = &e.mode else { panic!() };
    let order = b.time_order(&e, 6);
    assert_eq!(order[0], Turn::Member(0), "主角比較快先動");
    assert!(
        order
            .iter()
            .filter(|t| matches!(t, Turn::Member(_)))
            .count()
            >= 4,
        "{order:?}"
    );
}

#[test]
fn time_battle_can_be_won_by_mashing_confirm() {
    let mut e = battle(10);
    for _ in 0..400 {
        if !matches!(e.mode, Mode::Battle(_)) {
            break;
        }
        e.press(Input::Confirm);
    }
    assert!(
        !matches!(e.mode, Mode::Battle(_)),
        "一直按確定（攻擊）就能打完"
    );
}
