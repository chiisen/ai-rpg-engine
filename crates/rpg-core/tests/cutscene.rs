//! 過場劇情（issue #39）。

use rpg_core::{CutEvent, Engine, Input, Mode};
use rpg_schema::model::{Cutscene, Step};
use rpg_schema::{compile, template_project, validate, Project};

fn engine_with(p: &Project) -> Engine {
    Engine::new(compile(p), 1)
}

fn finish(e: &mut Engine) {
    for _ in 0..50 {
        if matches!(e.mode, Mode::Explore) {
            return;
        }
        e.press(Input::Confirm);
    }
}

/// 從村子東緣走進市集。
fn enter_market(e: &mut Engine) {
    while (e.state.x, e.state.y) != (13, 5) {
        let path = e.path_to(13, 5).expect("走得到村子東緣");
        e.press(path[0]);
    }
    e.press(Input::Right);
    assert_eq!(e.state.map, "meadow_01");
}

#[test]
fn market_welcome_plays_once() {
    let p = template_project(None);
    let mut e = engine_with(&p);
    enter_market(&mut e);
    assert!(matches!(e.mode, Mode::Dialogue(_)));
    let moved: Vec<&CutEvent> = e
        .cut_events
        .iter()
        .filter(|ev| matches!(ev, CutEvent::Move { who, .. } if who == "traveler"))
        .collect();
    assert_eq!(
        moved[0],
        &CutEvent::Move {
            who: "traveler".into(),
            path: vec![(6, 2), (6, 3), (6, 4)],
        }
    );
    finish(&mut e);
    e.cut_events.clear();
    // 旅人走回原位
    let inst = e
        .map()
        .instances
        .iter()
        .find(|i| i.id == "traveler")
        .cloned()
        .unwrap();
    assert_eq!(e.inst_pos(&inst), (6, 2));
    // 回村再進來：不會再播
    e.press(Input::Left);
    assert_eq!(e.state.map, "village_01");
    e.press(Input::Right);
    assert!(matches!(e.mode, Mode::Explore));
    assert!(e.cut_events.is_empty());
}

fn with_cutscene(map: &str, c: Cutscene) -> Project {
    let mut p = template_project(None);
    let m = p.maps.get_mut(map).unwrap();
    m.cutscenes = vec![c];
    p
}

#[test]
fn moved_npc_stays_and_can_be_talked_to() {
    let p = with_cutscene(
        "village_01",
        Cutscene {
            id: "elder_moves".into(),
            when: None,
            once: true,
            steps: vec![Step::Move {
                who: "elder".into(),
                path: "D".into(),
            }],
        },
    );
    assert!(validate(&p).ok());
    let e = engine_with(&p);
    // 起始地圖的過場在新遊戲時就播
    let elder = e
        .map()
        .instances
        .iter()
        .find(|i| i.id == "elder")
        .cloned()
        .unwrap();
    assert_eq!(e.inst_pos(&elder), (elder.x, elder.y + 1));
    // 原本的位置現在可以走，新位置擋路
    assert!(!e.passable(elder.x, elder.y + 1));
    // 存檔再讀回來，位置還在
    let text = e.state.to_json();
    let back = rpg_core::SaveState::from_json(&text).unwrap();
    assert_eq!(back.instances["elder"].pos, Some((elder.x, elder.y + 1)));
}

#[test]
fn player_move_stops_at_walls_and_when_is_checked() {
    let p = with_cutscene(
        "village_01",
        Cutscene {
            id: "walk_into_wall".into(),
            when: None,
            once: true,
            steps: vec![Step::Move {
                who: "player".into(),
                path: "UUUUUUUUUUUUUUUUUUUU".into(),
            }],
        },
    );
    let e = engine_with(&p);
    assert!(e.passable(e.state.x, e.state.y), "停在能走的格子");
    let p = with_cutscene(
        "village_01",
        Cutscene {
            id: "never".into(),
            when: Some(rpg_schema::model::Condition {
                flag: Some("nope".into()),
                ..Default::default()
            }),
            once: true,
            steps: vec![Step::Wait { seconds: 1.0 }],
        },
    );
    let e = engine_with(&p);
    assert!(e.cut_events.is_empty(), "條件不成立不播");
}

#[test]
fn validation_catches_bad_cutscenes() {
    let p = with_cutscene(
        "village_01",
        Cutscene {
            id: "bad".into(),
            when: None,
            once: true,
            steps: vec![
                Step::Move {
                    who: "ghost".into(),
                    path: "UX".into(),
                },
                Step::Wait { seconds: 99.0 },
            ],
        },
    );
    let r = validate(&p);
    let codes: Vec<&str> = r.errors.iter().map(|i| i.code.as_str()).collect();
    assert!(codes.contains(&"unknown_reference"), "{codes:?}");
    assert!(
        codes.iter().filter(|c| **c == "invalid_value").count() >= 2,
        "{codes:?}"
    );
}

#[test]
fn dialogue_portraits_and_bust() {
    use rpg_core::Portrait;
    let p = template_project(None);
    let mut e = engine_with(&p);
    enter_market(&mut e);
    // 旅人的過場對話：沒寫頭像，用旅人的角色圖
    let (portrait, bust) = e.dialogue_art();
    assert_eq!(portrait, Some(Portrait::Character("npc_traveler".into())));
    assert_eq!(bust, None);
    finish(&mut e);
    // 莉娜的對話有立繪
    let mut p = template_project(None);
    p.dialogues.get_mut("dlg_lina").unwrap().portrait = Some("none".into());
    let mut e = engine_with(&p);
    enter_market(&mut e);
    finish(&mut e);
    e.cut_events.clear();
    for (x, y) in [(1, 5), (2, 5), (2, 4), (2, 3)] {
        let path = e.path_to(x, y).unwrap();
        e.press(path[0]);
    }
    e.press(Input::Up);
    e.press(Input::Confirm);
    assert!(matches!(e.mode, Mode::Dialogue(_)), "{:?}", e.mode);
    let (portrait, bust) = e.dialogue_art();
    assert_eq!(portrait, None, "寫 none 就不顯示頭像");
    assert_eq!(bust.as_deref(), Some("npc_lina"));
}
