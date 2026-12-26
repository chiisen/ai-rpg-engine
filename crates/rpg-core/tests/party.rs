//! 技能、MP 與隊伍（issue #22、#23）。

use rpg_core::{Battle, BattlePhase, Engine, Input, Mode, SaveState};
use rpg_schema::{compile, template_project};

fn engine() -> Engine {
    Engine::new(compile(&template_project(None)), 7)
}

/// 讓範例的食人花出場（會用毒粉）。
fn fight(e: &mut Engine) {
    let p = &e.game.project;
    let enc = p.encounters["enc_forest_deep"].clone();
    let foe = p.enemies["stump"].clone();
    e.mode = Mode::Battle(Box::new(Battle::new("enc_forest_deep", &enc, &[foe])));
}

fn battle(e: &Engine) -> &Battle {
    match &e.mode {
        Mode::Battle(b) => b,
        _ => panic!("不在戰鬥中：{:?}", e.mode),
    }
}

/// 按確認直到輪到某位隊員選指令（或戰鬥結束）。
fn until_command(e: &mut Engine) {
    for _ in 0..50 {
        match &e.mode {
            Mode::Battle(b) if b.phase == BattlePhase::Command => return,
            Mode::Battle(_) => e.press(Input::Confirm),
            _ => return,
        }
    }
}

#[test]
fn hero_starts_with_mp_and_skill() {
    let e = engine();
    assert_eq!(e.state.player.max_mp, 12);
    assert_eq!(e.state.player.mp, 12);
    let skills: Vec<String> = e.skills_of(0).into_iter().map(|(id, _)| id).collect();
    assert_eq!(skills, ["power_strike"]);
}

#[test]
fn join_and_leave_party() {
    let mut e = engine();
    assert!(e.join_party("lina"));
    assert!(!e.join_party("lina"), "同一位夥伴不能加入兩次");
    assert!(!e.join_party("nobody"));
    assert_eq!(e.member_count(), 2);
    let lina = e.member(1);
    assert_eq!((lina.hp, lina.mp), (70, 20));
    let skills: Vec<String> = e.skills_of(1).into_iter().map(|(id, _)| id).collect();
    assert_eq!(skills, ["fire", "heal", "sleep"], "群體治療要 3 級才會");
    e.leave_party("lina");
    assert_eq!(e.member_count(), 1);
}

#[test]
fn party_level_up_learns_skill() {
    let mut e = engine();
    e.join_party("lina");
    let need = e.game.project.config.growth.exp_per_level * 3;
    let msgs = e.gain_exp_of(1, need);
    assert_eq!(e.member(1).level, 3);
    assert!(msgs.iter().any(|m| m.contains("群體治療")), "{msgs:?}");
    assert!(e.skills_of(1).iter().any(|(id, _)| id == "heal_all"));
}

#[test]
fn every_member_acts_then_enemy() {
    let mut e = engine();
    e.join_party("lina");
    fight(&mut e);
    until_command(&mut e);
    assert_eq!(battle(&e).actor, 0);
    // 主角普通攻擊，接著輪到莉娜
    e.press(Input::Confirm);
    until_command(&mut e);
    if matches!(e.mode, Mode::Battle(_)) {
        assert_eq!(battle(&e).actor, 1, "主角之後輪到莉娜");
    }
}

#[test]
fn skill_costs_mp_and_heal_targets_weakest() {
    let mut e = engine();
    e.join_party("lina");
    e.state.player.hp = 30;
    fight(&mut e);
    until_command(&mut e);
    // 主角先攻擊，輪到莉娜
    e.press(Input::Confirm);
    until_command(&mut e);
    let Mode::Battle(b) = &e.mode else {
        return; // 一擊打倒就沒得測
    };
    assert_eq!(b.actor, 1);
    let hero_hp = e.state.player.hp;
    // 技能 → 第二招「治療」
    e.press(Input::Down);
    e.press(Input::Confirm);
    assert_eq!(battle(&e).phase, BattlePhase::Skills);
    e.press(Input::Down);
    e.press(Input::Confirm);
    assert_eq!(e.member(1).mp, 20 - 4);
    assert!(e.state.player.hp > hero_hp, "治療要補在 HP 最少的主角身上");
}

