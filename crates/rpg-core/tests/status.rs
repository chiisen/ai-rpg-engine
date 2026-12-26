//! 狀態異常、防禦與出招預告（issue #37）。

use rpg_core::battle::{has_status, Affliction, Intent};
use rpg_core::{Battle, BattlePhase, Engine, Input, Mode};
use rpg_schema::model::StatusKind;
use rpg_schema::{compile, template_project};

fn engine() -> Engine {
    let mut e = Engine::new(compile(&template_project(None)), 7);
    // 敵人攻擊都只打 1 點，方便算毒的傷害
    e.state.player.max_hp = 100;
    e.state.player.hp = 100;
    e.state.player.defense = 9999;
    e
}

/// 讓範例的食人花出場；skills 為 false 時拿掉它的技能。
fn fight(e: &mut Engine, skills: bool) {
    let p = &e.game.project;
    let enc = p.encounters["enc_forest_deep"].clone();
    let mut foe = p.enemies["stump"].clone();
    if !skills {
        foe.skills.clear();
    }
    e.mode = Mode::Battle(Box::new(Battle::new("enc_forest_deep", &enc, &[foe])));
}

fn battle(e: &Engine) -> &Battle {
    match &e.mode {
        Mode::Battle(b) => b,
        _ => panic!("不在戰鬥中：{:?}", e.mode),
    }
}

fn battle_mut(e: &mut Engine) -> &mut Battle {
    match &mut e.mode {
        Mode::Battle(b) => b,
        _ => panic!("不在戰鬥中"),
    }
}

fn until_command(e: &mut Engine) {
    for _ in 0..50 {
        match &e.mode {
            Mode::Battle(b) if b.phase == BattlePhase::Command => return,
            Mode::Battle(_) => e.press(Input::Confirm),
            _ => return,
        }
    }
}

/// 選第 n 個指令（0 攻擊、1 技能、2 道具、3 防禦、4 逃跑）。
fn command(e: &mut Engine, n: usize) {
    until_command(e);
    for _ in 0..n {
        e.press(Input::Down);
    }
    e.press(Input::Confirm);
}

fn poison(turns: u32) -> Affliction {
    Affliction {
        kind: StatusKind::Poison,
        turns,
    }
}

#[test]
fn poison_ticks_each_round_and_wears_off() {
    let mut e = engine();
    fight(&mut e, false);
    e.member_mut(0).status.push(poison(2));
    command(&mut e, 3); // 防禦
    until_command(&mut e);
    // 敵人打 1 點（防禦後還是至少 1），毒扣最大 HP 的十分之一
    assert_eq!(e.state.player.hp, 100 - 1 - 10);
    assert!(has_status(&e.state.player.status, StatusKind::Poison));
    command(&mut e, 3);
    until_command(&mut e);
    assert_eq!(e.state.player.hp, 100 - 2 - 20);
    assert!(e.state.player.status.is_empty(), "兩回合後毒就好了");
}

#[test]
fn sleeping_foe_skips_turn_and_wakes_when_hit() {
    let mut e = engine();
    fight(&mut e, false);
    battle_mut(&mut e).enemies[0].status.push(Affliction {
        kind: StatusKind::Sleep,
        turns: 5,
    });
    command(&mut e, 3);
    until_command(&mut e);
    assert_eq!(e.state.player.hp, 100, "敵人睡著，沒有出手");
    command(&mut e, 0); // 攻擊
    assert!(
        !has_status(&battle(&e).enemies[0].status, StatusKind::Sleep),
        "被打就醒"
    );
}

#[test]
fn antidote_cures_poison_in_battle() {
    let mut e = engine();
    e.add_item("antidote", 1);
    fight(&mut e, false);
    e.member_mut(0).status.push(poison(5));
    until_command(&mut e);
    for _ in 0..2 {
        e.press(Input::Down);
    }
    e.press(Input::Confirm); // 道具
    let items = rpg_core::battle::battle_items(&e);
    let i = items
        .iter()
        .position(|(id, _, _)| id == "antidote")
        .unwrap();
    for _ in 0..i {
        e.press(Input::Down);
    }
    e.press(Input::Confirm);
    assert!(e.state.player.status.is_empty());
    assert_eq!(e.item_count("antidote"), 0);
    assert!(battle(&e).messages.iter().any(|m| m.contains("中毒解除了")));
}

#[test]
fn statuses_clear_after_battle() {
    let mut e = engine();
    fight(&mut e, false);
    battle_mut(&mut e).enemies[0].hp = 1;
    e.member_mut(0).status.push(poison(5));
    command(&mut e, 0);
    until_command(&mut e);
    assert!(matches!(e.mode, Mode::Explore));
    assert!(e.state.player.status.is_empty());
}

#[test]
fn enemy_uses_the_move_it_announced() {
    let mut e = engine();
    fight(&mut e, true);
    battle_mut(&mut e).enemies[0].intent = Some(Intent {
        skill: Some("poison_powder".into()),
        label: "毒粉".into(),
        all: true,
        heal: false,
        inflict: Some(StatusKind::Poison),
    });
    command(&mut e, 3);
    e.press(Input::Confirm); // 看完「擺出防禦架勢」
    let said: Vec<String> = battle(&e).messages.iter().cloned().collect();
    assert!(
        said.iter().any(|m| m.contains("使出了毒粉")),
        "照預告出招：{said:?}"
    );
    until_command(&mut e);
    assert!(battle(&e).enemies[0].intent.is_some(), "下一招已經預告");
}

#[test]
fn sleep_skill_puts_foe_to_sleep() {
    let mut e = engine();
    e.join_party("lina");
    fight(&mut e, false);
    // 讓催眠術一定中
    e.game.project.skills.get_mut("sleep").unwrap().inflict_rate = Some(1.0);
    command(&mut e, 0); // 主角攻擊
    until_command(&mut e);
    assert_eq!(battle(&e).actor, 1);
    e.press(Input::Down);
    e.press(Input::Confirm); // 技能
    let skills = e.skills_of(1);
    let i = skills.iter().position(|(id, _)| id == "sleep").unwrap();
    for _ in 0..i {
        e.press(Input::Down);
    }
    e.press(Input::Confirm);
    assert!(has_status(&battle(&e).enemies[0].status, StatusKind::Sleep));
}
