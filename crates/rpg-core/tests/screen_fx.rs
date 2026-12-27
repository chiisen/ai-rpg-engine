//! 畫面效果：震動、閃光、色調、天氣（issue #48）。

use rpg_core::{CutEvent, Engine};
use rpg_schema::model::{Step, WeatherKind};
use rpg_schema::{compile, template_project, validate};

fn engine() -> Engine {
    Engine::new(compile(&template_project(None)), 1)
}

#[test]
fn effects_become_cut_events_in_order() {
    let mut e = engine();
    e.cut_events.clear();
    e.run_script(vec![
        Step::Shake {
            power: None,
            seconds: None,
        },
        Step::Wait { seconds: 0.5 },
        Step::Flash {
            color: Some("red".into()),
            seconds: Some(0.2),
        },
    ]);
    assert!(
        matches!(e.cut_events[0], CutEvent::Shake { power, seconds } if power == 4.0 && seconds == 0.5)
    );
    assert!(matches!(e.cut_events[1], CutEvent::Wait { .. }));
    assert!(
        matches!(e.cut_events[2], CutEvent::Flash { color, .. } if color[0] == 1.0 && color[1] < 0.5)
    );
}

#[test]
fn tint_persists_across_maps_until_reset() {
    let mut e = engine();
    assert_eq!(e.current_tint(), None);
    e.run_script(vec![Step::Tint {
        tint: "night".into(),
        seconds: None,
    }]);
    let night = e.current_tint().expect("夜晚色調");
    e.run_script(vec![Step::Teleport {
        map: "forest_02".into(),
        spawn: "from_forest".into(),
    }]);
    assert_eq!(e.state.map, "forest_02");
    assert_eq!(e.current_tint(), Some(night), "換地圖還是夜晚");
    e.run_script(vec![Step::Tint {
        tint: "map".into(),
        seconds: None,
    }]);
    assert_eq!(e.current_tint(), None, "回到地圖自己的色調");
    e.run_script(vec![Step::Tint {
        tint: "#ff000080".into(),
        seconds: None,
    }]);
    let c = e.current_tint().unwrap();
    assert!((c[3] - 128.0 / 255.0).abs() < 1e-3);
}

#[test]
fn weather_override_only_on_current_map() {
    let mut e = engine();
    e.run_script(vec![Step::Weather {
        weather: WeatherKind::Rain,
    }]);
    assert_eq!(e.current_weather(), Some(WeatherKind::Rain));
    e.run_script(vec![Step::Teleport {
        map: "forest_02".into(),
        spawn: "from_forest".into(),
    }]);
    assert_eq!(
        e.current_weather(),
        Some(WeatherKind::Fog),
        "換地圖就用那張地圖自己的天氣"
    );
    e.run_script(vec![Step::Weather {
        weather: WeatherKind::None,
    }]);
    assert_eq!(e.current_weather(), None);
    // 存檔會記住
    let back = rpg_core::SaveState::from_json(&e.state.to_json()).unwrap();
    assert_eq!(back.weather, Some(("forest_02".into(), WeatherKind::None)));
}

#[test]
fn validation_rejects_bad_colors() {
    let mut p = template_project(None);
    let d = p.dialogues.get_mut("dlg_elder_idle").unwrap();
    d.choices[0].actions = vec![
        Step::Tint {
            tint: "purple-ish".into(),
            seconds: None,
        },
        Step::Flash {
            color: Some("#12".into()),
            seconds: Some(20.0),
        },
    ];
    p.maps.get_mut("village_01").unwrap().tint = Some("bogus".into());
    let r = validate(&p);
    let codes: Vec<_> = r.errors.iter().map(|i| i.path.clone()).collect();
    assert!(
        codes
            .iter()
            .any(|c| c.ends_with(".tint") && c.contains("dialogues")),
        "{codes:?}"
    );
    assert!(codes.iter().any(|c| c.ends_with(".color")), "{codes:?}");
    assert!(codes.iter().any(|c| c.ends_with(".seconds")), "{codes:?}");
    assert!(
        codes.iter().any(|c| c == "maps/village_01.tint"),
        "{codes:?}"
    );
}
