//! 不變量：不管怎麼玩都應該成立的條件。每次按鍵後檢查，違反代表引擎或資料有 bug。

use serde::{Deserialize, Serialize};

use rpg_schema::model::{ItemKind, QuestState};

use crate::{Engine, Mode, SaveState};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Violation {
    /// 規則代碼，例如 hp_out_of_range。
    pub code: std::borrow::Cow<'static, str>,
    pub message: String,
}

fn v(code: &'static str, message: String) -> Violation {
    Violation {
        code: code.into(),
        message,
    }
}

/// 檢查目前狀態。
pub fn check(e: &Engine) -> Vec<Violation> {
    let mut out = Vec::new();
    let s = &e.state;
    let p = &s.player;
    let proj = &e.game.project;

    match e.game.maps.get(&s.map) {
        None => out.push(v("map_missing", format!("玩家所在的地圖 {} 不存在", s.map))),
        Some(m) => {
            if !m.in_bounds(s.x, s.y) {
                out.push(v(
                    "position_out_of_bounds",
                    format!(
                        "玩家在 {} 的 ({}, {})，超出地圖 {}×{}",
                        s.map, s.x, s.y, m.width, m.height
                    ),
                ));
            } else if !e.cell_walkable_static(s.x, s.y) && !e.ride_tile(s.x, s.y) {
                out.push(v(
                    "position_not_walkable",
                    format!(
                        "玩家站在 {} 的 ({}, {})，那格是 {}，不能走",
                        s.map,
                        s.x,
                        s.y,
                        m.tile(s.x, s.y).unwrap_or("?")
                    ),
                ));
            }
        }
    }
    if p.level < 1 {
        out.push(v("level_invalid", format!("等級是 {}", p.level)));
    }
    if p.max_hp <= 0 {
        out.push(v("max_hp_invalid", format!("最大 HP 是 {}", p.max_hp)));
    }
    if p.hp < 0 || p.hp > p.max_hp {
        out.push(v(
            "hp_out_of_range",
            format!("HP {}／{} 超出範圍", p.hp, p.max_hp),
        ));
    }
    if p.hp == 0 && !matches!(e.mode, Mode::Battle(_)) {
        out.push(v("hp_zero_outside_battle", "戰鬥外 HP 是 0".into()));
    }
    // 隊伍：每位隊員的 HP、MP 範圍，人數上限與重複
    for i in 0..e.member_count() {
        let m = e.member(i);
        if i > 0 && (m.hp < 0 || m.hp > m.max_hp) {
            out.push(v(
                "hp_out_of_range",
                format!("{}的 HP {}／{} 超出範圍", m.name, m.hp, m.max_hp),
            ));
        }
        if i > 0 && m.hp == 0 && !matches!(e.mode, Mode::Battle(_)) {
            out.push(v(
                "hp_zero_outside_battle",
                format!("戰鬥外{}的 HP 是 0", m.name),
            ));
        }
        if !m.status.is_empty() && !matches!(e.mode, Mode::Battle(_)) {
            out.push(v(
                "status_outside_battle",
                format!("戰鬥外{}還有狀態異常", m.name),
            ));
        }
        if m.mp < 0 || m.mp > m.max_mp {
            out.push(v(
                "mp_out_of_range",
                format!("{}的 MP {}／{} 超出範圍", m.name, m.mp, m.max_mp),
            ));
        }
    }
    if e.member_count() > rpg_schema::model::MAX_PARTY {
        out.push(v(
            "party_too_large",
            format!("隊伍有 {} 人，超過上限", e.member_count()),
        ));
    }
    let mut seen = std::collections::BTreeSet::new();
    for m in &s.party {
        if !seen.insert(m.id.as_str()) {
            out.push(v("party_duplicate", format!("夥伴 {} 重複加入", m.id)));
        }
    }
    for (id, n) in &s.inventory {
        let worn = (0..e.member_count())
            .filter(|&i| {
                let m = e.member(i);
                m.weapon.as_deref() == Some(id.as_str()) || m.armor.as_deref() == Some(id.as_str())
            })
            .count() as u32;
        if worn > *n {
            out.push(v(
                "equipped_more_than_owned",
                format!("{id} 有 {n} 件，卻有 {worn} 人裝備"),
            ));
        }
    }
    if p.gold < 0 {
        out.push(v("gold_negative", format!("金錢是 {}", p.gold)));
    }
    if p.exp < 0 {
        out.push(v("exp_negative", format!("經驗值是 {}", p.exp)));
    }
    if e.is_idle() && p.exp >= e.exp_to_next() {
        out.push(v(
            "exp_not_leveled",
            format!("經驗 {} 已達升級門檻 {} 卻沒有升級", p.exp, e.exp_to_next()),
        ));
    }
    for (id, n) in &s.inventory {
        if *n == 0 {
            out.push(v(
                "inventory_zero",
                format!("背包裡 {id} 數量是 0 卻還留著"),
            ));
        }
        if !proj.items.contains_key(id) {
            out.push(v(
                "inventory_unknown_item",
                format!("背包裡有不存在的道具 {id}"),
            ));
        }
    }
    for (slot, item, kind) in [
        ("武器", &p.weapon, ItemKind::Weapon),
        ("防具", &p.armor, ItemKind::Armor),
    ] {
        if let Some(id) = item {
            if !s.inventory.contains_key(id) {
                out.push(v(
                    "equipped_not_owned",
                    format!("{slot} {id} 已裝備但不在背包裡"),
                ));
            }
            if proj.items.get(id).is_some_and(|i| i.kind != kind) {
                out.push(v(
                    "equipped_wrong_kind",
                    format!("{slot}欄裝了不是{slot}的 {id}"),
                ));
            }
        }
    }
    for q in s.quests.keys() {
        if !proj.quests.contains_key(q) {
            out.push(v("quest_unknown", format!("任務進度裡有不存在的任務 {q}")));
        }
    }
    match &e.mode {
        Mode::Dialogue(d) => match proj.dialogues.get(&d.dialogue) {
            None => out.push(v(
                "dialogue_missing",
                format!("正在顯示不存在的對話 {}", d.dialogue),
            )),
            Some(dl) => {
                if d.line > dl.lines.len() {
                    out.push(v(
                        "dialogue_line_out_of_range",
                        format!(
                            "對話 {} 顯示到第 {} 行，但只有 {} 行",
                            d.dialogue,
                            d.line,
                            dl.lines.len()
                        ),
                    ));
                }
                if !d.choices.is_empty() && d.cursor >= d.choices.len() {
                    out.push(v(
                        "cursor_out_of_range",
                        format!("對話選項游標 {} 超出 {} 個選項", d.cursor, d.choices.len()),
                    ));
                }
            }
        },
        Mode::Battle(b) => {
            for f in &b.enemies {
                if f.hp < 0 || f.hp > f.max_hp {
                    out.push(v(
                        "enemy_hp_out_of_range",
                        format!("{} HP {}／{}", f.name, f.hp, f.max_hp),
                    ));
                }
            }
            if b.enemies.is_empty() || b.enemies.len() > crate::battle::MAX_FOES {
                out.push(v(
                    "enemy_count_out_of_range",
                    format!("戰鬥中有 {} 隻怪", b.enemies.len()),
                ));
            }
            if b.phase == crate::BattlePhase::Target && b.target().is_none() {
                out.push(v(
                    "cursor_out_of_range",
                    format!("選目標游標 {} 沒有指到活著的怪", b.cursor),
                ));
            }
            // 戰術戰鬥：還站著的單位不能重疊，也不能站在岩石或水上
            if let Some(g) = &b.grid {
                let mut seen = std::collections::BTreeSet::new();
                let units = e
                    .alive_members()
                    .into_iter()
                    .filter_map(|i| g.members.get(i).copied())
                    .chain(b.alive_foes().into_iter().map(|k| g.foes[k]));
                for p in units {
                    if !seen.insert(p) || !g.ground(p).passable() {
                        out.push(v(
                            "tactics_bad_position",
                            format!("戰術戰鬥的單位位置不對：{p:?}"),
                        ));
                    }
                }
                if b.phase == crate::BattlePhase::Move && !g.reach.contains(&g.cursor) {
                    out.push(v(
                        "cursor_out_of_range",
                        format!("移動游標 {:?} 在走得到的範圍外", g.cursor),
                    ));
                }
            }
        }
        Mode::Message(m) if !m.choices.is_empty() && m.cursor >= m.choices.len() => {
            out.push(v(
                "cursor_out_of_range",
                format!("訊息選項游標 {} 超出 {} 個選項", m.cursor, m.choices.len()),
            ));
        }
        _ => {}
    }
    out
}

