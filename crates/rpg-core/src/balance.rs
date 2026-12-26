//! 數值平衡檢查：用和戰鬥相同的傷害公式，模擬各等級、各種裝備打每隻怪的結果。

use serde::Serialize;

use rpg_schema::model::ItemKind;
use rpg_schema::{CompiledGame, Project};

use crate::battle::damage;
use crate::Rng;

/// 每個組合模擬幾場。
const FIGHTS: u32 = 300;
/// 一場最多打幾回合（超過算平手）。
const MAX_ROUNDS: u32 = 60;

#[derive(Debug, Clone, Serialize)]
pub struct Fight {
    pub enemy: String,
    pub level: u32,
    /// 裝備：none（沒裝備）或 best（專案裡攻擊、防禦最高的武器與防具）。
    pub gear: &'static str,
    pub win_rate: f64,
    pub avg_rounds: f64,
    /// 贏的時候平均損失的 HP。
    pub avg_hp_lost: f64,
    /// 平均損失佔最大 HP 的比例。
    pub hp_lost_ratio: f64,
    pub player_damage: [i64; 2],
    pub enemy_damage: [i64; 2],
}

#[derive(Debug, Clone, Serialize)]
pub struct EnemyReport {
    pub id: String,
    pub name: String,
    pub hp: i64,
    pub attack: i64,
    pub defense: i64,
    pub exp: i64,
    pub gold: i64,
    /// 出現在哪些地圖的遇敵區。
    pub maps: Vec<String>,
    /// 穿最佳裝備時，勝率 ≥ 90% 且平均損血 ≤ 50% 的最低等級；None 代表 20 級內都達不到。
    pub recommended_level: Option<u32>,
    pub fights: Vec<Fight>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MapReport {
    pub map: String,
    pub enemies: Vec<String>,
    /// 這張地圖所有怪的建議等級中最高的。
    pub recommended_level: Option<u32>,
    /// 從 1 級練到建議等級，只打這張地圖的怪，大約要打幾場。
    pub battles_to_reach: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Warning {
    pub code: &'static str,
    pub enemy: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct BalanceReport {
    pub formula: &'static str,
    pub best_weapon: Option<String>,
    pub best_armor: Option<String>,
    /// 各等級升到下一級需要的經驗。
    pub exp_to_next: Vec<(u32, i64)>,
    pub enemies: Vec<EnemyReport>,
    pub maps: Vec<MapReport>,
    pub warnings: Vec<Warning>,
}

#[derive(Clone, Copy)]
struct Stats {
    hp: i64,
    atk: i64,
    def: i64,
}

fn player_at(p: &Project, level: u32, bonus: (i64, i64)) -> Stats {
    let base = &p.config.player;
    let g = &p.config.growth;
    let up = level.saturating_sub(base.level.max(1)) as i64;
    Stats {
        hp: base.hp + g.hp * up,
        atk: base.attack + g.attack * up + bonus.0,
        def: base.defense + g.defense * up + bonus.1,
    }
}

fn range(atk: i64, def: i64) -> [i64; 2] {
    let base = (atk as f64 - def as f64).max(1.0);
    [
        ((base * 0.9).round() as i64).max(1),
        ((base * 1.1).round() as i64).max(1),
    ]
}

fn simulate(me: Stats, foe: Stats, seed: u64) -> (f64, f64, f64) {
    let mut rng = Rng::new(seed);
    let (mut wins, mut rounds, mut lost) = (0u32, 0u64, 0i64);
    for _ in 0..FIGHTS {
        let (mut hp, mut ehp) = (me.hp, foe.hp);
        let mut r = 0;
        while r < MAX_ROUNDS {
            r += 1;
            ehp -= damage(&mut rng, me.atk, 1.0, foe.def);
            if ehp <= 0 {
                break;
            }
            hp -= damage(&mut rng, foe.atk, 1.0, me.def);
            if hp <= 0 {
                break;
            }
        }
        rounds += r as u64;
        if ehp <= 0 {
            wins += 1;
            lost += me.hp - hp;
        }
    }
    let win_rate = wins as f64 / FIGHTS as f64;
    let avg_lost = if wins > 0 {
        lost as f64 / wins as f64
    } else {
        me.hp as f64
    };
    (win_rate, rounds as f64 / FIGHTS as f64, avg_lost)
}

fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

/// 產生報告。`levels` 是要列出的等級，空的就用 1、3、5、10。
pub fn report(game: &CompiledGame, levels: &[u32]) -> BalanceReport {
    let p = &game.project;
    let levels: Vec<u32> = if levels.is_empty() {
        vec![1, 3, 5, 10]
    } else {
        levels.iter().map(|l| (*l).clamp(1, 99)).collect()
    };
    let best = |kind: ItemKind, f: fn(&rpg_schema::model::Item) -> i64| {
        p.items
            .values()
            .filter(|i| i.kind == kind)
            .max_by_key(|i| f(i))
            .map(|i| (i.id.clone(), f(i)))
    };
    let weapon = best(ItemKind::Weapon, |i| i.attack);
    let armor = best(ItemKind::Armor, |i| i.defense);
    let best_bonus = (
        weapon.as_ref().map_or(0, |w| w.1),
        armor.as_ref().map_or(0, |a| a.1),
    );
    let exp_per = p.config.growth.exp_per_level.max(1);
    let exp_needed = |from: u32, to: u32| -> i64 { (from..to).map(|l| exp_per * l as i64).sum() };

    // 每隻怪出現在哪些地圖
    let mut enemy_maps: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    let mut map_enemies: Vec<(String, Vec<String>)> = Vec::new();
    for (mid, m) in &game.maps {
        let mut list: Vec<String> = Vec::new();
        for z in &m.zones {
            for enc in &z.encounters {
                if let Some(e) = p.encounters.get(enc).and_then(|e| e.enemies.first()) {
                    if !list.contains(e) {
                        list.push(e.clone());
                    }
                }
            }
        }
        for e in &list {
            enemy_maps.entry(e.clone()).or_default().push(mid.clone());
        }
        if !list.is_empty() {
            map_enemies.push((mid.clone(), list));
        }
    }

    let mut enemies = Vec::new();
    let mut warnings = Vec::new();
    for (i, e) in p.enemies.values().enumerate() {
        let foe = Stats {
            hp: e.hp,
            atk: e.attack,
            def: e.defense,
        };
        let seed = 1000 + i as u64;
        let fight = |level: u32, gear: &'static str| {
            let bonus = if gear == "best" { best_bonus } else { (0, 0) };
            let me = player_at(p, level, bonus);
            let (w, r, l) = simulate(me, foe, seed + level as u64);
            Fight {
                enemy: e.id.clone(),
                level,
                gear,
                win_rate: round2(w),
                avg_rounds: round2(r),
                avg_hp_lost: round2(l),
                hp_lost_ratio: round2(l / me.hp.max(1) as f64),
                player_damage: range(me.atk, foe.def),
                enemy_damage: range(foe.atk, me.def),
            }
        };
        let mut fights = Vec::new();
        for &l in &levels {
            fights.push(fight(l, "none"));
            if best_bonus != (0, 0) {
                fights.push(fight(l, "best"));
            }
        }
        let gear = if best_bonus != (0, 0) { "best" } else { "none" };
        let recommended = (1..=20).find(|&l| {
            let f = fight(l, gear);
            f.win_rate >= 0.9 && f.hp_lost_ratio <= 0.5
        });

        let lv1 = player_at(p, 1, best_bonus);
        let lv1_bare = player_at(p, 1, (0, 0));
        let warn = |code, message: String| Warning {
            code,
            enemy: e.id.clone(),
            message,
        };
        if range(foe.atk, lv1_bare.def)[1] >= lv1_bare.hp {
            warnings.push(warn(
                "one_hit",
                format!("{} 一擊就能打倒 1 級沒裝備的玩家", e.name),
            ));
        }
        if range(lv1.atk, foe.def)[1] <= 1 {
            warnings.push(warn(
                "no_damage",
                format!("1 級穿最佳裝備打 {} 只有 1 點傷害，幾乎打不動", e.name),
            ));
        }
        let f1 = fight(1, gear);
        if f1.avg_rounds > 10.0 && f1.win_rate > 0.0 {
            warnings.push(warn(
                "too_long",
                format!(
                    "1 級打 {} 平均要 {} 回合，戰鬥會拖很久",
                    e.name, f1.avg_rounds
                ),
            ));
        }
        if recommended.is_none() {
            warnings.push(warn(
                "unwinnable",
                format!("{} 練到 20 級穿最佳裝備還是很難打贏", e.name),
            ));
        }
        if e.exp == 0 && enemy_maps.contains_key(&e.id) {
            warnings.push(warn(
                "no_exp",
                format!("{} 打贏沒有經驗值，玩家無法靠它升級", e.name),
            ));
        }
        enemies.push(EnemyReport {
            id: e.id.clone(),
            name: e.name.clone(),
            hp: e.hp,
            attack: e.attack,
            defense: e.defense,
            exp: e.exp,
            gold: e.gold,
            maps: enemy_maps.get(&e.id).cloned().unwrap_or_default(),
            recommended_level: recommended,
            fights,
        });
    }

    let maps = map_enemies
        .into_iter()
        .map(|(map, list)| {
            let recs: Vec<Option<u32>> = list
                .iter()
                .map(|id| {
                    enemies
                        .iter()
                        .find(|e| &e.id == id)
                        .and_then(|e| e.recommended_level)
                })
                .collect();
            let recommended = if recs.iter().any(Option::is_none) {
                None
            } else {
                recs.iter().flatten().max().copied()
            };
            let avg_exp = list
                .iter()
                .filter_map(|id| p.enemies.get(id))
                .map(|e| e.exp)
                .sum::<i64>() as f64
                / list.len().max(1) as f64;
            let start = p.config.player.level.max(1);
            let battles_to_reach = recommended.and_then(|l| {
                let need = exp_needed(start, l.max(start));
                if need == 0 {
                    Some(0)
                } else if avg_exp > 0.0 {
                    Some((need as f64 / avg_exp).ceil() as u32)
                } else {
                    None
                }
            });
            MapReport {
                map,
                enemies: list,
                recommended_level: recommended,
                battles_to_reach,
            }
        })
        .collect();

    BalanceReport {
        formula:
            "傷害 = max(1, round(max(1, 攻擊 − 防禦) × 0.9～1.1))；玩家先攻；不使用道具、不逃跑",
        best_weapon: weapon.map(|w| w.0),
        best_armor: armor.map(|a| a.0),
        exp_to_next: (1..=10).map(|l| (l, exp_per * l as i64)).collect(),
        enemies,
        maps,
        warnings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rpg_schema::{compile, template_project};

    #[test]
    fn template_is_beatable() {
        let g = compile(&template_project(None));
        let r = report(&g, &[]);
        let slime = r
            .enemies
            .iter()
            .find(|e| e.id == "slime_green")
            .expect("範例有史萊姆");
        assert!(
            slime.recommended_level.is_some_and(|l| l <= 3),
            "{:?}",
            slime.recommended_level
        );
        assert!(slime.maps.contains(&"forest_01".to_string()));
        let lv1 = slime.fights.iter().find(|f| f.level == 1).unwrap();
        assert!(lv1.win_rate > 0.9, "{lv1:?}");
        assert!(
            r.warnings.iter().all(|w| w.code != "unwinnable"),
            "{:?}",
            r.warnings
        );
        assert!(r.maps.iter().any(|m| m.map == "forest_01"));
    }

    #[test]
    fn warns_on_impossible_enemy() {
        let mut p = template_project(None);
        let s = p.enemies.get_mut("slime_green").unwrap();
        s.attack = 500;
        s.defense = 500;
        s.exp = 0;
        let r = report(&compile(&p), &[1]);
        let codes: Vec<&str> = r.warnings.iter().map(|w| w.code).collect();
        for c in ["one_hit", "no_damage", "unwinnable", "no_exp"] {
            assert!(codes.contains(&c), "{c} 不在 {codes:?}");
        }
    }

    #[test]
    fn damage_range_matches_formula() {
        assert_eq!(range(10, 4), [5, 7]);
        assert_eq!(range(3, 10), [1, 1]);
    }
}
