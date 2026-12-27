//! 覆蓋率：自動試玩加亂按之後，統計地圖格、對話、寶箱門與事件、怪物、商店有哪些被碰過，
//! 列出從沒碰到的地方（可能是走不到、條件永遠不成立，或測試策略沒照顧到）。

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use rpg_schema::{CompiledGame, InstanceKind};

use crate::fuzz::{fuzz_with, FuzzOptions};
use crate::sim::{simulate_full, SimOptions};
use crate::{Engine, Mode};

#[derive(Default)]
struct Seen {
    tiles: BTreeMap<String, BTreeSet<(i32, i32)>>,
    dialogues: BTreeSet<String>,
    instances: BTreeSet<String>,
    enemies: BTreeSet<String>,
    shops: BTreeSet<String>,
}

impl Seen {
    fn observe(&mut self, e: &Engine) {
        self.tiles
            .entry(e.state.map.clone())
            .or_default()
            .insert((e.state.x, e.state.y));
        match &e.mode {
            Mode::Dialogue(d) => {
                self.dialogues.insert(d.dialogue.clone());
            }
            Mode::Battle(b) => {
                for f in &b.enemies {
                    self.enemies.insert(f.id.clone());
                }
            }
            Mode::Shop(s) => {
                self.shops.insert(s.name.clone());
            }
            _ => {}
        }
        for (id, st) in &e.state.instances {
            if st.used {
                self.instances.insert(id.clone());
            }
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Part {
    pub total: usize,
    pub covered: usize,
    pub percent: f64,
    /// 沒碰到的（最多 30 筆）。
    pub missing: Vec<String>,
}

fn part(total: Vec<String>, covered: impl Fn(&str) -> bool) -> Part {
    let n = total.len();
    let missing: Vec<String> = total.into_iter().filter(|t| !covered(t)).collect();
    let c = n - missing.len();
    Part {
        total: n,
        covered: c,
        percent: if n == 0 {
            100.0
        } else {
            (c as f64 * 1000.0 / n as f64).round() / 10.0
        },
        missing: missing.into_iter().take(30).collect(),
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct CoverageReport {
    pub presses: u64,
    pub maps: Part,
    /// 可以走的地圖格。
    pub tiles: Part,
    pub dialogues: Part,
    /// 寶箱、門、一次性事件。
    pub one_time_objects: Part,
    pub enemies: Part,
    pub shops: Part,
    /// 這些地圖每張走過的格子比例。
    pub tiles_by_map: BTreeMap<String, f64>,
}

/// 用主線試玩（多種子）＋亂按測試跑一遍，統計覆蓋率。
pub fn coverage(game: &CompiledGame, sim_seeds: u64, fuzz: &FuzzOptions) -> CoverageReport {
    let mut seen = Seen::default();
    let mut presses = 0u64;
    for seed in 1..=sim_seeds {
        let (r, mut e) = simulate_full(
            game.clone(),
            &SimOptions {
                seed,
                ..Default::default()
            },
            &mut |e| seen.observe(e),
        );
        presses += r.presses as u64;
        // 主線完成後繼續亂走一陣子：任務完成後才會出現的對話、事件也要碰到
        let mut rng = crate::Rng::new(seed.wrapping_mul(104729));
        for _ in 0..fuzz.steps {
            let inp = match rng.range(10) {
                0..=1 => crate::Input::Up,
                2..=3 => crate::Input::Down,
                4..=5 => crate::Input::Left,
                6..=7 => crate::Input::Right,
                _ => crate::Input::Confirm,
            };
            e.press(inp);
            e.sounds.clear();
            e.toasts.clear();
            seen.observe(&e);
            presses += 1;
        }
    }
    let f = fuzz_with(game, fuzz, &mut |e| {
        seen.observe(e);
        None
    });
    presses += f.presses;

    let p = &game.project;
    let mut all_tiles = Vec::new();
    let mut by_map = BTreeMap::new();
    for (mid, m) in &game.maps {
        let mut n = 0;
        let mut c = 0;
        for y in 0..m.height {
            for x in 0..m.width {
                if game.walkable_tile(m.tile(x, y).unwrap_or("")) {
                    n += 1;
                    let hit = seen.tiles.get(mid).is_some_and(|s| s.contains(&(x, y)));
                    if hit {
                        c += 1;
                    }
                    all_tiles.push((format!("{mid}({x},{y})"), hit));
                }
            }
        }
        by_map.insert(
            mid.clone(),
            if n == 0 {
                100.0
            } else {
                (c as f64 * 1000.0 / n as f64).round() / 10.0
            },
        );
    }
    let tiles_hit: BTreeSet<String> = all_tiles
        .iter()
        .filter(|(_, h)| *h)
        .map(|(k, _)| k.clone())
        .collect();
    let one_time: Vec<String> = game
        .maps
        .values()
        .flat_map(|m| m.instances.iter())
        .filter(|i| match &i.kind {
            InstanceKind::Chest(_) => true,
            InstanceKind::Script(s) => s.once,
            _ => false,
        })
        .map(|i| i.id.clone())
        .collect();
    let encountered: BTreeSet<String> = p
        .encounters
        .values()
        .flat_map(|e| e.enemies.first().cloned())
        .collect();
    let shops: Vec<String> = game
        .maps
        .values()
        .flat_map(|m| m.instances.iter())
        .filter_map(|i| match &i.kind {
            InstanceKind::Shop(b) => Some(b.name.clone().unwrap_or_else(|| "商人".into())),
            _ => None,
        })
        .collect();
    CoverageReport {
        presses,
        maps: part(game.maps.keys().cloned().collect(), |m| {
            seen.tiles.contains_key(m)
        }),
        tiles: part(all_tiles.into_iter().map(|(k, _)| k).collect(), |k| {
            tiles_hit.contains(k)
        }),
        dialogues: part(p.dialogues.keys().cloned().collect(), |d| {
            seen.dialogues.contains(d)
        }),
        one_time_objects: part(one_time, |i| seen.instances.contains(i)),
        enemies: part(encountered.into_iter().collect(), |e| {
            seen.enemies.contains(e)
        }),
        shops: part(shops, |s| seen.shops.contains(s)),
        tiles_by_map: by_map,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rpg_schema::{compile, template_project};

    #[test]
    fn template_coverage_is_high() {
        let g = compile(&template_project(None));
        let r = coverage(
            &g,
            2,
            &FuzzOptions {
                seeds: 10,
                steps: 3000,
                ..Default::default()
            },
        );
        assert_eq!(r.maps.percent, 100.0, "{:?}", r.maps.missing);
        // 要條件成立才換的台詞（任務完成後的村長導覽、打贏練習戰之後）亂按不一定碰得到；
        // 沒碰到的只能是這些，其他台詞都要碰到
        let conditional = [
            "dlg_captain_again",
            "dlg_elder_idle",
            "dlg_elder_name",
            "dlg_elder_timer",
            "dlg_elder_timeup",
            "dlg_elder_fx",
            "dlg_elder_pic",
            "dlg_elder_plugin",
            "dlg_villager_thanks",
        ];
        let unexpected: Vec<_> = r
            .dialogues
            .missing
            .iter()
            .filter(|d| !conditional.contains(&d.as_str()))
            .collect();
        assert!(unexpected.is_empty(), "沒碰到的台詞：{unexpected:?}");
        assert!(
            r.one_time_objects.percent == 100.0,
            "{:?}",
            r.one_time_objects.missing
        );
        // 頭目戰示範要任務完成後找村長才打得到
        assert!(
            r.enemies.missing.iter().all(|m| m == "giant_plant"),
            "{:?}",
            r.enemies.missing
        );
        // 亂按測試走到的格子比例；對話變長會花掉一些按鍵，留一點餘裕
        assert!(r.tiles.percent > 65.0, "{}", r.tiles.percent);
    }

    #[test]
    fn unreachable_dialogue_is_reported() {
        let mut p = template_project(None);
        p.dialogues.insert(
            "dlg_never".into(),
            rpg_schema::model::Dialogue {
                speaker: None,
                portrait: None,
                bust: None,
                lines: vec![rpg_schema::model::Line::Text("沒人會看到".into())],
                choices: vec![],
            },
        );
        let r = coverage(
            &compile(&p),
            1,
            &FuzzOptions {
                seeds: 3,
                steps: 1000,
                ..Default::default()
            },
        );
        assert!(r.dialogues.missing.contains(&"dlg_never".to_string()));
    }
}
