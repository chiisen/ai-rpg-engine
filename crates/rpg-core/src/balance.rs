//! 數值平衡檢查：用和戰鬥相同的傷害公式，模擬各等級、各種裝備打每隻怪的結果。

use serde::Serialize;

use rpg_schema::model::{ItemKind, SkillKind, SkillLearn};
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
    /// 幾人一起打（1 是主角單打；大於 1 是主角加上所有夥伴，夥伴和主角同等級、不穿裝備）。
    pub party: usize,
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

/// 一次出現多隻怪的遇敵組合（v0.8.8，issue #38）。
#[derive(Debug, Clone, Serialize)]
pub struct GroupReport {
    pub encounter: String,
    pub enemies: Vec<String>,
    /// 穿最佳裝備時，主角單打這一組勝率 ≥ 90% 且平均損血 ≤ 50% 的最低等級。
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
    /// 多隻怪的遇敵組合。
    pub groups: Vec<GroupReport>,
    pub maps: Vec<MapReport>,
    pub warnings: Vec<Warning>,
}

#[derive(Clone)]
struct Stats {
    hp: i64,
    atk: i64,
    def: i64,
    mp: i64,
    /// 會的攻擊技能：（MP、倍率）。
    skills: Vec<(i64, f64)>,
}

/// 怪物的招式：（倍率、是否全體）。
#[derive(Clone)]
struct FoeStats {
    hp: i64,
    atk: i64,
    def: i64,
    skills: Vec<(f64, bool)>,
    /// 時間制戰鬥：隊伍每行動一輪，這隻怪平均行動幾次（速度比；回合制是 1）。
    acts: f64,
    /// 閃避機率（issue #54）。
    evade: f64,
}

fn attack_skills(p: &Project, learn: &[SkillLearn], level: u32) -> Vec<(i64, f64)> {
    learn
        .iter()
        .filter(|l| l.level <= level)
        .filter_map(|l| p.skills.get(&l.skill))
        .filter(|s| s.kind == SkillKind::Attack)
        .map(|s| (s.mp, s.power()))
        .collect()
}

/// 某職業的成長（issue #55），沒寫的照 project.json 的 growth。
fn growth_of(p: &Project, class: Option<&String>) -> rpg_schema::model::Growth {
    let mut g = p.config.growth.clone();
    if let Some(cg) = class
        .and_then(|c| p.config.classes.get(c))
        .and_then(|c| c.growth.as_ref())
    {
        g.hp = cg.hp.unwrap_or(g.hp);
        g.attack = cg.attack.unwrap_or(g.attack);
        g.defense = cg.defense.unwrap_or(g.defense);
        g.mp = cg.mp.unwrap_or(g.mp);
    }
    g
}

fn player_at(p: &Project, level: u32, bonus: (i64, i64)) -> Stats {
    let base = &p.config.player;
    let g = &growth_of(p, base.class.as_ref());
    let up = level.saturating_sub(base.level.max(1)) as i64;
    Stats {
        hp: base.hp + g.hp * up,
        atk: base.attack + g.attack * up + bonus.0,
        def: base.defense + g.defense * up + bonus.1,
        mp: if base.mp > 0 { base.mp + g.mp * up } else { 0 },
        skills: attack_skills(p, &base.skills, level),
    }
}

/// 所有夥伴在這個等級（低於夥伴加入時的等級就用加入時的數值）。
fn companions_at(p: &Project, level: u32) -> Vec<Stats> {
    p.config
        .companions
        .values()
        .map(|c| {
            let g = &growth_of(p, c.class.as_ref());
            let lv = level.max(c.level);
            let up = lv.saturating_sub(c.level.max(1)) as i64;
            Stats {
                hp: c.hp + g.hp * up,
                atk: c.attack + g.attack * up,
                def: c.defense + g.defense * up,
                mp: if c.mp > 0 { c.mp + g.mp * up } else { 0 },
                skills: attack_skills(p, &c.skills, lv),
            }
        })
        .collect()
}

fn range(atk: i64, def: i64) -> [i64; 2] {
    let base = (atk as f64 - def as f64).max(1.0);
    [
        ((base * 0.9).round() as i64).max(1),
        ((base * 1.1).round() as i64).max(1),
    ]
}

