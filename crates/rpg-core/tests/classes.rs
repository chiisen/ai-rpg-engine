//! 職業與裝備欄位（issue #55）。

use rpg_core::{Engine, Input, Mode, SaveState};
use rpg_schema::model::{ClassGrowth, EquipSlot, SkillLearn};
use rpg_schema::{compile, template_project, validate};

#[test]
fn shield_goes_to_its_own_slot() {
    let p = template_project(None);
    let mut e = Engine::new(compile(&p), 1);
    e.add_item("wooden_shield", 1);
    e.add_item("leather_armor", 1);
    let d0 = e.defense_of(0);
    e.use_item("wooden_shield", false);
    e.use_item("leather_armor", false);
    assert_eq!(e.equipped(0, EquipSlot::Shield), Some("wooden_shield"));
    assert_eq!(e.equipped(0, EquipSlot::Body), Some("leather_armor"));
    assert_eq!(e.defense_of(0), d0 + 2 + 3, "兩件都算");
    // 存檔記住，讀回來一樣
    let back = SaveState::from_json(&e.state.to_json()).unwrap();
    assert_eq!(
        back.player.gear.get("shield").map(String::as_str),
        Some("wooden_shield")
    );
    // 丟掉就自動卸下
    e.remove_item("wooden_shield", 1);
    assert_eq!(e.equipped(0, EquipSlot::Shield), None);
}

#[test]
fn class_limits_equipment() {
    let p = template_project(None);
    let mut e = Engine::new(compile(&p), 1);
    e.join_party("lina");
    e.add_item("sword_iron", 1);
    let msg = e
        .use_item_on("sword_iron", false, Some(1))
        .unwrap_or_default();
    assert!(msg.contains("不能裝備"), "魔法師不能拿劍：{msg}");
    assert_eq!(e.equipped(1, EquipSlot::Weapon), None);
    let msg = e
        .use_item_on("sword_iron", false, Some(0))
        .unwrap_or_default();
    assert!(msg.contains("裝備了"), "{msg}");
}

#[test]
fn worn_item_names_its_wearer() {
    let p = template_project(None);
    let mut e = Engine::new(compile(&p), 1);
    e.join_party("lina");
    e.add_item("sword_iron", 1);
    e.use_item_on("sword_iron", false, Some(0));
    assert_eq!(e.wearers("sword_iron"), vec![0]);
    // 選單切到莉娜，對鐵劍按確定：說在誰身上，不跳確認框
    e.press(Input::Cancel);
    e.press(Input::Right);
    let row = e.inventory_list_of(1);
    let idx = row.iter().position(|r| r.0 == "sword_iron").unwrap();
    assert!(!row[idx].3, "莉娜沒有裝備鐵劍");
    for _ in 0..idx {
        e.press(Input::Down);
    }
    e.press(Input::Confirm);
    assert!(matches!(&e.mode, Mode::Menu(m) if m.confirm.is_none()));
    assert_eq!(e.toasts.last().unwrap().text, "鐵劍由勇者裝備中。");
    // 多一把時恢復成職業限制的提示
    e.add_item("sword_iron", 1);
    let msg = e.use_item_on("sword_iron", false, Some(1)).unwrap();
    assert_eq!(msg, "莉娜不能裝備鐵劍。");
    // 兩人都能穿的皮甲：只有一件時不能搶，多一件就能裝
    e.add_item("leather_armor", 1);
    e.use_item_on("leather_armor", false, Some(0));
    let msg = e.use_item_on("leather_armor", false, Some(1)).unwrap();
    assert_eq!(msg, "皮甲由勇者裝備中。");
    e.add_item("leather_armor", 1);
    e.use_item_on("leather_armor", false, Some(1));
    assert_eq!(e.wearers("leather_armor"), vec![0, 1]);
}

#[test]
fn class_growth_and_skills() {
    let mut p = template_project(None);
    let c = p.config.classes.get_mut("swordsman").unwrap();
    c.growth = Some(ClassGrowth {
        attack: Some(7),
        ..Default::default()
    });
    c.skills.push(SkillLearn {
        skill: "heal".into(),
        level: 2,
    });
    assert!(validate(&p).ok());
    let mut e = Engine::new(compile(&p), 1);
    let atk = e.state.player.attack;
    let need = p.config.growth.exp_per_level;
    let msgs = e.gain_exp_of(0, need);
    assert_eq!(e.state.player.attack, atk + 7, "職業的成長");
    assert!(
        msgs.iter().any(|m| m.contains("治療")),
        "職業技能 2 級學會：{msgs:?}"
    );
    assert!(e.skills_of(0).iter().any(|(id, _)| id == "heal"));
}

#[test]
fn validation_catches_unknown_class_and_bad_slot() {
    let mut p = template_project(None);
    p.config.player.class = Some("ninja".into());
    p.items.get_mut("potion_hp").unwrap().slot = Some(EquipSlot::Head);
    let r = validate(&p);
    let paths: Vec<_> = r.errors.iter().map(|i| i.path.clone()).collect();
    assert!(
        paths.iter().any(|x| x == "project.player.class"),
        "{paths:?}"
    );
    assert!(
        paths.iter().any(|x| x.ends_with("potion_hp.slot")),
        "{paths:?}"
    );
}
