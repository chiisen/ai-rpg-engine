//! 顯示圖片、CG 與標題卡（issue #49）。

use rpg_core::{CutEvent, Engine};
use rpg_schema::model::{PictureFit, Step};
use rpg_schema::{compile, template_project, used_images, validate};

fn engine() -> Engine {
    Engine::new(compile(&template_project(None)), 1)
}

fn show(id: &str, image: Option<&str>, text: Option<&str>) -> Step {
    Step::ShowPicture {
        id: id.into(),
        image: image.map(Into::into),
        text: text.map(Into::into),
        x: None,
        y: None,
        scale: None,
        opacity: None,
        fit: Some(PictureFit::Cover),
        seconds: None,
    }
}

#[test]
fn show_move_hide() {
    let mut e = engine();
    e.cut_events.clear();
    e.run_script(vec![
        show("cg", Some("cg_sunset"), None),
        Step::MovePicture {
            id: "cg".into(),
            x: Some(100.0),
            y: None,
            scale: Some(2.0),
            opacity: Some(0.5),
            seconds: None,
        },
    ]);
    let p = &e.state.pictures["cg"];
    assert_eq!((p.x, p.y, p.scale, p.opacity), (100.0, 180.0, 2.0, 0.5));
    assert_eq!(e.cut_events.len(), 2);
    assert!(
        matches!(&e.cut_events[1], CutEvent::Picture { to: Some(_), seconds, .. } if *seconds == 0.6)
    );
    // 存檔記住
    let back = rpg_core::SaveState::from_json(&e.state.to_json()).unwrap();
    assert_eq!(back.pictures["cg"], *p);
    e.run_script(vec![
        show("card", None, Some("第一章")),
        Step::HidePicture {
            id: "all".into(),
            seconds: None,
        },
    ]);
    assert!(e.state.pictures.is_empty());
    let hides = e
        .cut_events
        .iter()
        .filter(|c| matches!(c, CutEvent::Picture { to: None, .. }))
        .count();
    assert_eq!(hides, 2);
}

#[test]
fn move_unknown_picture_does_nothing() {
    let mut e = engine();
    e.cut_events.clear();
    e.run_script(vec![Step::MovePicture {
        id: "nope".into(),
        x: Some(1.0),
        y: None,
        scale: None,
        opacity: None,
        seconds: None,
    }]);
    assert!(e.cut_events.is_empty());
}

#[test]
fn validation_and_export_list() {
    let mut p = template_project(None);
    let d = p.dialogues.get_mut("dlg_elder_idle").unwrap();
    d.choices[0].actions = vec![
        show("cg", Some("cg_sunset"), Some("兩個都給")),
        show("", None, None),
    ];
    let r = validate(&p);
    let paths: Vec<_> = r.errors.iter().map(|i| i.path.clone()).collect();
    assert!(paths.iter().any(|x| x.ends_with("do[0]")), "{paths:?}");
    assert!(paths.iter().any(|x| x.ends_with("do[1].id")), "{paths:?}");
    // 匯出時要打包 show_picture 用到的圖
    assert!(used_images(&p).contains("cg_sunset"));
}