/// 模擬多場戰鬥：隊員依序攻擊 HP 最少的怪（MP 夠就用最強的攻擊技能），每隻怪打隨機一位活著的隊員，
/// 三成機率改用招式。回傳（勝率、平均回合、贏的時候平均損失的 HP）。
fn simulate(team: &[Stats], foes: &[FoeStats], seed: u64) -> (f64, f64, f64) {
    let mut rng = Rng::new(seed);
    let total_hp: i64 = team.iter().map(|m| m.hp).sum();
    let (mut wins, mut rounds, mut lost) = (0u32, 0u64, 0i64);
    for _ in 0..FIGHTS {
        let mut hp: Vec<i64> = team.iter().map(|m| m.hp).collect();
        let mut mp: Vec<i64> = team.iter().map(|m| m.mp).collect();
        let mut ehp: Vec<i64> = foes.iter().map(|f| f.hp).collect();
        // 時間制：速度快的怪一輪可能動兩次，慢的偶爾跳過
        let mut charge: Vec<f64> = vec![0.0; foes.len()];
        let mut r = 0;
        'fight: while r < MAX_ROUNDS {
            r += 1;
            for (i, m) in team.iter().enumerate() {
                if hp[i] <= 0 {
                    continue;
                }
                let Some(t) = (0..foes.len())
                    .filter(|&k| ehp[k] > 0)
                    .min_by_key(|&k| ehp[k])
                else {
                    break 'fight;
                };
                let skill = m
                    .skills
                    .iter()
                    .filter(|(cost, _)| *cost <= mp[i])
                    .max_by(|a, b| a.1.total_cmp(&b.1))
                    .copied();
                let power = match skill {
                    Some((cost, power)) if power > 1.0 => {
                        mp[i] -= cost;
                        power
                    }
                    _ => 1.0,
                };
                // 閃避與會心一擊（issue #54）
                if foes[t].evade > 0.0 && rng.chance(foes[t].evade) {
                    continue;
                }
                let mut d = damage(&mut rng, m.atk, power, foes[t].def);
                if rng.chance(crate::battle::MEMBER_CRIT) {
                    d = (d as f64 * crate::battle::CRIT_FACTOR).round() as i64;
                }
                ehp[t] -= d;
                if ehp.iter().all(|h| *h <= 0) {
                    break 'fight;
                }
            }
            for (k, foe) in foes.iter().enumerate() {
                if ehp[k] <= 0 {
                    continue;
                }
                charge[k] += foe.acts;
                while charge[k] >= 1.0 - 1e-9 {
                    charge[k] -= 1.0;
                    let alive: Vec<usize> = (0..team.len()).filter(|&i| hp[i] > 0).collect();
                    if alive.is_empty() {
                        break;
                    }
                    let (power, all) = if !foe.skills.is_empty()
                        && rng.chance(crate::battle::ENEMY_SKILL_CHANCE)
                    {
                        let j = ((rng.next_f64() * foe.skills.len() as f64) as usize)
                            .min(foe.skills.len() - 1);
                        foe.skills[j]
                    } else {
                        (1.0, false)
                    };
                    let targets = if all {
                        alive
                    } else {
                        let j =
                            ((rng.next_f64() * alive.len() as f64) as usize).min(alive.len() - 1);
                        vec![alive[j]]
                    };
                    for t in targets {
                        hp[t] -= damage(&mut rng, foe.atk, power, team[t].def);
                    }
                }
            }
            if hp.iter().all(|h| *h <= 0) {
                break;
            }
        }
        rounds += r as u64;
        if ehp.iter().all(|h| *h <= 0) {
            wins += 1;
            lost += total_hp - hp.iter().map(|h| (*h).max(0)).sum::<i64>();
        }
    }
    let win_rate = wins as f64 / FIGHTS as f64;
    let avg_lost = if wins > 0 {
        lost as f64 / wins as f64
    } else {
        total_hp as f64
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
    let mut map_groups: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    for (mid, m) in &game.maps {
        let mut list: Vec<String> = Vec::new();
        for z in &m.zones {
            for enc in &z.encounters {
                let Some(en) = p.encounters.get(enc) else {
                    continue;
                };
                if en.enemies.len() > 1 {
                    let g = map_groups.entry(mid.clone()).or_default();
                    if !g.contains(enc) {
                        g.push(enc.clone());
                    }
                }
                for e in en.enemies.iter().take(crate::battle::MAX_FOES) {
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

    let time = p.config.battle_mode == Some(rpg_schema::model::BattleMode::Time);
    let hero_agi = p.config.player.agility.unwrap_or(10).max(1) as f64;
    let foe_stats = |e: &rpg_schema::model::Enemy| FoeStats {
        acts: if time {
            e.agility.unwrap_or(10).max(1) as f64 / hero_agi
        } else {
            1.0
        },
        evade: e.evade.unwrap_or(0.0),
        hp: e.hp,
        atk: e.attack,
        def: e.defense,
        skills: e
            .skills
            .iter()
            .filter_map(|id| p.skills.get(id))
            .filter(|s| s.kind == SkillKind::Attack)
            .map(|s| (s.power(), s.all))
            .collect(),
    };
    let mut enemies = Vec::new();
    let mut warnings = Vec::new();
    for (i, e) in p.enemies.values().enumerate() {
        let foe = foe_stats(e);
        let seed = 1000 + i as u64;
        let fight = |level: u32, gear: &'static str, party: bool| {
            let bonus = if gear == "best" { best_bonus } else { (0, 0) };
            let me = player_at(p, level, bonus);
            let mut team = vec![me.clone()];
            if party {
                team.extend(companions_at(p, level));
            }
            let total: i64 = team.iter().map(|m| m.hp).sum();
            let (w, r, l) = simulate(&team, std::slice::from_ref(&foe), seed + level as u64);
            Fight {
                enemy: e.id.clone(),
                level,
                gear,
                party: team.len(),
                win_rate: round2(w),
                avg_rounds: round2(r),
                avg_hp_lost: round2(l),
                hp_lost_ratio: round2(l / total.max(1) as f64),
                player_damage: range(me.atk, foe.def),
                enemy_damage: range(foe.atk, me.def),
            }
        };
        let has_party = !p.config.companions.is_empty();
        let gear = if best_bonus != (0, 0) { "best" } else { "none" };
        let mut fights = Vec::new();
        for &l in &levels {
            fights.push(fight(l, "none", false));
            if best_bonus != (0, 0) {
                fights.push(fight(l, "best", false));
            }
            if has_party {
                fights.push(fight(l, gear, true));
            }
        }
        let recommended = (1..=20).find(|&l| {
            let f = fight(l, gear, false);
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
        let f1 = fight(1, gear, false);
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

    // 多隻怪的組合
    let mut groups = Vec::new();
    for (gi, (id, enc)) in p.encounters.iter().enumerate() {
        if enc.enemies.len() < 2 {
            continue;
        }
        let list: Vec<&rpg_schema::model::Enemy> = enc
            .enemies
            .iter()
            .take(crate::battle::MAX_FOES)
            .filter_map(|e| p.enemies.get(e))
            .collect();
        if list.len() < 2 {
            continue;
        }
        let foes: Vec<FoeStats> = list.iter().map(|e| foe_stats(e)).collect();
        let seed = 5000 + gi as u64;
        let fight = |level: u32, gear: &'static str, party: bool| {
            let bonus = if gear == "best" { best_bonus } else { (0, 0) };
            let me = player_at(p, level, bonus);
            let mut team = vec![me.clone()];
            if party {
                team.extend(companions_at(p, level));
            }
            let total: i64 = team.iter().map(|m| m.hp).sum();
            let (w, r, l) = simulate(&team, &foes, seed + level as u64);
            Fight {
                enemy: id.clone(),
                level,
                gear,
                party: team.len(),
                win_rate: round2(w),
                avg_rounds: round2(r),
                avg_hp_lost: round2(l),
                hp_lost_ratio: round2(l / total.max(1) as f64),
                player_damage: range(me.atk, foes.iter().map(|f| f.def).max().unwrap_or(0)),
                enemy_damage: range(foes.iter().map(|f| f.atk).max().unwrap_or(0), me.def),
            }
        };
        let has_party = !p.config.companions.is_empty();
        let gear = if best_bonus != (0, 0) { "best" } else { "none" };
        let mut fights = Vec::new();
        for &l in &levels {
            fights.push(fight(l, gear, false));
            if has_party {
                fights.push(fight(l, gear, true));
            }
        }
        let recommended = (1..=20).find(|&l| {
            let f = fight(l, gear, false);
            f.win_rate >= 0.9 && f.hp_lost_ratio <= 0.5
        });
        if recommended.is_none() {
            warnings.push(Warning {
                code: "group_unwinnable",
                enemy: id.clone(),
                message: format!("遇敵組合 {id} 練到 20 級穿最佳裝備還是很難一個人打贏"),
            });
        }
        groups.push(GroupReport {
            encounter: id.clone(),
            enemies: list.iter().map(|e| e.id.clone()).collect(),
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
            let mut recs = recs;
            for enc in map_groups.get(&map).into_iter().flatten() {
                recs.push(
                    groups
                        .iter()
                        .find(|g| &g.encounter == enc)
                        .and_then(|g| g.recommended_level),
                );
            }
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
            "傷害 = max(1, round(max(1, 攻擊 × 倍率 − 防禦) × 0.9～1.1))；玩家先攻；MP 夠就用最強的攻擊技能；怪物三成機率用招式；不使用道具、不逃跑；建議等級以主角單打計算，party 大於 1 的是全隊一起打；多隻怪的組合列在 groups，玩家先打 HP 最少的那隻",
        best_weapon: weapon.map(|w| w.0),
        best_armor: armor.map(|a| a.0),
        exp_to_next: (1..=10).map(|l| (l, exp_per * l as i64)).collect(),
        enemies,
        groups,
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
