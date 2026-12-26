//! 戰術格子戰鬥（issue #43）。

use rpg_core::tactics::{check_field, dist, Grid, MEMBER_MOVE};
use rpg_core::{Battle, BattlePhase, Engine, Input, Mode};
use rpg_schema::{compile, template_project};

fn engine() -> Engine {
    let mut e = Engine::new(compile(&template_project(None)), 5);
    e.state.player.max_hp = 999;
    e.state.player.hp = 999;
    e.state.player.attack = 60;
    e
}

fn battle(e: &Engine) -> &Battle {
    match &e.mode {
        Mode::Battle(b) => b,
        _ => panic!("不在戰鬥中：{:?}", e.mode),
    }
}

fn until(e: &mut Engine, phase: BattlePhase) {
    for _ in 0..80 {
        match &e.mode {
            Mode::Battle(b) if b.phase == phase => return,
            Mode::Battle(b) if b.phase == BattlePhase::Message => e.press(Input::Confirm),
            _ => panic!("等不到 {phase:?}"),
        }
    }
}

#[test]
fn training_battle_uses_the_grid() {
    let mut e = engine();
    e.start_battle("enc_training");
    let b = battle(&e);
    let g = b.grid.as_ref().expect("enc_training 是戰術戰鬥");
    assert_eq!((g.w, g.h), (10, 6));
    assert_eq!(g.foes.len(), 2);
    assert_eq!(g.members.len(), 1);
    until(&mut e, BattlePhase::Move);
    let g = battle(&e).grid.clone().unwrap();
    assert_eq!(g.reach[0], g.from, "能走的格子第一格是原地");
    assert!(g.reach.iter().all(|p| dist(*p, g.from) <= MEMBER_MOVE));
    // 往右一直按：游標停在走得到的範圍內
    for _ in 0..12 {
        e.press(Input::Right);
    }
    let g2 = battle(&e).grid.clone().unwrap();
    assert!(g2.reach.contains(&g2.cursor));
    // Esc 回原位
    e.press(Input::Cancel);
    assert_eq!(battle(&e).grid.as_ref().unwrap().cursor, g.from);
    // 原地確定：旁邊沒有怪，預設指令是防禦，攻擊會被擋下
    e.press(Input::Confirm);
    let b = battle(&e);
    assert_eq!(b.phase, BattlePhase::Command);
    assert_eq!(b.cursor, 3, "打不到時預設防禦");
    e.press(Input::Up);
    e.press(Input::Up);
    e.press(Input::Up);
    assert_eq!(battle(&e).cursor, 0);
    e.press(Input::Confirm);
    let b = battle(&e);
    assert_eq!(b.phase, BattlePhase::Message);
    assert!(b.messages.front().unwrap().contains("旁邊沒有敵人"));
    e.press(Input::Confirm);
    // 指令畫面按 Esc 可以重新移動
    e.press(Input::Cancel);
    assert_eq!(battle(&e).phase, BattlePhase::Move);
}

#[test]
fn foes_walk_closer_and_battle_can_be_won() {
    let mut e = engine();
    let won = e.state.battles_won;
    e.start_battle("enc_training");
    until(&mut e, BattlePhase::Move);
    let start: Vec<(i32, i32)> = battle(&e).grid.as_ref().unwrap().foes.clone();
    let me = battle(&e).grid.as_ref().unwrap().from;
    // 原地防禦一回合，怪會走過來
    e.press(Input::Cancel);
    e.press(Input::Confirm);
    e.press(Input::Confirm); // 防禦
    until(&mut e, BattlePhase::Move);
    let after = battle(&e).grid.as_ref().unwrap().foes.clone();
    let closer = start
        .iter()
        .zip(&after)
        .any(|(a, b)| dist(*b, me) < dist(*a, me));
    assert!(closer, "至少一隻怪靠近：{start:?} → {after:?}");
    // 照建議走、能打就打，一直按到結束
    for _ in 0..3000 {
        let Mode::Battle(b) = &e.mode else { break };
        let input = match b.phase {
            BattlePhase::Command if b.cursor != 0 && b.cursor != 3 => Input::Up,
            BattlePhase::Skills | BattlePhase::Items => Input::Cancel,
            _ => Input::Confirm,
        };
        e.press(input);
    }
    assert!(matches!(e.mode, Mode::Explore), "戰鬥要結束：{:?}", e.mode);
    assert_eq!(e.state.battles_won, won + 1);
}

