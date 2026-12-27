//! 載具（issue #42）。

use rpg_core::sim::{simulate, Goal, SimOptions};
use rpg_core::{Engine, Input, Mode};
use rpg_schema::model::{Block, ChestBlock, Item, ItemKind, LegendEntry};
use rpg_schema::{compile, template_project, validate, Project};

/// 直接站到森林深處的岸邊 (5,6)，小船在 (5,7)。
fn at_shore(p: &Project) -> Engine {
    let mut e = Engine::new(compile(p), 1);
    e.state.map = "forest_02".into();
    e.state.x = 5;
    e.state.y = 6;
    e
}

fn step(e: &mut Engine, i: Input) {
    e.press(i);
    // 遇敵就逃走或打完（湖上不會遇敵，這裡保險）
    for _ in 0..200 {
        match &e.mode {
            Mode::Explore => return,
            _ => e.press(Input::Confirm),
        }
    }
}

#[test]
fn board_sail_and_land_on_island() {
    let p = template_project(None);
    assert!(validate(&p).ok());
    let mut e = at_shore(&p);
    // 沒坐船時水上不能走
    assert!(!e.passable(5, 7));
    step(&mut e, Input::Down); // 面向下（水，走不過去）
    assert_eq!((e.state.x, e.state.y), (5, 6));
    step(&mut e, Input::Confirm); // 坐上小船
    assert_eq!(e.state.riding.as_deref(), Some("forest_boat"));
    assert_eq!((e.state.x, e.state.y), (5, 7));
    // 往島上開：(5,7) → (7,8) → 上島 (7,9)
    for i in [Input::Right, Input::Right, Input::Down] {
        step(&mut e, i);
    }
    assert_eq!((e.state.x, e.state.y), (7, 8));
    step(&mut e, Input::Down);
    assert_eq!((e.state.x, e.state.y), (7, 9), "往陸地走就下船");
    assert_eq!(e.state.riding, None);
    let boat = e
        .map()
        .instances
        .iter()
        .find(|i| i.id == "forest_boat")
        .cloned()
        .unwrap();
    assert_eq!(e.inst_pos(&boat), (7, 8), "船停在下船的地方");
    // 開島上的寶箱
    let before = e.item_count("ether");
    step(&mut e, Input::Right);
    step(&mut e, Input::Confirm);
    assert_eq!(e.item_count("ether"), before + 1);
    // 再上船回岸邊
    step(&mut e, Input::Up);
    step(&mut e, Input::Confirm);
    assert_eq!(e.state.riding.as_deref(), Some("forest_boat"));
    // 存檔讀檔：還在船上
    let back = rpg_core::SaveState::from_json(&e.state.to_json()).unwrap();
    assert_eq!(back.riding.as_deref(), Some("forest_boat"));
    let e2 = Engine::from_save(compile(&p), back, 1);
    assert_eq!((e2.state.x, e2.state.y), (7, 8), "讀檔不會被移到岸上");
}

#[test]
fn board_condition_and_map_edge() {
    let mut p = template_project(None);
    if let Some(LegendEntry::Block(Block::Vehicle(v))) =
        p.maps.get_mut("forest_02").unwrap().legend.get_mut("B")
    {
        v.board_when.has_item = Some("ancient_coin".into());
        v.blocked_text = Some("船夫要古錢幣才肯借船。".into());
    }
    let mut e = at_shore(&p);
    step(&mut e, Input::Down);
    step(&mut e, Input::Confirm);
    assert_eq!(e.state.riding, None);
    assert!(e.toasts.iter().any(|t| t.text.contains("古錢幣")));
}

#[test]
fn autoplay_uses_the_boat() {
    // 島上寶箱放只有那裡拿得到的珍珠，目標是拿到珍珠
    let mut p = template_project(None);
    p.items.insert(
        "pearl".into(),
        Item {
            id: "pearl".into(),
            name: "珍珠".into(),
            kind: ItemKind::Material,
            price: 0,
            heal: 0,
            mp: 0,
            attack: 0,
            defense: 0,
            sprite: None,
            description: String::new(),
            cures: Vec::new(),
            element: None,
            slot: None,
            equip_type: None,
        },
    );
    if let Some(LegendEntry::Block(Block::Chest(c))) =
        p.maps.get_mut("forest_02").unwrap().legend.get_mut("H")
    {
        *c = ChestBlock {
            chest: "pearl".into(),
            ..c.clone()
        };
    }
    let r = simulate(
        compile(&p),
        &SimOptions {
            goal: Goal::parse("item:pearl").unwrap(),
            seed: 2,
            ..Default::default()
        },
    );
    assert!(r.goal_reached, "{:#?}", r.stuck);
    assert!(r.violations.is_empty(), "{:?}", r.violations);
}
