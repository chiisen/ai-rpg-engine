//! 多格建築（issue #73）：佔的格子不能走、門那格能走，驗證擋超出地圖與蓋到積木。
use rpg_schema::model::{Block, LegendEntry};
use rpg_schema::{compile, template_project, validate};

#[test]
fn village_house_blocks_cells_but_not_the_door() {
    let p = template_project(None);
    let g = compile(&p);
    let m = &g.maps["village_01"];
    assert_eq!(m.buildings.len(), 1);
    let b = &m.buildings[0];
    let door = (b.x + b.block.door_x().unwrap(), b.y);
    for (x, y) in b.cells() {
        assert!(
            !g.walkable_tile(m.tile(x, y).unwrap()),
            "({x}, {y}) 應該不能走"
        );
    }
    assert!(
        g.walkable_tile(m.tile(door.0, door.1).unwrap()),
        "門那一格要能走"
    );
}

#[test]
fn building_errors_are_reported() {
    let mut p = template_project(None);
    let m = p.maps.get_mut("village_01").unwrap();
    // 房子在第 2 列，高 4 格會超出地圖上緣
    if let Some(LegendEntry::Block(Block::Building(b))) = m.legend.get_mut("H") {
        b.height = Some(4);
    }
    let r = validate(&p);
    assert!(
        r.errors.iter().any(|e| e.code == "building_out_of_map"),
        "{:?}",
        r.errors
    );

    let mut p = template_project(None);
    let m = p.maps.get_mut("village_01").unwrap();
    // 加寬到蓋住寶箱（第 1 列 x=10）
    if let Some(LegendEntry::Block(Block::Building(b))) = m.legend.get_mut("H") {
        b.width = Some(4);
    }
    let r = validate(&p);
    assert!(
        r.errors.iter().any(|e| e.code == "block_under_building"),
        "{:?}",
        r.errors
    );
}

#[test]
fn lights_are_validated() {
    let mut p = template_project(None);
    let m = p.maps.get_mut("village_01").unwrap();
    assert!(!m.lights.is_empty(), "範例村莊有火把光源");
    m.lights[0].x = 99;
    m.lights[0].color = Some("orange".into());
    let r = validate(&p);
    let n = r
        .errors
        .iter()
        .filter(|e| e.path.starts_with("maps/village_01.lights"))
        .count();
    assert_eq!(n, 2, "{:?}", r.errors);
}
