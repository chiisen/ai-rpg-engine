//! AI 自動試玩：用簡單的策略無頭玩遊戲，確認能不能破關，卡住時說明卡在哪裡。
//!
//! 策略（每一步重新判斷）：
//! 1. 對話時優先接任務；戰鬥時血少就喝藥，否則攻擊。
//! 2. 探索時依序找：可以回報的任務 → 沒開的寶箱 → 這個狀態下還沒聊過的 NPC →
//!    賣著需要道具的商店 → 血少時的旅館 → 沒去過的地圖 → 任務要打的怪所在的草叢。
//! 3. 路徑用整個世界（所有地圖、門、相鄰地圖）的廣度優先搜尋。

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use rpg_schema::model::{Condition, ItemKind, QuestState};
use rpg_schema::{CompiledGame, InstanceKind};
use serde::Serialize;

use crate::{BattlePhase, ChoiceAction, Engine, Facing, Input, MessageAction, Mode, ShopTab};

/// 試玩目標。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Goal {
    /// 所有任務完成（沒有任務時等於探索完所有地圖）。
    AllQuests,
    QuestDone(String),
    HasItem(String),
    ReachMap(String),
}

impl Goal {
    /// 解析 `all_quests`、`quest:ID`、`item:ID`、`map:ID`。
    pub fn parse(s: &str) -> Result<Goal, String> {
        let s = s.trim();
        if s.is_empty() || s == "all_quests" {
            return Ok(Goal::AllQuests);
        }
        let (k, v) = s.split_once(':').ok_or_else(|| {
            format!("看不懂的目標「{s}」，要寫 all_quests、quest:ID、item:ID 或 map:ID")
        })?;
        let v = v.trim().to_string();
        match k.trim() {
            "quest" => Ok(Goal::QuestDone(v)),
            "item" => Ok(Goal::HasItem(v)),
            "map" => Ok(Goal::ReachMap(v)),
            _ => Err(format!("看不懂的目標種類「{k}」，要寫 quest、item 或 map")),
        }
    }

