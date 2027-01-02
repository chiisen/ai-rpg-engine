//! 無頭測試：用固定亂數種子跑完範例遊戲的整條流程。

use rpg_core::*;
use rpg_schema::model::QuestState;
use rpg_schema::{compile, template_project};

fn engine(seed: u64) -> Engine {
    Engine::new(compile(&template_project(None)), seed)
}

fn fight(e: &mut Engine) {
    let mut guard = 0;
    while let Mode::Battle(b) = &e.mode {
        guard += 1;
        assert!(guard < 500, "戰鬥沒有結束");
        match b.phase {
            BattlePhase::Command => {
                // 確保游標在「攻擊」
                let c = b.cursor;
                for _ in 0..c {
                    e.press(Input::Up);
                }
                e.press(Input::Confirm);
            }
            _ => e.press(Input::Confirm),
        }
    }
}

fn finish_dialogue(e: &mut Engine) {
    let mut guard = 0;
    while matches!(e.mode, Mode::Dialogue(_)) {
        guard += 1;
        assert!(guard < 100, "對話沒有結束");
        e.press(Input::Confirm);
    }
}

fn walk(e: &mut Engine, x: i32, y: i32) {
    let mut guard = 0;
    let map = e.state.map.clone();
    loop {
        if e.state.map != map {
            return;
        }
        guard += 1;
        assert!(guard < 2000, "走不到 ({x},{y})");
        fight(e);
        if (e.state.x, e.state.y) == (x, y) {
            return;
        }
        let path = e
            .path_to(x, y)
            .unwrap_or_else(|| panic!("找不到路到 ({x},{y})，目前在 {:?}", (e.state.x, e.state.y)));
        e.press(path[0]);
    }
}

fn talk(e: &mut Engine, face: Input) {
    e.press(face);
    e.press(Input::Confirm);
}

#[test]
fn slime_quest_full_flow() {
    let mut e = engine(42);
    assert_eq!(e.state.map, "village_01");
    assert_eq!((e.state.x, e.state.y), (7, 5));

    // 關卡擋住出口
    assert!(!e.passable(7, 6));

    // 1. 跟村長接任務
    walk(&mut e, 5, 2);
    talk(&mut e, Input::Up);
    assert!(matches!(e.mode, Mode::Dialogue(_)), "應該進入對話");
    let (speaker, text) = e.dialogue_line().unwrap();
    assert_eq!(speaker.as_deref(), Some("村長"));
    assert!(text.contains("勇者"), "{{player}} 應該被代入：{text}");
    while !e.dialogue_showing_choices() {
        e.press(Input::Confirm);
    }
    e.press(Input::Confirm); // 交給我吧！
    assert_eq!(e.quest_state("q_slime"), QuestState::Active);
    assert_eq!(e.item_count("potion_hp"), 3);

    // 再說一次是進行中的對話
    talk(&mut e, Input::Up);
    finish_dialogue(&mut e);

    // 2. 開寶箱拿鐵劍
    walk(&mut e, 10, 2);
    talk(&mut e, Input::Up);
    assert_eq!(e.item_count("sword_iron"), 1);
    talk(&mut e, Input::Up);
    assert_eq!(e.item_count("sword_iron"), 1, "寶箱不能開兩次");

    // 3. 選單裝備鐵劍
    let base_attack = e.total_attack();
    e.press(Input::Cancel);
    assert!(matches!(e.mode, Mode::Menu(_)));
    let idx = e
        .inventory_list()
        .iter()
        .position(|(id, _, _, _)| id == "sword_iron")
        .unwrap();
    for _ in 0..idx {
        e.press(Input::Down);
    }
    e.press(Input::Confirm);
    // 先跳出確認框，還沒裝備
    assert!(matches!(&e.mode, Mode::Menu(m) if m.confirm.is_some()));
    assert_eq!(e.state.player.weapon, None);
    e.press(Input::Confirm);
    e.press(Input::Cancel);
    assert_eq!(e.state.player.weapon.as_deref(), Some("sword_iron"));
    assert_eq!(e.total_attack(), base_attack + 8);

    // 4. 關卡打開，出村進森林
    assert!(e.passable(7, 6));
    walk(&mut e, 7, 7);
    assert_eq!(e.state.map, "forest_01");
    assert_eq!((e.state.x, e.state.y), (5, 6));

    // 5. 在高草叢來回走，直到打倒 3 隻史萊姆
    let mut guard = 0;
    while e.quest_state("q_slime") != QuestState::Ready {
        guard += 1;
        assert!(guard < 400, "遇不到足夠的史萊姆");
        walk(&mut e, 3, 2);
        walk(&mut e, 4, 2);
        if e.state.player.hp < 25 {
            e.state.player.hp = e.state.player.max_hp; // 測試只驗證流程，不驗證平衡
        }
    }
    // 一場可能同時出現兩隻史萊姆，所以至少打兩場
    assert!(e.state.battles_won >= 2);

    // 6. 回村回報
    walk(&mut e, 5, 7);
    assert_eq!(e.state.map, "village_01");
    let gold_before = e.state.player.gold;
    walk(&mut e, 5, 2);
    talk(&mut e, Input::Up);
    finish_dialogue(&mut e);
    assert_eq!(e.quest_state("q_slime"), QuestState::Done);
    // 任務完成演出：播放器顯示後清掉
    let c = e.celebration.take().expect("任務完成要有演出");
    assert!(!c.rewards.is_empty(), "演出要列出獎勵");
    assert_eq!(e.state.player.gold, gold_before + 50);
    assert!(e.state.player.level >= 2, "打 3 隻史萊姆加任務經驗應該升級");

    // 完成後村長回到自己的 talk
    talk(&mut e, Input::Up);
    let (_, text) = e.dialogue_line().unwrap();
    assert!(text.contains("恢復平靜"));
    finish_dialogue(&mut e);

    // 存檔讀檔
    let json = e.state.to_json();
    let save = SaveState::from_json(&json).unwrap();
    let e2 = Engine::from_save(compile(&template_project(None)), save, 1);
    assert_eq!(e2.quest_state("q_slime"), QuestState::Done);
    assert_eq!(e2.state.map, "village_01");
}