/// 檢查兩個相鄰時刻之間的變化（前一步 → 這一步）。
pub fn check_transition(prev: &SaveState, cur: &SaveState) -> Vec<Violation> {
    let mut out = Vec::new();
    for (q, before) in &prev.quests {
        let after = cur.quests.get(q).map(|p| p.state);
        let rank = |s: QuestState| match s {
            QuestState::NotStarted => 0,
            // 收集型任務交出道具前可能在 Active 和 Ready 之間來回，算同一級
            QuestState::Active | QuestState::Ready => 1,
            QuestState::Done => 2,
        };
        match after {
            None => out.push(v("quest_progress_lost", format!("任務 {q} 的進度不見了"))),
            Some(a) if rank(a) < rank(before.state) => out.push(v(
                "quest_regressed",
                format!("任務 {q} 從 {:?} 退回 {:?}", before.state, a),
            )),
            _ => {}
        }
    }
    if cur.player.level < prev.player.level {
        out.push(v(
            "level_decreased",
            format!("等級從 {} 掉到 {}", prev.player.level, cur.player.level),
        ));
    }
    if cur.steps < prev.steps {
        out.push(v("steps_decreased", "步數變少了".into()));
    }
    for (id, inst) in &prev.instances {
        if inst.used && !cur.instances.get(id).is_some_and(|i| i.used) {
            out.push(v(
                "instance_unused_again",
                format!("已使用的 {id}（寶箱、門或一次性事件）又變回沒用過"),
            ));
        }
    }
    out
}

