//! 頭上的記號：NPC 有任務可接、可回報；告示牌沒看過才顯示。
use rpg_core::{Engine, HeadMark, Input};
use rpg_schema::{compile, template_project, InstanceKind};

fn mark_of(e: &Engine, pick: impl Fn(&InstanceKind) -> bool) -> Option<HeadMark> {
    let inst = e
        .map()
        .instances
        .iter()
        .find(|i| pick(&i.kind))
        .expect("範例地圖有這個實例")
        .clone();
    e.head_mark(&inst)
}

#[test]
fn elder_shows_quest_mark_and_sign_hides_after_reading() {
    let mut e = Engine::new(compile(&template_project(None)), 1);
    assert_eq!(e.state.map, "village_01");
    let elder = |k: &InstanceKind| matches!(k, InstanceKind::Npc(n) if n.npc == "elder");
    let sign = |k: &InstanceKind| matches!(k, InstanceKind::Sign(_));
    assert_eq!(mark_of(&e, elder), Some(HeadMark::QuestOffer));
    assert_eq!(mark_of(&e, sign), Some(HeadMark::Unread));

    // 站到告示牌下面、面向上看一次
    let (sx, sy) = {
        let s = e.map().instances.iter().find(|i| sign(&i.kind)).unwrap();
        (s.x, s.y)
    };
    e.state.x = sx;
    e.state.y = sy + 1;
    e.state.facing = rpg_core::state::Facing::Up;
    e.press(Input::Confirm);
    assert!(matches!(e.mode, rpg_core::Mode::Message(_)), "看到告示牌");
    e.press(Input::Confirm);
    assert_eq!(mark_of(&e, sign), None, "看過的告示牌不再顯示記號");
}