#[test]
fn hot_reload_keeps_state_and_fixes_position() {
    let mut e = engine(7);
    walk(&mut e, 10, 2);
    talk(&mut e, Input::Up);
    let mut p = template_project(None);
    // 把玩家站的格子改成水，重載後應被移到可通行的位置
    let m = p.maps.get_mut("village_01").unwrap();
    let mut row: Vec<char> = m.grid[2].chars().collect();
    row[10] = '~';
    m.grid[2] = row.into_iter().collect();
    e.reload(compile(&p));
    assert_eq!(e.item_count("sword_iron"), 1);
    assert!(e.passable(e.state.x, e.state.y));
    // 地圖被刪除時回到起點
    p.maps.remove("forest_01");
    e.state.map = "forest_01".into();
    e.reload(compile(&p));
    assert_eq!(e.state.map, "village_01");
}

#[test]
fn losing_sends_you_home() {
    let mut e = engine(3);
    e.state.player.hp = 1;
    e.state.player.gold = 40;
    e.state.quests.clear();
    // 直接觸發一場戰鬥
    let mut p = template_project(None);
    p.quests.clear();
    let g = compile(&p);
    e.reload(g);
    walk(&mut e, 10, 2);
    talk(&mut e, Input::Up);
    walk(&mut e, 7, 7);
    let mut guard = 0;
    while e.state.map == "forest_01" {
        guard += 1;
        assert!(guard < 400);
        walk(&mut e, 3, 2);
        if e.state.map != "forest_01" {
            break;
        }
        walk(&mut e, 4, 2);
    }
    assert_eq!(e.state.map, "village_01");
    assert_eq!(e.state.player.gold, 20);
    assert_eq!(e.state.player.hp, e.state.player.max_hp);
}

