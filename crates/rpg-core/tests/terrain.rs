//! 地形屬性：梯子、草叢、傷害地板、區域（issue #51）。

use rpg_core::{Engine, Input, Mode};
use rpg_schema::model::{RegionDef, Step, TileDef};
use rpg_schema::{compile, template_project, validate, Project};

/// 新手村，主角在出生點；把主角上方那格設成 tile。
fn village_with(tile: &str, def: TileDef) -> (Project, (i32, i32)) {
    let mut p = template_project(None);
    p.config.tiles.insert(tile.into(), def);
    let e = Engine::new(compile(&p), 1);
    let (x, y) = (e.state.x, e.state.y);
    let m = p.maps.get_mut("village_01").unwrap();
    m.legend.insert(
        "Z".into(),
        rpg_schema::model::LegendEntry::Tile(tile.into()),
    );
    let mut row: Vec<char> = m.grid[(y - 1) as usize].chars().collect();
    row[x as usize] = 'Z';
    m.grid[(y - 1) as usize] = row.into_iter().collect();
    (p, (x, y - 1))
}

fn tile(ladder: bool, bush: bool, damage: Option<u32>) -> TileDef {
    TileDef {
        walkable: true,
        sprite: Some("grass".into()),
        autotile: false,
        ladder,
        bush,
        damage,
        light: None,
    }
}

#[test]
fn ladder_only_vertical() {
    let (p, (lx, ly)) = village_with("ladder", tile(true, false, None));
    let mut e = Engine::new(compile(&p), 1);
    e.press(Input::Up);
    assert_eq!((e.state.x, e.state.y), (lx, ly), "從下面走上梯子");
    let before = (e.state.x, e.state.y);
    e.press(Input::Left);
    e.press(Input::Right);
    assert_eq!((e.state.x, e.state.y), before, "梯子上不能橫走");
    assert!(
        !e.ladder_ok((lx - 1, ly), (lx, ly)),
        "也不能從旁邊橫著走上梯子"
    );
}

#[test]
fn damage_floor_hurts_but_never_kills() {
    let (p, _) = village_with("spikes", tile(false, false, Some(30)));
    let mut e = Engine::new(compile(&p), 1);
    let hp = e.state.player.hp;
    e.press(Input::Up);
    assert_eq!(e.state.player.hp, hp - 30);
    for _ in 0..10 {
        e.press(Input::Down);
        e.press(Input::Up);
    }
    assert_eq!(e.state.player.hp, 1, "最低剩 1");
    assert!(matches!(e.mode, Mode::Explore));
}

#[test]
fn grass_tall_is_bush_by_default() {
    let g = compile(&template_project(None));
    assert!(g.tiles["grass_tall"].bush);
    assert!(!g.tiles["grass"].bush);
}

#[test]
fn region_runs_on_enter_once_and_validates() {
    let (mut p, (x, y)) = village_with("plain", tile(false, false, None));
    let m = p.maps.get_mut("village_01").unwrap();
    let w = m.grid[0].chars().count();
    let mut rows = vec![".".repeat(w); m.grid.len()];
    rows[y as usize].replace_range(x as usize..x as usize + 1, "R");
    m.regions = rows;
    m.region.insert(
        "R".into(),
        RegionDef {
            once: true,
            on_enter: vec![Step::SetVar {
                var: "entered".into(),
                op: rpg_schema::model::VarOp::Add,
                value: 1,
            }],
            ..Default::default()
        },
    );
    m.region.insert(
        "Q".into(),
        RegionDef {
            encounters: vec!["nope".into()],
            ..Default::default()
        },
    );
    let r = validate(&p);
    assert!(
        r.errors
            .iter()
            .any(|i| i.path.ends_with("region.Q.encounters[0]")),
        "{:?}",
        r.errors
    );
    assert!(r.warnings.iter().any(|i| i.code == "unused_region"));
    p.maps.get_mut("village_01").unwrap().region.remove("Q");
    let mut e = Engine::new(compile(&p), 1);
    e.press(Input::Up);
    assert_eq!(e.var("entered"), 1);
    e.press(Input::Down);
    e.press(Input::Up);
    assert_eq!(e.var("entered"), 1, "once：只執行一次");
}
