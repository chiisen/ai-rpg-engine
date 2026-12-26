//! 一次對多隻怪（issue #38）。

use rpg_core::{Battle, BattlePhase, Engine, Input, Mode};
use rpg_schema::model::QuestState;
use rpg_schema::{compile, template_project};

fn engine() -> Engine {
    let mut e = Engine::new(compile(&template_project(None)), 3);
    e.state.player.max_hp = 999;
    e.state.player.hp = 999;
    e.state.player.attack = 200;
    e
}

/// 史萊姆兩隻加食人花。
fn fight(e: &mut Engine) {
    let p = &e.game.project;
    let enc = p.encounters["enc_forest_slimes"].clone();
    let slime = p.enemies["slime_green"].clone();
    let stump = p.enemies["stump"].clone();
    e.mode = Mode::Battle(Box::new(Battle::new(
        "enc_forest_slimes",
        &enc,
        &[slime.clone(), stump, slime],
    )));
}

fn battle(e: &Engine) -> &Battle {
    match &e.mode {
        Mode::Battle(b) => b,
        _ => panic!("不在戰鬥中：{:?}", e.mode),
    }
}

fn until_command(e: &mut Engine) {
    for _ in 0..80 {
        match &e.mode {
            Mode::Battle(b) if b.phase == BattlePhase::Command => return,
            Mode::Battle(_) => e.press(Input::Confirm),
            _ => return,
        }
    }
}

#[test]
fn same_enemies_get_letters() {
    let mut e = engine();
    fight(&mut e);
    let names: Vec<&str> = battle(&e).enemies.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["綠史萊姆A", "食人花", "綠史萊姆B"]);
}

#[test]
fn attack_asks_for_target_and_hits_it() {
    let mut e = engine();
    fight(&mut e);
    until_command(&mut e);
    e.press(Input::Confirm); // 攻擊
    assert_eq!(battle(&e).phase, BattlePhase::Target);
    // 游標移到最後一隻（史萊姆B）
    e.press(Input::Left);
    let t = battle(&e).target().unwrap();
    assert_eq!(t, 2);
    e.press(Input::Confirm);
    let b = battle(&e);
    assert_eq!(b.enemies[2].hp, 0, "攻擊力 200 一下打倒");
    assert!(b.enemies[0].hp > 0 && b.enemies[1].hp > 0);
}

#[test]
fn cancel_target_goes_back_to_commands() {
    let mut e = engine();
    fight(&mut e);
    until_command(&mut e);
    e.press(Input::Confirm);
    e.press(Input::Cancel);
    assert_eq!(battle(&e).phase, BattlePhase::Command);
}

#[test]
fn win_after_all_enemies_fall_and_quest_counts_each() {
    let mut e = engine();
    e.state.quests.insert(
        "q_slime".into(),
        rpg_core::QuestProgress {
            state: QuestState::Active,
            counters: Default::default(),
        },
    );
    fight(&mut e);
    let gold0 = e.state.player.gold;
    for _ in 0..200 {
        match &e.mode {
            Mode::Battle(b) if matches!(b.phase, BattlePhase::Command | BattlePhase::Target) => {
                e.press(Input::Confirm)
            }
            Mode::Battle(_) => e.press(Input::Confirm),
            _ => break,
        }
    }
    assert!(matches!(e.mode, Mode::Explore), "應該打贏了：{:?}", e.mode);
    let p = &e.game.project;
    let gold = 2 * p.enemies["slime_green"].gold + p.enemies["stump"].gold;
    assert_eq!(e.state.player.gold - gold0, gold, "金幣是三隻加起來");
    assert_eq!(
        e.state.quests["q_slime"].counters["slime_green"], 2,
        "兩隻史萊姆都算"
    );
}

#[test]
fn every_foe_attacks_each_round() {
    let mut e = engine();
    e.state.player.attack = 1;
    e.state.player.defense = 0;
    fight(&mut e);
    until_command(&mut e);
    // 防禦，看三隻怪各出手一次
    for _ in 0..3 {
        e.press(Input::Down);
    }
    e.press(Input::Confirm);
    e.press(Input::Confirm);
    let said: Vec<String> = battle(&e).messages.iter().cloned().collect();
    let acted = ["綠史萊姆A", "食人花", "綠史萊姆B"]
        .iter()
        .filter(|n| {
            said.iter()
                .any(|m| m.starts_with(*n) && (m.contains("攻擊！") || m.contains("使出了")))
        })
        .count();
    assert_eq!(acted, 3, "{said:?}");
}