#[test]
fn market_neighbor_shop_inn_sign_save() {
    let mut e = engine(7);
    // 出生點 (7,5)，往東走出村子邊緣
    walk(&mut e, 13, 5);
    e.press(Input::Right);
    assert_eq!(e.state.map, "meadow_01");
    assert_eq!((e.state.x, e.state.y), (0, 5));
    assert!(e.last_move.is_some_and(|m| m.seamless));
    // 第一次進市集會播過場：旅人走過來打招呼
    assert!(matches!(e.mode, Mode::Dialogue(_)), "應該在播過場對話");
    assert!(!e.cut_events.is_empty(), "過場有畫面事件");
    finish_dialogue(&mut e);
    assert!(matches!(e.mode, Mode::Explore));
    // 往西走回去
    e.press(Input::Left);
    assert_eq!(e.state.map, "village_01");
    assert_eq!((e.state.x, e.state.y), (13, 5));
    e.press(Input::Right);

    // 告示牌在 (1,4)：站在 (1,5) 面朝上
    walk(&mut e, 1, 5);
    e.press(Input::Up);
    e.press(Input::Confirm);
    let Mode::Message(m) = &e.mode else {
        panic!("告示牌沒有打開：{:?}", e.mode)
    };
    assert!(m.text.contains("小市集"));
    e.press(Input::Confirm);
    assert!(matches!(e.mode, Mode::Explore));

    // 商店在 (4,1)：站 (4,2) 面朝上，買一瓶藥水
    let gold = e.state.player.gold;
    walk(&mut e, 4, 2);
    e.press(Input::Up);
    e.press(Input::Confirm);
    assert!(matches!(e.mode, Mode::Shop(_)));
    let potions = e.item_count("potion_hp");
    e.press(Input::Confirm);
    let owned = format!("（持有 {potions}）");
    assert!(
        matches!(&e.mode, Mode::Shop(v) if v.confirm.as_ref().is_some_and(|c| c.text.ends_with(&owned))),
        "確認框要有持有數量"
    );
    // 確認框選「否」不會買
    e.press(Input::Down);
    e.press(Input::Confirm);
    assert_eq!(e.item_count("potion_hp"), potions);
    e.press(Input::Confirm);
    e.press(Input::Confirm);
    assert_eq!(e.item_count("potion_hp"), potions + 1);
    let bought = format!("買了【治療藥水】。（持有 {}）", potions + 1);
    assert_eq!(e.toasts.last().unwrap().text, bought);
    let price = e.price_of("potion_hp");
    assert_eq!(e.state.player.gold, gold - price);
    // 切到賣出分頁，賣掉一瓶
    e.press(Input::Right);
    let list = e.shop_list();
    let idx = list.iter().position(|r| r.0 == "potion_hp").unwrap();
    for _ in 0..idx {
        e.press(Input::Down);
    }
    e.press(Input::Confirm);
    e.press(Input::Confirm);
    assert_eq!(e.item_count("potion_hp"), potions);
    assert_eq!(e.state.player.gold, gold - price + price / 2);
    let sold = format!("（持有 {potions}）");
    assert!(e.toasts.last().unwrap().text.ends_with(&sold));
    e.press(Input::Cancel);
    assert!(matches!(e.mode, Mode::Explore));

    // 測試用的金幣寶箱在 (10,1)
    let gold = e.state.player.gold;
    walk(&mut e, 10, 2);
    e.press(Input::Up);
    e.press(Input::Confirm);
    assert_eq!(e.state.player.gold, gold + 1000);

    // 旅館在 (9,1)：受傷後住一晚
    e.state.player.hp = 1;
    let gold = e.state.player.gold;
    walk(&mut e, 9, 2);
    e.press(Input::Up);
    e.press(Input::Confirm);
    assert!(matches!(e.mode, Mode::Message(_)));
    e.press(Input::Confirm);
    // 住一晚要再確認一次
    assert!(matches!(&e.mode, Mode::Message(m) if m.confirm.is_some()));
    assert_eq!(e.state.player.gold, gold);
    e.press(Input::Confirm);
    assert_eq!(e.state.player.hp, e.state.player.max_hp);
    assert_eq!(e.state.player.gold, gold - 10);

    // 存檔點在 (5,6)
    e.state.player.hp = 1;
    walk(&mut e, 5, 5);
    e.press(Input::Down);
    e.press(Input::Confirm);
    e.press(Input::Confirm);
    assert!(!e.save_requested, "存檔要再確認一次");
    e.press(Input::Confirm);
    assert!(e.save_requested);
    assert_eq!(e.state.player.hp, e.state.player.max_hp);
}

#[test]
fn inn_without_gold() {
    let mut e = engine(1);
    walk(&mut e, 13, 5);
    e.press(Input::Right);
    finish_dialogue(&mut e);
    e.state.player.gold = 3;
    e.state.player.hp = 1;
    walk(&mut e, 9, 2);
    e.press(Input::Up);
    e.press(Input::Confirm);
    e.press(Input::Confirm);
    assert_eq!(e.state.player.hp, 1);
    assert_eq!(e.state.player.gold, 3);
}

#[test]
fn sound_events() {
    let mut e = engine(3);
    // 開寶箱：鐵劍寶箱在 (10,1)，站在 (10,2) 面朝上
    walk(&mut e, 10, 2);
    e.sounds.clear();
    e.press(Input::Up);
    e.press(Input::Confirm);
    assert!(e.sounds.contains(&"chest".to_string()), "{:?}", e.sounds);
    e.sounds.clear();
    e.press(Input::Cancel); // 開選單
    e.press(Input::Down);
    assert!(e.sounds.contains(&"cursor".to_string()), "{:?}", e.sounds);
}