#[test]
fn not_enough_mp_keeps_turn() {
    let mut e = engine();
    e.state.player.mp = 1;
    fight(&mut e);
    until_command(&mut e);
    e.press(Input::Down);
    e.press(Input::Confirm);
    e.press(Input::Confirm);
    let b = battle(&e);
    assert!(b.messages.front().is_some_and(|m| m.contains("MP 不夠")));
    e.press(Input::Confirm);
    let b = battle(&e);
    assert_eq!((b.phase, b.actor), (BattlePhase::Command, 0));
    assert_eq!(e.state.player.mp, 1);
}

#[test]
fn party_wipe_loses_and_revives_everyone() {
    let mut e = engine();
    e.join_party("lina");
    e.state.player.hp = 1;
    e.state.party[0].stats.hp = 1;
    e.state.player.defense = -999;
    e.state.party[0].stats.defense = -999;
    fight(&mut e);
    for _ in 0..200 {
        if !matches!(e.mode, Mode::Battle(_)) {
            break;
        }
        e.press(Input::Confirm);
    }
    assert!(!matches!(e.mode, Mode::Battle(_)));
    assert_eq!(e.state.player.hp, e.state.player.max_hp);
    assert_eq!(e.member(1).hp, e.member(1).max_hp);
    assert_eq!(e.state.map, "village_01", "全滅回到起點");
}

#[test]
fn v1_save_still_loads() {
    let e = engine();
    let mut v: serde_json::Value = serde_json::from_str(&e.state.to_json()).unwrap();
    let o = v.as_object_mut().unwrap();
    o.insert("version".into(), 1.into());
    let p = o["player"].as_object_mut().unwrap();
    p.remove("mp");
    p.remove("max_mp");
    let old = SaveState::from_json(&v.to_string()).expect("舊存檔要讀得進來");
    assert_eq!(old.player.max_mp, 0);
    let e2 = Engine::from_save(e.game.clone(), old, 1);
    assert_eq!(e2.state.player.max_mp, 12, "依專案設定補上 MP");
    assert_eq!(e2.state.version, SaveState::VERSION);
    assert!(e2.state.party.is_empty());
}

#[test]
fn party_survives_save_round_trip() {
    let mut e = engine();
    e.join_party("lina");
    let text = e.state.to_json();
    let back = SaveState::from_json(&text).unwrap();
    assert_eq!(back.party.len(), 1);
    assert_eq!(back.party[0].id, "lina");
    assert_eq!(back.party[0].stats.max_mp, 20);
}

#[test]
fn escaping_revives_downed_members() {
    // 亂按測試找到的：夥伴倒下後逃走，戰鬥外 HP 還是 0
    let mut e = engine();
    e.join_party("lina");
    fight(&mut e);
    e.member_mut(1).hp = 0;
    e.state.player.max_hp = 9999;
    e.state.player.hp = 9999;
    for _ in 0..40 {
        until_command(&mut e);
        if !matches!(e.mode, Mode::Battle(_)) {
            break;
        }
        // 逃跑是第五個指令（攻擊、技能、道具、防禦、逃跑）
        for _ in 0..4 {
            e.press(Input::Down);
        }
        e.press(Input::Confirm);
    }
    until_command(&mut e);
    assert!(
        matches!(e.mode, Mode::Explore),
        "應該已經逃走：{:?}",
        e.mode
    );
    assert_eq!(e.member(1).hp, 1, "倒下的莉娜逃走後以 1 HP 爬起來");
}

#[test]
fn skills_carry_battle_effects() {
    let mut e = engine();
    fight(&mut e);
    until_command(&mut e);
    e.press(Input::Down); // 技能
    e.press(Input::Confirm);
    e.press(Input::Confirm); // 強擊
    let b = battle(&e);
    assert_eq!(b.fx_seq, 1);
    let fx = b.fx.as_ref().expect("技能要有特效");
    assert!(fx.on_enemy);
    assert_eq!(fx.style, "slash");
    let skills = &e.game.project.skills;
    assert_eq!(skills["fire"].effect_style(), "fire");
    assert_eq!(skills["heal"].effect_style(), "heal");
    assert_eq!(skills["poison_powder"].effect_style(), "poison");
}