/// 一邊按鍵一邊檢查的小幫手：記住上一步的狀態。
#[derive(Default)]
pub struct Watcher {
    prev: Option<SaveState>,
    pub steps: usize,
}

impl Watcher {
    /// 按鍵後呼叫，回傳這一步的違反（空的代表正常）。
    pub fn after_press(&mut self, e: &Engine) -> Vec<Violation> {
        self.steps += 1;
        let mut out = check(e);
        if let Some(prev) = &self.prev {
            out.extend(check_transition(prev, &e.state));
        }
        self.prev = Some(e.state.clone());
        out
    }
    /// 讀檔或新遊戲時重設，避免把「換存檔」誤判成狀態倒退。
    pub fn reset(&mut self) {
        self.prev = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rpg_schema::{compile, template_project};

    fn engine() -> Engine {
        Engine::new(compile(&template_project(None)), 1)
    }

    #[test]
    fn fresh_game_is_clean() {
        assert_eq!(check(&engine()), vec![]);
    }

    #[test]
    fn catches_broken_states() {
        let mut e = engine();
        e.state.player.hp = e.state.player.max_hp + 5;
        e.state.player.gold = -1;
        e.state.inventory.insert("no_such_item".into(), 1);
        e.state.player.weapon = Some("potion_hp".into());
        e.state.x = -3;
        let codes: Vec<_> = check(&e).into_iter().map(|v| v.code.to_string()).collect();
        for c in [
            "hp_out_of_range",
            "gold_negative",
            "inventory_unknown_item",
            "equipped_wrong_kind",
            "position_out_of_bounds",
        ] {
            assert!(codes.iter().any(|x| x == c), "{c} 不在 {codes:?}");
        }
    }

    #[test]
    fn catches_regressions_between_steps() {
        let e = engine();
        let mut prev = e.state.clone();
        prev.quests.insert(
            "q_slime".into(),
            crate::QuestProgress {
                state: QuestState::Done,
                counters: Default::default(),
            },
        );
        prev.player.level = 3;
        let codes: Vec<_> = check_transition(&prev, &e.state)
            .into_iter()
            .map(|v| v.code.to_string())
            .collect();
        assert!(codes.iter().any(|x| x == "quest_progress_lost"));
        assert!(codes.iter().any(|x| x == "level_decreased"));
    }

    #[test]
    fn main_quest_playthrough_has_no_violations() {
        use crate::sim::{simulate, SimOptions};
        for seed in 1..=5 {
            let r = simulate(
                compile(&template_project(None)),
                &SimOptions {
                    seed,
                    ..Default::default()
                },
            );
            assert!(r.goal_reached, "種子 {seed}");
            assert!(r.violations.is_empty(), "種子 {seed}：{:?}", r.violations);
        }
    }
}
