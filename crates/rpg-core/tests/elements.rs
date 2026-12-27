//! 屬性相剋、會心、閃避與能力增減（issue #54）。

use rpg_core::{Engine, Input, Mode};
use rpg_schema::model::{BuffStat, Step};
use rpg_schema::{compile, template_project, validate, Project};

fn fight(p: &Project) -> Engine {
    let mut e = Engine::new(compile(p), 5);
    e.run_script(vec![Step::Battle {
        encounter: "enc_forest_slime".into(),
    }]);
    // 跳過「出現了」訊息，停在選指令
    while let Mode::Battle(b) = &e.mode {
        if b.phase == rpg_core::BattlePhase::Command {
            break;
        }
        e.press(Input::Confirm);
    }
    e
}

fn messages_after_attack(e: &mut Engine) -> Vec<String> {
    e.press(Input::Confirm); // 攻擊（只有一隻怪就直接打）
    let Mode::Battle(b) = &e.mode else {
        return Vec::new();
    };
    b.messages.iter().cloned().collect()
}

#[test]
fn immune_element_does_nothing() {
    let mut p = template_project(None);
    p.items.get_mut("sword_iron").unwrap().element = Some("fire".into());
    p.enemies.get_mut("slime_green").unwrap().elements = [("fire".to_string(), 0.0)].into();
    p.config.player.items.clear();
    let mut e = fight(&p);
    e.state.player.weapon = Some("sword_iron".into());
    let hp = match &e.mode {
        Mode::Battle(b) => b.enemies[0].hp,
        _ => panic!(),
    };
    let msgs = messages_after_attack(&mut e);
    assert!(msgs.iter().any(|m| m.contains("沒有效果")), "{msgs:?}");
    let Mode::Battle(b) = &e.mode else { panic!() };
    assert_eq!(b.enemies[0].hp, hp);
}

#[test]
fn always_evade() {
    let mut p = template_project(None);
    p.enemies.get_mut("slime_green").unwrap().evade = Some(1.0);
    let mut e = fight(&p);
    let msgs = messages_after_attack(&mut e);
    assert!(msgs.iter().any(|m| m.contains("閃開了")), "{msgs:?}");
}

#[test]
fn weakness_message_and_buff() {
    let mut p = template_project(None);
    p.items.get_mut("sword_iron").unwrap().element = Some("fire".into());
    let mut e = fight(&p);
    e.state.player.weapon = Some("sword_iron".into());
    let msgs = messages_after_attack(&mut e);
    assert!(
        msgs.iter().any(|m| m.contains("效果拔群")),
        "史萊姆怕火：{msgs:?}"
    );

    // 戰吼：全隊攻擊力提升三成
    let mut p = template_project(None);
    p.config.player.level = 3;
    let mut e = fight(&p);
    e.press(Input::Down); // 技能
    e.press(Input::Confirm);
    let Mode::Battle(b) = &e.mode else { panic!() };
    let skills = e.skills_of(b.actor);
    let idx = skills
        .iter()
        .position(|(id, _)| id == "war_cry")
        .expect("3 級學會戰吼");
    for _ in 0..idx {
        e.press(Input::Down);
    }
    e.press(Input::Confirm);
    let Mode::Battle(b) = &e.mode else { panic!() };
    assert_eq!(b.member_buffs[0].len(), 1);
    assert_eq!(b.member_buffs[0][0].stat, BuffStat::Attack);
    assert!((rpg_core::battle::buff_mult(&b.member_buffs[0], BuffStat::Attack) - 1.3).abs() < 1e-9);
}

#[test]
fn validation() {
    let mut p = template_project(None);
    p.skills
        .get_mut("war_cry")
        .unwrap()
        .buff
        .as_mut()
        .unwrap()
        .rate = 1.0;
    p.enemies.get_mut("slime_green").unwrap().evade = Some(1.5);
    p.enemies
        .get_mut("slime_green")
        .unwrap()
        .elements
        .insert("fire".into(), -1.0);
    let r = validate(&p);
    let paths: Vec<_> = r.errors.iter().map(|i| i.path.clone()).collect();
    assert!(paths.iter().any(|x| x.ends_with("buff.rate")), "{paths:?}");
    assert!(paths.iter().any(|x| x.ends_with(".evade")), "{paths:?}");
    assert!(
        paths.iter().any(|x| x.ends_with("elements.fire")),
        "{paths:?}"
    );
}