    fn label(&self) -> String {
        match self {
            Goal::AllQuests => "完成所有任務".into(),
            Goal::QuestDone(q) => format!("完成任務 {q}"),
            Goal::HasItem(i) => format!("拿到道具 {i}"),
            Goal::ReachMap(m) => format!("走到地圖 {m}"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SimOptions {
    pub goal: Goal,
    /// 最多按幾次鍵。
    pub max_steps: u32,
    pub seed: u64,
}

impl Default for SimOptions {
    fn default() -> Self {
        SimOptions {
            goal: Goal::AllQuests,
            max_steps: 6000,
            seed: 1,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SimReport {
    pub goal: String,
    pub goal_reached: bool,
    /// 按鍵次數。
    pub presses: u32,
    /// 走了幾步。
    pub walked: u64,
    pub battles_won: u32,
    pub battles_lost: u32,
    pub level: u32,
    pub hp: String,
    pub gold: i64,
    pub maps_visited: Vec<String>,
    pub maps_not_visited: Vec<String>,
    pub quests: BTreeMap<String, String>,
    pub inventory: BTreeMap<String, u32>,
    /// 過程中的重要事件（提示訊息、戰鬥結果），太長時只留頭尾。
    pub timeline: Vec<String>,
    /// 沒達成目標時的可能原因。
    pub stuck: Vec<String>,
    /// 不變量違反（第幾鍵、代碼、說明）；正常應該是空的。
    pub violations: Vec<String>,
}

/// 世界中的一格。
type Node = (String, i32, i32);

/// 要去的地方：站在 stand，面向 face 按確認（face 為 None 表示走到就好）。
#[derive(Debug, Clone)]
struct Target {
    stand: Vec<Node>,
    face: Option<(i32, i32)>,
    key: Option<String>,
}

struct Bot {
    talked: BTreeSet<(String, String)>,
    talked_ever: BTreeSet<String>,
    visited_shop: BTreeSet<(String, String)>,
    timeline: Vec<String>,
    visited: BTreeSet<String>,
    won: u32,
    lost: u32,
    lose_streak: u32,
}

/// 跑一次自動試玩。
pub fn simulate(game: CompiledGame, opts: &SimOptions) -> SimReport {
    simulate_observed(game, opts, &mut |_| {})
}

/// 和 simulate 一樣，但每按一次鍵都會呼叫 `observe`（覆蓋率統計用）。
pub fn simulate_observed(
    game: CompiledGame,
    opts: &SimOptions,
    observe: &mut dyn FnMut(&Engine),
) -> SimReport {
    simulate_full(game, opts, observe).0
}

/// 同 simulate_full，但記下每個按鍵與直接使用的道具（Engine.trace），產生黃金破關紀錄用。
pub fn simulate_full_traced(game: CompiledGame, opts: &SimOptions) -> (SimReport, Engine) {
    run(game, opts, &mut |_| {}, true)
}

/// 同 simulate_observed，另外回傳試玩結束時的引擎（可以從那裡繼續探索）。
pub fn simulate_full(
    game: CompiledGame,
    opts: &SimOptions,
    observe: &mut dyn FnMut(&Engine),
) -> (SimReport, Engine) {
    run(game, opts, observe, false)
}

fn run(
    game: CompiledGame,
    opts: &SimOptions,
    observe: &mut dyn FnMut(&Engine),
    traced: bool,
) -> (SimReport, Engine) {
    let mut e = Engine::new(game, opts.seed);
    if traced {
        e.trace = Some(Vec::new());
    }
    let mut bot = Bot {
        talked: BTreeSet::new(),
        talked_ever: BTreeSet::new(),
        visited_shop: BTreeSet::new(),
        timeline: Vec::new(),
        visited: BTreeSet::from([e.state.map.clone()]),
        won: 0,
        lost: 0,
        lose_streak: 0,
    };
    e.toasts.clear();
    let mut presses = 0u32;
    let mut stuck: Vec<String> = Vec::new();
    let mut watcher = crate::invariants::Watcher::default();
    let mut violations: Vec<String> = Vec::new();
    let mut reached = goal_reached(&e, &opts.goal, &bot.visited);
    while !reached && presses < opts.max_steps {
        let Some(input) = bot.decide(&mut e) else {
            stuck.push("沒有能做的事了：沒有可去的地方、可開的寶箱或可聊的 NPC".into());
            break;
        };
        let was_battle = matches!(e.mode, Mode::Battle(_));
        let enemy = match &e.mode {
            Mode::Battle(b) => b
                .enemies
                .iter()
                .map(|f| f.name.as_str())
                .collect::<Vec<_>>()
                .join("、"),
            _ => String::new(),
        };
        let battles_won_before = e.state.battles_won;
        e.press(input);
        e.sounds.clear();
        presses += 1;
        let step = presses;
        observe(&e);
        for bad in watcher.after_press(&e) {
            if violations.len() < 50 {
                violations.push(format!("第 {step} 鍵 {}：{}", bad.code, bad.message));
            }
        }
        for t in e.toasts.drain(..) {
            bot.timeline
                .push(format!("第 {step} 鍵［{}］{}", e.state.map, t.text));
        }
        let is_battle = matches!(e.mode, Mode::Battle(_));
        if was_battle && !is_battle {
            if e.state.battles_won > battles_won_before {
                bot.won += 1;
                bot.lose_streak = 0;
                bot.timeline.push(format!(
                    "第 {step} 鍵 打倒了{enemy}（Lv {}，HP {}/{}）",
                    e.state.player.level, e.state.player.hp, e.state.player.max_hp
                ));
            } else {
                // 試玩不會逃跑，所以沒贏就是輸了
                bot.lost += 1;
                bot.lose_streak += 1;
                bot.timeline
                    .push(format!("第 {step} 鍵 輸給了{enemy}，被送回起點"));
            }
        }
        bot.visited.insert(e.state.map.clone());
        if bot.lose_streak >= 5 {
            stuck.push(format!(
                "連續輸了 5 場（最後是{enemy}），怪物可能太強：等級 {}、攻擊 {}、防禦 {}",
                e.state.player.level,
                e.total_attack(),
                e.total_defense()
            ));
            break;
        }
        reached = goal_reached(&e, &opts.goal, &bot.visited);
    }
    if !reached && presses >= opts.max_steps {
        stuck.push(format!("按了 {} 次還沒達成目標", opts.max_steps));
    }
    if !reached {
        stuck.extend(explain(&e, &bot.visited));
    }
    let mut r = report(&e, opts, reached, presses, bot, stuck);
    r.violations = violations;
    (r, e)
}

fn goal_reached(e: &Engine, g: &Goal, visited: &BTreeSet<String>) -> bool {
    match g {
        Goal::AllQuests => {
            if e.game.project.quests.is_empty() {
                e.game.maps.keys().all(|m| visited.contains(m))
            } else {
                e.game
                    .project
                    .quests
                    .keys()
                    .all(|q| e.quest_state(q) == QuestState::Done)
            }
        }
        Goal::QuestDone(q) => e.quest_state(q) == QuestState::Done,
        Goal::HasItem(i) => e.item_count(i) > 0,
        Goal::ReachMap(m) => &e.state.map == m,
    }
}

impl Bot {
    fn decide(&mut self, e: &mut Engine) -> Option<Input> {
        match &e.mode {
            // 名字輸入：用目前的名字（取消到底）；數字輸入：直接確定
            Mode::NameInput(_) => Some(Input::Cancel),
            Mode::NumberInput(_) => Some(Input::Confirm),
            Mode::Dialogue(v) => {
                if e.dialogue_showing_choices() {
                    let want = v
                        .choices
                        .iter()
                        .position(|c| matches!(c.action, ChoiceAction::AcceptQuest(_)))
                        .unwrap_or(0);
                    Some(move_cursor(v.cursor, want))
                } else {
                    Some(Input::Confirm)
                }
            }
            Mode::Message(m) => Some(match m.on_yes {
                MessageAction::Inn { price } => {
                    let w = e.member(e.weakest_member());
                    if w.hp < w.max_hp && e.state.player.gold >= price && m.cursor == 0 {
                        Input::Confirm
                    } else {
                        Input::Cancel
                    }
                }
                MessageAction::Save { .. } => Input::Cancel,
                MessageAction::None => Input::Confirm,
            }),
            Mode::Shop(v) => {
                // 確認框：游標一開始在「是」，前一步已經決定要買
                if v.confirm.is_some() {
                    return Some(Input::Confirm);
                }
                if v.tab != ShopTab::Buy {
                    return Some(Input::Left);
                }
                let wanted = wanted_items(e);
                let list = e.shop_list();
                let gold = e.state.player.gold;
                let pick = list.iter().position(|(id, _, price, owned)| {
                    *price <= gold && (wanted.contains(id) && *owned == 0)
                });
                let pick = pick.or_else(|| {
                    // 有餘錢就補藥水（最多 3 瓶）
                    list.iter().position(|(id, _, price, owned)| {
                        *owned < 3 && *price * 2 <= gold && is_heal(e, id)
                    })
                });
                Some(match pick {
                    Some(i) if i != v.cursor => move_cursor(v.cursor, i),
                    Some(_) => Input::Confirm,
                    None => Input::Cancel,
                })
            }
            Mode::Menu(_) => Some(Input::Cancel),
            Mode::Battle(b) => Some(match b.phase {
                // 戰術戰鬥：游標預設放在建議的格子，直接確定
                BattlePhase::Move => Input::Confirm,
                BattlePhase::Message => Input::Confirm,
                // 選目標時游標預設指向 HP 比例最低的怪，直接確定
                BattlePhase::Target => Input::Confirm,
                BattlePhase::Command => {
                    let skills = e.skills_of(b.actor);
                    // 戰術戰鬥打不到就防禦
                    let reach = |r: u32| !b.foes_in_reach(b.actor, r).is_empty();
                    let want = match battle_plan(e, b.actor) {
                        Plan::Skill(i)
                            if skills[i].1.kind == rpg_schema::model::SkillKind::Heal
                                || reach(skills[i].1.range()) =>
                        {
                            1
                        }
                        Plan::Item => 2,
                        _ if reach(1) => 0,
                        _ => 3,
                    };
                    if b.cursor == want {
                        Input::Confirm
                    } else {
                        move_cursor(b.cursor, want)
                    }
                }
                BattlePhase::Skills => match battle_plan(e, b.actor) {
                    Plan::Skill(i)
                        if e.skills_of(b.actor)[i].1.kind != rpg_schema::model::SkillKind::Heal
                            && b.foes_in_reach(b.actor, e.skills_of(b.actor)[i].1.range())
                                .is_empty() =>
                    {
                        Input::Cancel
                    }
                    Plan::Skill(i) if i == b.cursor => Input::Confirm,
                    Plan::Skill(i) => move_cursor(b.cursor, i),
                    _ => Input::Cancel,
                },
                BattlePhase::Items => {
                    let items = crate::battle::battle_items(e);
                    match items.iter().position(|(id, _, _)| is_heal(e, id)) {
                        Some(i) if i == b.cursor => Input::Confirm,
                        Some(i) => move_cursor(b.cursor, i),
                        None => Input::Cancel,
                    }
                }
            }),
            Mode::Explore => self.explore(e),
        }
    }

    fn explore(&mut self, e: &mut Engine) -> Option<Input> {
        equip_best(e);
        let w = e.member(e.weakest_member());
        if w.hp * 2 < w.max_hp {
            if let Some((id, _, _, _)) = e
                .inventory_list()
                .into_iter()
                .find(|(id, ..)| is_heal(e, id))
            {
                e.use_item(&id, false);
                e.toasts.clear();
            }
        }
        let sig = signature(e);
        let here: Node = (e.state.map.clone(), e.state.x, e.state.y);
        let (primary, later) = self.targets(e, &sig);
        if let Some(i) = self.go(e, &here, &primary, &sig) {
            return Some(i);
        }
        // 走不到的目標：坐載具到得了的話就坐上去
        if !primary.is_empty() && e.state.riding.is_none() {
            let goals: BTreeSet<(i32, i32)> = primary
                .iter()
                .flat_map(|t| t.stand.iter())
                .filter(|n| n.0 == e.state.map)
                .map(|n| (n.1, n.2))
                .collect();
            let boats: Vec<Target> = vehicle_targets(e)
                .into_iter()
                .filter(|(_, from, on)| boat_reaches(e, *from, on, |c| goals.contains(&c)))
                .map(|(t, _, _)| t)
                .collect();
            if let Some(i) = self.go(e, &here, &boats, &sig) {
                return Some(i);
            }
        }
        // 刷怪：任務要打的怪
        let grind = grind_cells(e);
        if !grind.is_empty() {
            if grind.contains(&here) {
                for d in [Input::Left, Input::Right, Input::Up, Input::Down] {
                    let (dx, dy) = d.facing().map(Facing::delta).unwrap_or((0, 0));
                    let n = (here.0.clone(), here.1 + dx, here.2 + dy);
                    if grind.contains(&n) {
                        return Some(d);
                    }
                }
            } else if let Some(first) = route_set(e, &here, |n| grind.contains(n)) {
                return Some(first);
            }
        }
        // 狀態變了以後，再去聽聽 NPC 有沒有新的話
        if let Some(i) = self.go(e, &here, &later, &sig) {
            return Some(i);
        }
        // 困在島上之類：坐載具去走不到的陸地
        if e.state.riding.is_none() {
            let region = land_region(e, &here);
            let boats: Vec<Target> = vehicle_targets(e)
                .into_iter()
                .filter(|(_, from, on)| boat_reaches(e, *from, on, |c| !region.contains(&c)))
                .map(|(t, _, _)| t)
                .collect();
            return self.go(e, &here, &boats, &sig);
        }
        None
    }

    /// 走向第一個走得到的目標；已經站在前面就轉向並按確認。
    fn go(&mut self, e: &Engine, here: &Node, targets: &[Target], sig: &str) -> Option<Input> {
        for target in targets {
            if let Some(face) = target.face {
                if target.stand.contains(here) {
                    let dir = facing_input(here.1, here.2, face.0, face.1);
                    if Some(e.state.facing) != dir.facing() {
                        return Some(dir);
                    }
                    if let Some(k) = &target.key {
                        if k.starts_with("shop:") {
                            self.visited_shop.insert((k.clone(), sig.to_string()));
                        } else {
                            self.talked.insert((k.clone(), sig.to_string()));
                            self.talked_ever.insert(k.clone());
                        }
                    }
                    return Some(Input::Confirm);
                }
            }
            if let Some(first) = route(e, here, &target.stand) {
                return Some(first);
            }
        }
        None
    }

    /// 回傳（先做的目標, 刷怪之後才做的目標）。
    fn targets(&self, e: &Engine, sig: &str) -> (Vec<Target>, Vec<Target>) {
        let mut ready = Vec::new();
        let mut chests = Vec::new();
        let mut npcs = Vec::new();
        let mut retalk = Vec::new();
        let talk_goals: BTreeSet<String> = e
            .game
            .project
            .quests
            .iter()
            .filter(|(id, _)| e.quest_state(id) == QuestState::Active)
            .flat_map(|(_, q)| q.objectives.iter().filter_map(|o| o.talk.clone()))
            .collect();
        let mut shops = Vec::new();
        let mut inns = Vec::new();
        let wanted = wanted_items(e);
        let ready_givers: BTreeSet<String> = e
            .game
            .project
            .quests
            .iter()
            .filter(|(id, _)| e.quest_state(id) == QuestState::Ready)
            .map(|(_, q)| q.giver.clone())
            .collect();
        for (mid, m) in &e.game.maps {
            for inst in &m.instances {
                let (ix, iy) = e.inst_pos(inst);
                let stand = stand_cells(e, mid, ix, iy);
                if stand.is_empty() {
                    continue;
                }
                let face = Some((ix, iy));
                let used = e.state.instances.get(&inst.id).is_some_and(|s| s.used);
                match &inst.kind {
                    InstanceKind::Npc(n) if !e.npc_hidden(n) => {
                        let key = format!("npc:{}", n.npc);
                        let t = Target {
                            stand,
                            face,
                            key: Some(key.clone()),
                        };
                        let fresh = !self.talked.contains(&(key.clone(), sig.to_string()));
                        if ready_givers.contains(&n.npc) || talk_goals.contains(&n.npc) && fresh {
                            ready.push(t);
                        } else if !self.talked_ever.contains(&key) {
                            npcs.push(t);
                        } else if fresh {
                            retalk.push(t);
                        }
                    }
                    InstanceKind::Chest(_) if !used => chests.push(Target {
                        stand,
                        face,
                        key: None,
                    }),
                    InstanceKind::Shop(s) => {
                        let key = format!("shop:{}", inst.id);
                        let useful = s.shop.iter().any(|i| {
                            (wanted.contains(i) && e.item_count(i) == 0
                                || is_heal(e, i) && e.item_count(i) < 3)
                                && e.price_of(i) <= e.state.player.gold
                        });
                        if useful && !self.visited_shop.contains(&(key.clone(), sig.to_string())) {
                            shops.push(Target {
                                stand,
                                face,
                                key: Some(key),
                            });
                        }
                    }
                    InstanceKind::Inn(i) => {
                        let w = e.member(e.weakest_member());
                        if w.hp * 10 < w.max_hp * 6 && e.state.player.gold >= i.inn {
                            inns.push(Target {
                                stand,
                                face,
                                key: None,
                            });
                        }
                    }
                    _ => {}
                }
            }
        }
        let mut new_maps = Vec::new();
        for (mid, m) in &e.game.maps {
            if self.visited.contains(mid) {
                continue;
            }
            let mut cells = Vec::new();
            for y in 0..m.height {
                for x in 0..m.width {
                    cells.push((mid.clone(), x, y));
                }
            }
            new_maps.push(Target {
                stand: cells,
                face: None,
                key: None,
            });
        }
        let mut out = Vec::new();
        out.extend(ready);
        out.extend(inns);
        out.extend(chests);
        out.extend(npcs);
        out.extend(shops);
        out.extend(new_maps);
        // 同一類裡先去近的：route 會在每個目標上試，先回傳能到的；為了少繞路，把目前地圖的排前面
        let cur = e.state.map.clone();
        let near = |t: &Target| t.stand.first().is_some_and(|n| n.0 != cur);
        out.sort_by_key(|t| (priority_rank(t), near(t)));
        retalk.sort_by_key(|t| near(t));
        (out, retalk)
    }
}

fn priority_rank(t: &Target) -> u8 {
    match (&t.key, t.face) {
        (_, None) => 5,
        (Some(k), _) if k.starts_with("shop:") => 4,
        (Some(_), _) => 3,
        (None, _) => 2,
    }
}

fn move_cursor(cur: usize, want: usize) -> Input {
    if cur == want {
        Input::Confirm
    } else if want > cur {
        Input::Down
    } else {
        Input::Up
    }
}

fn is_heal(e: &Engine, id: &str) -> bool {
    e.game
        .project
        .items
        .get(id)
        .is_some_and(|i| i.kind == ItemKind::Consumable && i.heal > 0)
}

/// 關卡條件與收集任務需要的道具。
fn wanted_items(e: &Engine) -> BTreeSet<String> {
    let mut w = BTreeSet::new();
    for m in e.game.maps.values() {
        for inst in &m.instances {
            match &inst.kind {
                InstanceKind::Gate(g) if !e.check(&g.open_when) => {
                    collect_has_item(&g.open_when, &mut w)
                }
                InstanceKind::Door(d) => {
                    if let Some(k) = &d.locked_by {
                        w.insert(k.clone());
                    }
                }
                _ => {}
            }
        }
    }
    for (qid, q) in &e.game.project.quests {
        if e.quest_state(qid) == QuestState::Active {
            for o in &q.objectives {
                if let Some(i) = &o.collect {
                    w.insert(i.clone());
                }
            }
        }
    }
    w
}

fn collect_has_item(c: &Condition, out: &mut BTreeSet<String>) {
    if let Some(i) = &c.has_item {
        out.insert(i.clone());
    }
    for sub in c.all.iter().chain(c.any.iter()).flatten() {
        collect_has_item(sub, out);
    }
}

fn equip_best(e: &mut Engine) {
    let items: Vec<String> = e.inventory_list().into_iter().map(|r| r.0).collect();
    for id in items {
        let Some(it) = e.game.project.items.get(&id).cloned() else {
            continue;
        };
        let p = &e.state.player;
        let better = match it.kind {
            ItemKind::Weapon => {
                let cur = p
                    .weapon
                    .as_ref()
                    .and_then(|w| e.game.project.items.get(w))
                    .map_or(0, |w| w.attack);
                it.attack > cur
            }
            ItemKind::Armor => {
                let cur = p
                    .armor
                    .as_ref()
                    .and_then(|w| e.game.project.items.get(w))
                    .map_or(0, |w| w.defense);
                it.defense > cur
            }
            _ => false,
        };
        if better {
            if let Some(msg) = e.use_item(&id, false) {
                e.toast(msg);
            }
        }
    }
}

/// 任務狀態與背包的摘要；改變時 NPC 可能有新的話，所以要重新去聊。
fn signature(e: &Engine) -> String {
    let q: Vec<String> = e
        .game
        .project
        .quests
        .keys()
        .map(|id| format!("{id}={:?}", e.quest_state(id)))
        .collect();
    let inv: Vec<String> = e
        .state
        .inventory
        .iter()
        .map(|(k, v)| format!("{k}{}", v.min(&1)))
        .collect();
    format!(
        "{}|{}|{:?}",
        q.join(","),
        inv.join(","),
        e.state.flags.keys().collect::<Vec<_>>()
    )
}

/// 實例四周可以站的格子。
/// 目前地圖上能坐的載具：（面向它按確認的目標、載具位置、能走的圖塊）。
fn vehicle_targets(e: &Engine) -> Vec<(Target, (i32, i32), Vec<String>)> {
    let mid = e.state.map.clone();
    e.map()
        .instances
        .iter()
        .filter_map(|i| match &i.kind {
            InstanceKind::Vehicle(v) if e.check(&v.board_when) => {
                let (x, y) = e.inst_pos(i);
                let on = v.on_tiles().iter().map(|t| t.to_string()).collect();
                Some((
                    Target {
                        stand: stand_cells(e, &mid, x, y),
                        face: Some((x, y)),
                        key: None,
                    },
                    (x, y),
                    on,
                ))
            }
            _ => None,
        })
        .collect()
}

/// 不坐載具，在目前地圖上走得到的格子。
fn land_region(e: &Engine, here: &Node) -> BTreeSet<(i32, i32)> {
    let m = e.map();
    let mut seen = BTreeSet::from([(here.1, here.2)]);
    let mut q = VecDeque::from([(here.1, here.2)]);
    while let Some((x, y)) = q.pop_front() {
        for (dx, dy) in [(0, 1), (0, -1), (1, 0), (-1, 0)] {
            let n = (x + dx, y + dy);
            if m.in_bounds(n.0, n.1)
                && !seen.contains(&n)
                && e.cell_walkable_static(n.0, n.1)
                && walkable_node(e, &e.state.map, n.0, n.1)
            {
                seen.insert(n);
                q.push_back(n);
            }
        }
    }
    seen
}

/// 從載具出發（水上隨便開、上岸後只能走陸地），到不到得了符合 is_goal 的陸地格子。
fn boat_reaches(
    e: &Engine,
    from: (i32, i32),
    on: &[String],
    is_goal: impl Fn((i32, i32)) -> bool,
) -> bool {
    let m = e.map();
    let mid = &e.state.map;
    let water = |x: i32, y: i32| m.tile(x, y).is_some_and(|t| on.iter().any(|o| o == t));
    let mut seen = BTreeSet::from([from]);
    let mut q = VecDeque::from([from]);
    while let Some((x, y)) = q.pop_front() {
        let on_water = water(x, y);
        for (dx, dy) in [(0, 1), (0, -1), (1, 0), (-1, 0)] {
            let n = (x + dx, y + dy);
            if !m.in_bounds(n.0, n.1) || seen.contains(&n) {
                continue;
            }
            let ok = if water(n.0, n.1) {
                on_water && e.instances_at(m, n.0, n.1).is_empty()
            } else {
                walkable_node(e, mid, n.0, n.1)
            };
            if !ok {
                continue;
            }
            if !water(n.0, n.1) && is_goal(n) {
                return true;
            }
            seen.insert(n);
            q.push_back(n);
        }
    }
    false
}

fn stand_cells(e: &Engine, map: &str, x: i32, y: i32) -> Vec<Node> {
    [(0, 1), (0, -1), (1, 0), (-1, 0)]
        .iter()
        .map(|(dx, dy)| (x + dx, y + dy))
        .filter(|(nx, ny)| walkable_node(e, map, *nx, *ny))
        .map(|(nx, ny)| (map.to_string(), nx, ny))
        .collect()
}

/// 可以站著的格子（門和踏上觸發的地方不算，避免站上去就被傳走）。
fn walkable_node(e: &Engine, map: &str, x: i32, y: i32) -> bool {
    if !e.passable_on(map, x, y) {
        return false;
    }
    let m = &e.game.maps[map];
    !e.instances_at(m, x, y)
        .iter()
        .any(|i| matches!(i.kind, InstanceKind::Door(_)))
}

fn facing_input(x: i32, y: i32, tx: i32, ty: i32) -> Input {
    match (tx - x, ty - y) {
        (0, -1) => Input::Up,
        (0, 1) => Input::Down,
        (-1, 0) => Input::Left,
        _ => Input::Right,
    }
}

/// 任務要打的怪所在的遇敵格。
fn grind_cells(e: &Engine) -> BTreeSet<Node> {
    let mut wanted = BTreeSet::new();
    for (qid, q) in &e.game.project.quests {
        if e.quest_state(qid) != QuestState::Active {
            continue;
        }
        for o in &q.objectives {
            if let Some(en) = &o.defeat {
                wanted.insert(en.clone());
            }
        }
    }
    let mut cells = BTreeSet::new();
    if wanted.is_empty() {
        return cells;
    }
    for (mid, m) in &e.game.maps {
        for y in 0..m.height {
            for x in 0..m.width {
                let Some(zi) = m.zone_at.get(m.index(x, y)).copied().flatten() else {
                    continue;
                };
                let hit = m.zones[zi].encounters.iter().any(|enc| {
                    e.game
                        .project
                        .encounters
                        .get(enc)
                        .is_some_and(|en| en.enemies.iter().any(|x| wanted.contains(x)))
                });
                if hit && walkable_node(e, mid, x, y) {
                    cells.insert((mid.clone(), x, y));
                }
            }
        }
    }
    cells
}

/// 世界廣度優先搜尋：回傳往目標走的第一個按鍵。
fn route(e: &Engine, start: &Node, goals: &[Node]) -> Option<Input> {
    let goals: BTreeSet<&Node> = goals.iter().collect();
    route_set(e, start, |n| goals.contains(n))
}

fn route_set(e: &Engine, start: &Node, is_goal: impl Fn(&Node) -> bool) -> Option<Input> {
    let dirs = [
        (Input::Up, 0, -1),
        (Input::Down, 0, 1),
        (Input::Left, -1, 0),
        (Input::Right, 1, 0),
    ];
    let mut first: BTreeMap<Node, Input> = BTreeMap::new();
    let mut q = VecDeque::from([start.clone()]);
    let mut seen = BTreeSet::from([start.clone()]);
    while let Some(cur) = q.pop_front() {
        let m = &e.game.maps[&cur.0];
        for (inp, dx, dy) in dirs {
            let (nx, ny) = (cur.1 + dx, cur.2 + dy);
            let riding = e.state.riding.is_some();
            // 坐船時：不能開出地圖，下了船也不能再回到水上
            if riding
                && (!m.in_bounds(nx, ny)
                    || (e.cell_walkable_static(cur.1, cur.2) && !e.cell_walkable_static(nx, ny)))
            {
                continue;
            }
            let next: Option<Node> = if !m.in_bounds(nx, ny) {
                e.neighbor_target(&cur.0, nx, ny)
            } else if e.passable_on(&cur.0, nx, ny) {
                let door = e
                    .instances_at(m, nx, ny)
                    .into_iter()
                    .find_map(|i| match &i.kind {
                        InstanceKind::Door(d) => Some(d.clone()),
                        _ => None,
                    });
                match door {
                    Some(d) => e.game.maps.get(&d.door).and_then(|t| {
                        t.spawns
                            .get(&d.spawn)
                            .or_else(|| t.spawns.get("default"))
                            .map(|&(x, y)| (d.door.clone(), x, y))
                    }),
                    None => Some((cur.0.clone(), nx, ny)),
                }
            } else {
                None
            };
            let Some(next) = next else {
                continue;
            };
            if !seen.insert(next.clone()) {
                continue;
            }
            let f = if &cur == start { inp } else { first[&cur] };
            if is_goal(&next) {
                return Some(f);
            }
            first.insert(next.clone(), f);
            q.push_back(next);
        }
    }
    None
}

/// 沒破關時，列出看得到的阻礙。
fn explain(e: &Engine, visited: &BTreeSet<String>) -> Vec<String> {
    let mut v = Vec::new();
    let here: Node = (e.state.map.clone(), e.state.x, e.state.y);
    for (mid, m) in &e.game.maps {
        for inst in &m.instances {
            match &inst.kind {
                InstanceKind::Gate(g) if !e.check(&g.open_when) => {
                    v.push(format!(
                        "地圖 {mid} 的關卡 {} 還關著（位置 {},{}），條件：{}",
                        g.gate,
                        inst.x,
                        inst.y,
                        serde_json::to_string(&g.open_when).unwrap_or_default()
                    ));
                }
                InstanceKind::Door(d) => {
                    if let Some(k) = &d.locked_by {
                        if e.item_count(k) == 0
                            && !e.state.instances.get(&inst.id).is_some_and(|s| s.used)
                        {
                            v.push(format!(
                                "地圖 {mid} 的門（{},{}）鎖著，需要道具 {k}，但身上沒有",
                                inst.x, inst.y
                            ));
                        }
                    }
                }
                InstanceKind::Chest(c) => {
                    let used = e.state.instances.get(&inst.id).is_some_and(|s| s.used);
                    let stand = stand_cells(e, mid, inst.x, inst.y);
                    if !used && route(e, &here, &stand).is_none() && !stand.contains(&here) {
                        v.push(format!(
                            "地圖 {mid} 的寶箱（{},{}，裝 {}）走不到",
                            inst.x, inst.y, c.chest
                        ));
                    }
                }
                _ => {}
            }
        }
    }
    for (qid, q) in &e.game.project.quests {
        let st = e.quest_state(qid);
        if st != QuestState::Done {
            let objs: Vec<String> = q
                .objectives
                .iter()
                .map(|o| {
                    if let Some(en) = &o.defeat {
                        format!("打倒 {en} ×{}", o.count)
                    } else if let Some(i) = &o.collect {
                        format!("收集 {i} ×{}（現有 {}）", o.count, e.item_count(i))
                    } else if let Some(n) = &o.talk {
                        format!("和 {n} 說話")
                    } else {
                        "（空目標）".into()
                    }
                })
                .collect();
            v.push(format!(
                "任務 {qid}（{}）狀態是 {}，目標：{}，委託人 {}",
                q.name,
                st.label(),
                objs.join("、"),
                q.giver
            ));
        }
    }
    for mid in e.game.maps.keys() {
        if !visited.contains(mid) {
            v.push(format!(
                "地圖 {mid} 一次都沒去過，可能沒有門或相鄰地圖通往它，或入口被擋住"
            ));
        }
    }
    v
}

fn report(
    e: &Engine,
    opts: &SimOptions,
    reached: bool,
    presses: u32,
    bot: Bot,
    stuck: Vec<String>,
) -> SimReport {
    let mut timeline = bot.timeline;
    if timeline.len() > 80 {
        let tail = timeline.split_off(timeline.len() - 40);
        let cut = timeline.len() - 40;
        timeline.truncate(40);
        timeline.push(format!("……中間省略 {cut} 筆……"));
        timeline.extend(tail);
    }
    let p = &e.state.player;
    SimReport {
        goal: opts.goal.label(),
        goal_reached: reached,
        presses,
        walked: e.state.steps,
        battles_won: bot.won,
        battles_lost: bot.lost,
        level: p.level,
        hp: format!("{}/{}", p.hp, p.max_hp),
        gold: p.gold,
        maps_visited: bot.visited.iter().cloned().collect(),
        maps_not_visited: e
            .game
            .maps
            .keys()
            .filter(|m| !bot.visited.contains(*m))
            .cloned()
            .collect(),
        quests: e
            .game
            .project
            .quests
            .keys()
            .map(|q| (q.clone(), e.quest_state(q).label().to_string()))
            .collect(),
        inventory: e.state.inventory.clone(),
        timeline,
        stuck,
        violations: Vec::new(),
    }
}

/// 自動試玩在戰鬥中替某位隊員決定的行動。
enum Plan {
    Attack,
    /// 用技能清單裡的第幾個。
    Skill(usize),
    Item,
}

/// 有人 HP 低於三成五就先補血（技能優先，再來道具）；
/// 否則 MP 夠用兩次就用最強的攻擊技能，不然普通攻擊。
fn battle_plan(e: &Engine, actor: usize) -> Plan {
    use rpg_schema::model::SkillKind;
    let me = e.member(actor);
    let skills = e.skills_of(actor);
    let low = e.alive_members().into_iter().any(|i| {
        let m = e.member(i);
        m.hp * 100 < m.max_hp * 35
    });
    if low {
        if let Some(i) = skills
            .iter()
            .position(|(_, s)| s.kind == SkillKind::Heal && s.mp <= me.mp)
        {
            return Plan::Skill(i);
        }
        if crate::battle::battle_items(e)
            .iter()
            .any(|(id, _, _)| is_heal(e, id))
        {
            return Plan::Item;
        }
    }
    let best = skills
        .iter()
        .enumerate()
        .filter(|(_, (_, s))| s.kind == SkillKind::Attack && s.mp * 2 <= me.mp && s.power() > 1.0)
        .max_by(|a, b| a.1 .1.power().total_cmp(&b.1 .1.power()))
        .map(|(i, _)| i);
    match best {
        Some(i) => Plan::Skill(i),
        None => Plan::Attack,
    }
}
