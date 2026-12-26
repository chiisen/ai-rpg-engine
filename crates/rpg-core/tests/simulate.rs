//! 自動試玩：範例遊戲應該能自己破關，壞掉的專案要說出卡在哪裡。

use rpg_core::sim::{simulate, Goal, SimOptions};
use rpg_schema::model::LegendEntry;
use rpg_schema::{compile, template_project};

#[test]
fn bot_finishes_template() {
    for seed in 1..=5 {
        let r = simulate(
            compile(&template_project(None)),
            &SimOptions {
                seed,
                ..Default::default()
            },
        );
        assert!(r.goal_reached, "種子 {seed} 沒破關：{r:#?}");
        // 市集衛兵隊長的戰術練習也算戰鬥，打一場能抵兩場
        assert!(r.battles_won >= 2);
        assert_eq!(r.quests["q_slime"], "完成");
    }
}

#[test]
fn bot_reaches_market() {
    let r = simulate(
        compile(&template_project(None)),
        &SimOptions {
            goal: Goal::parse("map:meadow_01").unwrap(),
            ..Default::default()
        },
    );
    assert!(r.goal_reached, "{r:#?}");
}

#[test]
fn bot_explains_blocked_gate() {
    // 把鐵劍寶箱換成藥水：關卡永遠打不開
    let mut p = template_project(None);
    let v = p.maps.get_mut("village_01").unwrap();
    if let Some(LegendEntry::Block(rpg_schema::model::Block::Chest(c))) = v.legend.get_mut("C") {
        c.chest = "potion_hp".into();
    }
    let r = simulate(
        compile(&p),
        &SimOptions {
            max_steps: 3000,
            ..Default::default()
        },
    );
    assert!(!r.goal_reached);
    assert!(
        r.stuck.iter().any(|s| s.contains("village_exit")),
        "{:#?}",
        r.stuck
    );
    assert!(r.maps_not_visited.contains(&"forest_01".to_string()));
}