#[test]
fn ranged_foe_and_forest_cover() {
    let p = template_project(None);
    let stump = p.enemies["stump"].clone();
    assert_eq!((stump.moves(), stump.range()), (1, 2));
    let field: Vec<String> = ["a.T.e", ".....", "....."]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let g = Grid::new(&field, 2, &[stump]);
    assert_eq!(g.members, vec![(0, 0), (0, 1)], "起始位置不夠就放旁邊");
    assert_eq!(g.foes, vec![(4, 0)]);
    assert!(g.cover((2, 0)) < 1.0);
    assert_eq!(g.cover((1, 0)), 1.0);
    // 樹林移動花 2 步
    let r = g.reachable((0, 2), 2, &Default::default());
    assert!(r.contains(&(2, 2)));
    let r = g.reachable((1, 0), 1, &Default::default());
    assert!(!r.contains(&(2, 0)), "走一步進不了樹林");
}

#[test]
fn field_validation() {
    let rows = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert!(check_field(&rows(&["a..e", "....", "...."])).is_empty());
    assert!(
        !check_field(&rows(&["a..x", "....", "...."])).is_empty(),
        "不認得的字元"
    );
    assert!(
        !check_field(&rows(&["a#.e", ".#..", ".#.."])).is_empty(),
        "被岩石隔開"
    );
    assert!(
        !check_field(&rows(&["a..e", "...", "...."])).is_empty(),
        "列長不一"
    );
    assert!(
        !check_field(&rows(&["....", "....", "...."])).is_empty(),
        "沒有起始位置"
    );
}

#[test]
fn turn_battles_have_no_grid() {
    let mut e = engine();
    e.start_battle("enc_forest_slime");
    let b = battle(&e);
    assert!(b.grid.is_none());
    until(&mut e, BattlePhase::Command);
}

#[test]
fn random_presses_keep_the_field_sane() {
    let inputs = [
        Input::Up,
        Input::Down,
        Input::Left,
        Input::Right,
        Input::Confirm,
        Input::Confirm,
        Input::Cancel,
    ];
    for seed in 1..=20u64 {
        let mut e = Engine::new(compile(&template_project(None)), seed);
        e.start_battle("enc_training");
        let mut x = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        for _ in 0..3000 {
            x = x
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            e.press(inputs[(x >> 33) as usize % inputs.len()]);
            let bad = rpg_core::invariants::check(&e);
            assert!(bad.is_empty(), "種子 {seed}：{bad:?}");
            if !matches!(e.mode, Mode::Battle(_)) {
                break;
            }
        }
    }
}

#[test]
fn mouse_clicks_become_inputs() {
    use rpg_core::battle::{click_inputs, BattleClick};
    let mut e = engine();
    e.start_battle("enc_training");
    until(&mut e, BattlePhase::Move);
    let press_all = |e: &mut Engine, v: Vec<Input>| {
        assert!(!v.is_empty());
        for i in v {
            e.press(i);
        }
    };
    // 點走不到的格子：沒有動作
    assert!(click_inputs(&e, BattleClick::Cell((9, 5))).is_empty());
    // 點走得到的最遠一格：走過去，進入選指令
    let far = *battle(&e).grid.as_ref().unwrap().reach.last().unwrap();
    let v = click_inputs(&e, BattleClick::Cell(far));
    press_all(&mut e, v);
    let b = battle(&e);
    assert_eq!(b.phase, BattlePhase::Command);
    assert_eq!(b.grid.as_ref().unwrap().members[0], far);
    // 點「防禦」那一列
    let v = click_inputs(&e, BattleClick::Row(3));
    press_all(&mut e, v);
    assert!(battle(&e).guarding(0) || battle(&e).phase == BattlePhase::Message);
    // 一路點到能打到怪：每回合點建議的格子，旁邊有怪就點那隻怪
    for _ in 0..400 {
        let Mode::Battle(b) = &e.mode else { break };
        let v = match b.phase {
            BattlePhase::Move => {
                let g = b.grid.as_ref().unwrap();
                let c = b.suggest_move(&e, b.actor).unwrap_or(g.from);
                click_inputs(&e, BattleClick::Cell(c))
            }
            BattlePhase::Command => {
                let near = b.foes_in_reach(b.actor, 1);
                match near.first() {
                    Some(&k) => {
                        let p = b.grid.as_ref().unwrap().foes[k];
                        let hp = b.enemies[k].hp;
                        let v = click_inputs(&e, BattleClick::Cell(p));
                        press_all(&mut e, v);
                        if let Mode::Battle(b) = &e.mode {
                            assert!(b.enemies[k].hp < hp, "點旁邊的怪就打它");
                        }
                        continue;
                    }
                    None => click_inputs(&e, BattleClick::Row(3)),
                }
            }
            _ => vec![Input::Confirm],
        };
        press_all(&mut e, v);
    }
    assert!(matches!(e.mode, Mode::Explore), "用滑鼠也能打完");
}
