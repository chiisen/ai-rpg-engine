//! 專案音檔（issue #61）：列出 assets/audio、找出用到的音檔、list_assets 顯示。
use rpg_schema::assets::{list_assets, project_audio, used_audio};
use rpg_schema::template_project;

#[test]
fn audio_files_are_listed_and_used_ones_found() {
    let root = std::env::temp_dir().join(format!("rpg_audio_test_{}", std::process::id()));
    let dir = root.join("assets").join("audio");
    std::fs::create_dir_all(&dir).unwrap();
    for f in [
        "village.ogg",
        "wind.wav",
        "battle.ogg",
        "unused.ogg",
        "note.txt",
    ] {
        std::fs::write(dir.join(f), b"x").unwrap();
    }
    let mut p = template_project(None);
    let map = p.config.start.map.clone();
    let m = p.maps.get_mut(&map).unwrap();
    m.music = Some("village".into());
    m.ambient = Some("wind".into());

    let files = project_audio(&root);
    let names: Vec<&str> = files.iter().map(|f| f.0.as_str()).collect();
    assert_eq!(
        names,
        ["battle", "unused", "village", "wind"],
        "txt 不算音檔"
    );

    let avail: Vec<String> = names.iter().map(|s| s.to_string()).collect();
    let used = used_audio(&p, &avail);
    assert!(used.contains("village") && used.contains("wind") && used.contains("battle"));
    assert!(!used.contains("unused"));

    let l = list_assets(&p, Some(&root), "all");
    let wind = l.assets.iter().find(|a| a.name == "wind").unwrap();
    assert_eq!(wind.category, "ambient");
    assert!(wind.used);
    let unused = l.assets.iter().find(|a| a.name == "unused").unwrap();
    assert!(!unused.used);
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn no_dash_map_field_round_trips() {
    let mut p = template_project(None);
    let map = p.config.start.map.clone();
    p.maps.get_mut(&map).unwrap().no_dash = true;
    let text = rpg_schema::bundle(&p);
    let back = rpg_schema::unbundle(&text).unwrap();
    assert!(back.maps[&map].no_dash);
    assert!(rpg_schema::validate(&back).ok());
}
