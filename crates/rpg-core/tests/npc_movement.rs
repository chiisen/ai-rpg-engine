//! NPC 自主移動（issue #47）。

use rpg_core::{Engine, Facing, Input, Mode};
use rpg_schema::model::{Block, LegendEntry, MoveKind, Movement};
use rpg_schema::{compile, template_project, validate};

fn villager(e: &Engine) -> (i32, i32) {
    let inst = e
        .map()
        .instances
        .iter()
        .find(|i| i.id == "villager")
        .unwrap()
        .clone();
    e.inst_pos(&inst)
}

#[test]
fn random_walk_stays_near_home_and_is_saved() {
    let p = template_project(None);
    assert!(validate(&p).ok());
    let mut e = Engine::new(compile(&p), 3);
    let home = villager(&e);
    let mut moved = false;
    for _ in 0..200 {
        e.npc_turn();
        let at = villager(&e);
        assert!(
            home.0.abs_diff(at.0) + home.1.abs_diff(at.1) <= 2,
            "離家最多 2 格：{at:?}"
        );
        assert!(
            e.passable(at.0, at.1) || at == villager(&e),
            "不會走進牆或水"
        );
        moved |= at != home;
        assert!(rpg_core::invariants::check(&e).is_empty());
    }
    assert!(moved, "會走動");
    assert!(!e.npc_steps.is_empty(), "播放器拿得到移動事件");
    let back = rpg_core::SaveState::from_json(&e.state.to_json()).unwrap();
    assert_eq!(
        back.instances.get("villager").and_then(|s| s.pos),
        Some(villager(&e))
    );
}

#[test]
fn tick_moves_by_time_only_while_exploring() {
    let mut e = Engine::new(compile(&template_project(None)), 3);
    let before = e.npc_steps.len();
    e.tick(0.5);
    assert_eq!(e.npc_steps.len(), before, "還沒到 1.5 秒");
    for _ in 0..40 {
        e.tick(0.5);
    }
    assert!(e.npc_steps.len() > before, "時間到就走");
}

#[test]
fn patrol_follows_the_path_and_waits_when_blocked() {
    let mut p = template_project(None);
    if let Some(LegendEntry::Block(Block::Npc(n))) =
        p.maps.get_mut("village_01").unwrap().legend.get_mut("S")
    {
        n.movement = Some(Movement {
            kind: MoveKind::Patrol,
            radius: None,
            path: Some("LLRR".into()),
            every: None,
        });
    }
    assert!(validate(&p).ok());
    let mut e = Engine::new(compile(&p), 1);
    let home = villager(&e);
    e.npc_turn();
    assert_eq!(villager(&e), (home.0 - 1, home.1));
    e.npc_turn();
    e.npc_turn();
    e.npc_turn();
    assert_eq!(villager(&e), home, "走完一圈回到原地");
    // 主角擋在路上：原地等
    e.state.x = home.0 - 1;
    e.state.y = home.1;
    e.npc_turn();
    assert_eq!(villager(&e), home);
    // 跟他說話：轉身面向主角
    e.state.facing = Facing::Right;
    e.press(Input::Confirm);
    assert!(matches!(e.mode, Mode::Dialogue(_)));
    assert_eq!(e.inst_face("villager"), Some(Facing::Left));
}

#[test]
fn bad_patrol_path_is_rejected() {
    let mut p = template_project(None);
    if let Some(LegendEntry::Block(Block::Npc(n))) =
        p.maps.get_mut("village_01").unwrap().legend.get_mut("S")
    {
        n.movement = Some(Movement {
            kind: MoveKind::Patrol,
            radius: None,
            path: Some("LX".into()),
            every: None,
        });
    }
    assert!(!validate(&p).ok());
}
