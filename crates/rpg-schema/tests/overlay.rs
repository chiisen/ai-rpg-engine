//! 地圖上層（issue #50）。

use rpg_schema::{compile, template_project, validate};

#[test]
fn overlay_compiles_and_validates() {
    let mut p = template_project(None);
    let m = p.maps.get_mut("village_01").unwrap();
    let w = m.grid[0].chars().count();
    let mut rows = vec![".".repeat(w); m.grid.len()];
    // 第 3 列第 2 格放一棵樹（legend 的 T 是 tree）
    let tree_key = m
        .legend
        .iter()
        .find(|(_, v)| matches!(v, rpg_schema::model::LegendEntry::Tile(t) if t == "tree"))
        .map(|(k, _)| k.clone())
        .expect("legend 有 tree");
    rows[3].replace_range(2..3, &tree_key);
    m.overlay = rows;
    let r = validate(&p);
    assert!(r.ok(), "{:?}", r.errors);
    let g = compile(&p);
    let cm = &g.maps["village_01"];
    assert_eq!(cm.overlay[cm.index(2, 3)].as_deref(), Some("tree"));
    assert_eq!(cm.overlay.iter().filter(|o| o.is_some()).count(), 1);
    // 上層不影響通行：底下那格還是原本的圖塊
    assert_eq!(
        cm.cells[cm.index(2, 3)],
        g.maps["village_01"].cells[cm.index(2, 3)]
    );
}

#[test]
fn overlay_errors() {
    let mut p = template_project(None);
    let m = p.maps.get_mut("village_01").unwrap();
    let w = m.grid[0].chars().count();
    let npc_key = m
        .legend
        .iter()
        .find(|(_, v)| matches!(v, rpg_schema::model::LegendEntry::Block(_)))
        .map(|(k, _)| k.clone())
        .unwrap();
    m.overlay = vec![".".repeat(w); m.grid.len() - 1];
    m.overlay[0] = format!("{npc_key}{}", ".".repeat(w - 1));
    m.overlay[1] = format!("?{}", ".".repeat(w - 1));
    m.overlay[2] = ".".repeat(w + 2);
    let r = validate(&p);
    let msgs: Vec<_> = r
        .errors
        .iter()
        .map(|i| format!("{} {}", i.path, i.message))
        .collect();
    assert!(msgs.iter().any(|m| m.contains("列，現在")), "{msgs:?}");
    assert!(msgs.iter().any(|m| m.contains("對到積木")), "{msgs:?}");
    assert!(msgs.iter().any(|m| m.contains("不在 legend")), "{msgs:?}");
    assert!(msgs.iter().any(|m| m.contains("overlay[2]")), "{msgs:?}");
}
