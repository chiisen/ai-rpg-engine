//! 敵人行動模式與頭目戰事件（issue #56）。

use rpg_core::{Engine, Input, Mode};
use rpg_schema::model::{BattleCond, EnemyAction, Step};
use rpg_schema::{compile, template_project, validate};

fn boss(seed: u64) -> Engine {
    let p = template_project(None);
    let mut e = Engine::new(compile(&p), seed);
    e.state.player.attack = 40; // 打得快一點
    e.run_script(vec![Step::Battle {
        encounter: "enc_boss_demo".into(),
    }]);
    e
}

#[test]
fn opening_line_and_reinforcement() {
    let mut e = boss(2);
    let mut seen_open = false;
    let mut summoned = false;
    for _ in 0..300 {
        let Mode::Battle(b) = &e.mode else { break };
        if b.messages.iter().any(|m| m.contains("張開了大嘴")) {
            seen_open = true;
        }
        if b.enemies.len() > 1 || b.messages.iter().any(|m| m.contains("叫來了史萊姆")) {
            summoned = true;
            break;
        }
        e.press(Input::Confirm);
    }
    assert!(seen_open, "第一回合的台詞");
    assert!(summoned, "HP 低於一半叫援軍");
}

#[test]
fn action_pattern_condition() {
    let mut p = template_project(None);
    // 只有 HP 低於一半才用毒粉，其他時候普通攻擊
    let g = p.enemies.get_mut("giant_plant").unwrap();
    g.actions = vec![
        EnemyAction {
            skill: None,
            weight: Some(1),
            when: None,
        },
        EnemyAction {
            skill: Some("poison_powder".into()),
            weight: Some(1000),
            when: Some(BattleCond {
                hp_below: Some(0.5),
                ..Default::default()
            }),
        },
    ];
    assert!(validate(&p).ok());
    let mut e = Engine::new(compile(&p), 1);
    e.run_script(vec![Step::Battle {
        encounter: "enc_boss_demo".into(),
    }]);
    let Mode::Battle(b) = &mut e.mode else {
        panic!()
    };
    assert_eq!(
        b.enemies[0].intent.as_ref().unwrap().skill,
        None,
        "滿血時普通攻擊"
    );
}

#[test]
fn validation() {
    let mut p = template_project(None);
    let enc = p.encounters.get_mut("enc_boss_demo").unwrap();
    enc.events[1].summon = vec!["dragon".into()];
    enc.events[1].when.enemy = Some(3);
    p.enemies.get_mut("giant_plant").unwrap().actions[1].skill = Some("nope".into());
    let r = validate(&p);
    let paths: Vec<_> = r.errors.iter().map(|i| i.path.clone()).collect();
    assert!(
        paths.iter().any(|x| x.contains("events[1][0]")),
        "{paths:?}"
    );
    assert!(paths.iter().any(|x| x.ends_with("when.enemy")), "{paths:?}");
    assert!(
        paths.iter().any(|x| x.ends_with("actions[1].skill")),
        "{paths:?}"
    );
}
