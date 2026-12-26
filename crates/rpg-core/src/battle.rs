//! 回合制戰鬥：隊伍依序選指令（攻擊、技能、道具、防禦、逃跑），全員行動完換敵人。
//! 敵人下一招會先預告（`Battle::intent`）；狀態異常（中毒、麻痺、睡眠）只在戰鬥中有效。

use std::collections::VecDeque;

use rpg_schema::model::{Encounter, Enemy, ItemKind, Skill, SkillKind, StatusKind, Step};

use crate::{Engine, Input};

#[derive(Debug, Clone, PartialEq)]
pub struct Foe {
    pub id: String,
    pub name: String,
    pub sprite: String,
    pub hp: i64,
    pub max_hp: i64,
    pub attack: i64,
    pub defense: i64,
    pub exp: i64,
    pub gold: i64,
    pub drop: Option<String>,
    pub drop_rate: f64,
    /// 會用的技能 ID（每回合三成機率改用其中一招，不耗 MP）。
    pub skills: Vec<String>,
    /// 身上的狀態異常。
    pub status: Vec<Affliction>,
}

/// 一個狀態異常與剩下的回合數。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Affliction {
    pub kind: StatusKind,
    pub turns: u32,
}

/// 是否有某個狀態。
pub fn has_status(list: &[Affliction], k: StatusKind) -> bool {
    list.iter().any(|a| a.kind == k)
}

/// 敵人預告的下一招（v0.8.8，issue #37）：顯示在畫面上，讓玩家決定要不要防禦或補血。
#[derive(Debug, Clone, PartialEq)]
pub struct Intent {
    /// 技能 ID；None 是普通攻擊。
    pub skill: Option<String>,
    /// 顯示用的招式名稱。
    pub label: String,
    /// 打全體。
    pub all: bool,
    /// 回復自己。
    pub heal: bool,
    /// 會附加的狀態。
    pub inflict: Option<StatusKind>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BattlePhase {
    /// 選指令：攻擊、技能、道具、逃跑。
    Command,
    /// 選技能。
    Skills,
    /// 選道具。
    Items,
    /// 顯示訊息，按確認繼續。
    Message,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum After {
    /// 同一位隊員重選指令。
    Command,
    /// 新的一回合：從第一位站著的隊員開始（會檢查睡眠、麻痺）。
    Begin,
    /// 換下一位隊員；都選完了就換敵人。
    NextActor,
    EnemyTurn,
    Win,
    Lose,
    Escaped,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Battle {
    pub encounter: String,
    pub enemy: Foe,
    pub can_escape: bool,
    pub on_win: Vec<Step>,
    pub phase: BattlePhase,
    pub cursor: usize,
    pub messages: VecDeque<String>,
    after: After,
    /// 正在選指令的隊員（0 是主角）。
    pub actor: usize,
    /// 敵人剛被打（播放器閃爍用），0 表示沒有。
    pub enemy_flash: u8,
    /// 隊員剛被打（播放器震動用）。
    pub player_flash: u8,
    /// 剛被打的是哪位隊員。
    pub hurt: usize,
    /// 最近一次技能特效（播放器看 fx_seq 變了就播一次）。
    pub fx: Option<SkillFx>,
    pub fx_seq: u32,
    /// 敵人預告的下一招。
    pub intent: Option<Intent>,
    /// 這回合選了防禦的隊員（位元）。
    guard: u32,
    rewarded: bool,
}

/// 技能特效：種類（fire、ice、thunder、poison、heal、slash）與打到誰。
#[derive(Debug, Clone, PartialEq)]
pub struct SkillFx {
    pub style: String,
    /// true：打在敵人身上；false：打在 members 這幾位隊員身上。
    pub on_enemy: bool,
    pub members: Vec<usize>,
}

impl Battle {
    fn effect(&mut self, sk: &rpg_schema::model::Skill, on_enemy: bool, members: Vec<usize>) {
        self.fx = Some(SkillFx {
            style: sk.effect_style().to_string(),
            on_enemy,
            members,
        });
        self.fx_seq = self.fx_seq.wrapping_add(1);
    }

    /// 這位隊員這回合有沒有選防禦（受到的傷害減半）。
    pub fn guarding(&self, member: usize) -> bool {
        member < 32 && self.guard & (1 << member) != 0
    }
}

pub const COMMANDS: [&str; 5] = ["攻擊", "技能", "道具", "防禦", "逃跑"];

/// 防禦時受到的傷害倍率。
const GUARD_FACTOR: f64 = 0.5;
/// 麻痺時動不了的機率。
const PARALYSIS_CHANCE: f64 = 0.5;

/// 敵人每回合改用技能的機率。
pub const ENEMY_SKILL_CHANCE: f64 = 0.3;

pub(crate) enum Outcome {
    Continue,
    Won,
    Lost,
    Escaped,
}

impl Battle {
    pub fn new(encounter: &str, enc: &Encounter, e: &Enemy) -> Battle {
        let foe = Foe {
            id: e.id.clone(),
            name: e.name.clone(),
            sprite: e
                .sprite
                .clone()
                .unwrap_or_else(|| format!("enemy_{}", e.id)),
            hp: e.hp,
            max_hp: e.hp,
            attack: e.attack,
            defense: e.defense,
            exp: e.exp,
            gold: e.gold,
            drop: e.drop.clone(),
            drop_rate: e.drop_rate.unwrap_or(0.0),
            skills: e.skills.clone(),
            status: Vec::new(),
        };
        let mut messages = VecDeque::new();
        messages.push_back(format!("{}出現了！", foe.name));
        Battle {
            encounter: encounter.to_string(),
            enemy: foe,
            can_escape: enc.can_escape,
            on_win: enc.on_win.clone(),
            phase: BattlePhase::Message,
            cursor: 0,
            messages,
            after: After::Begin,
            actor: 0,
            enemy_flash: 0,
            player_flash: 0,
            hurt: 0,
            fx: None,
            fx_seq: 0,
            intent: None,
            guard: 0,
            rewarded: false,
        }
    }

    fn say(&mut self, m: impl Into<String>) {
        self.messages.push_back(m.into());
    }

    fn then(&mut self, after: After) {
        self.after = after;
        self.phase = BattlePhase::Message;
    }
}

/// 傷害公式：max(1, round(atk × power − def) × 0.9～1.1)。
pub fn damage(rng: &mut crate::Rng, atk: i64, power: f64, def: i64) -> i64 {
    let base = (atk as f64 * power - def as f64).max(1.0);
    let roll = 0.9 + rng.next_f64() * 0.2;
    ((base * roll).round() as i64).max(1)
}

/// 可以在戰鬥中使用的道具。
pub fn battle_items(e: &Engine) -> Vec<(String, String, u32)> {
    e.inventory_list()
        .into_iter()
        .filter(|(id, _, _, _)| {
            e.game
                .project
                .items
                .get(id)
                .is_some_and(|i| i.kind == ItemKind::Consumable)
        })
        .map(|(id, name, n, _)| (id, name, n))
        .collect()
}

pub(crate) fn handle_input(e: &mut Engine, b: &mut Battle, input: Input) -> Outcome {
    b.enemy_flash = 0;
    b.player_flash = 0;
    // 熱重載或資料變動後，行動中的隊員可能已經不在
    if b.actor >= e.member_count() {
        b.actor = 0;
    }
    match b.phase {
        BattlePhase::Message => {
            if matches!(input, Input::Confirm | Input::Cancel) {
                b.messages.pop_front();
                if b.messages.is_empty() {
                    return advance(e, b);
                }
            }
            Outcome::Continue
        }
        BattlePhase::Command => {
            match input {
                Input::Up | Input::Left => {
                    b.cursor = (b.cursor + COMMANDS.len() - 1) % COMMANDS.len()
                }
                Input::Down | Input::Right => b.cursor = (b.cursor + 1) % COMMANDS.len(),
                Input::Confirm => match b.cursor {
                    0 => attack(e, b),
                    1 => {
                        if e.skills_of(b.actor).is_empty() {
                            b.say(format!("{}還不會任何技能。", e.member(b.actor).name));
                            b.then(After::Command);
                        } else {
                            b.phase = BattlePhase::Skills;
                            b.cursor = 0;
                        }
                    }
                    2 => {
                        if battle_items(e).is_empty() {
                            b.say("沒有可以用的道具。");
                            b.then(After::Command);
                        } else {
                            b.phase = BattlePhase::Items;
                            b.cursor = 0;
                        }
                    }
                    3 => {
                        b.guard |= 1 << b.actor.min(31);
                        b.say(format!("{}擺出防禦架勢。", e.member(b.actor).name));
                        b.then(After::NextActor);
                    }
                    _ => try_escape(e, b),
                },
                _ => {}
            }
            Outcome::Continue
        }
        BattlePhase::Skills => {
            let skills = e.skills_of(b.actor);
            match input {
                Input::Cancel => {
                    b.phase = BattlePhase::Command;
                    b.cursor = 1;
                }
                Input::Up if !skills.is_empty() => {
                    b.cursor = (b.cursor + skills.len() - 1) % skills.len()
                }
                Input::Down if !skills.is_empty() => b.cursor = (b.cursor + 1) % skills.len(),
                Input::Confirm => {
                    if let Some((_, sk)) = skills.get(b.cursor).cloned() {
                        use_skill(e, b, &sk);
                        b.cursor = 0;
                    }
                }
                _ => {}
            }
            Outcome::Continue
        }
        BattlePhase::Items => {
            let items = battle_items(e);
            match input {
                Input::Cancel => {
                    b.phase = BattlePhase::Command;
                    b.cursor = 2;
                }
                Input::Up if !items.is_empty() => {
                    b.cursor = (b.cursor + items.len() - 1) % items.len()
                }
                Input::Down if !items.is_empty() => b.cursor = (b.cursor + 1) % items.len(),
                Input::Confirm => {
                    if let Some((id, _, _)) = items.get(b.cursor) {
                        let before = e.item_count(id);
                        let msg = e.use_item_on(id, true, None).unwrap_or_default();
                        let used = e.item_count(id) < before;
                        b.say(msg);
                        b.then(if used {
                            After::NextActor
                        } else {
                            After::Command
                        });
                        b.cursor = 0;
                    }
                }
                _ => {}
            }
            Outcome::Continue
        }
    }
}

fn attack(e: &mut Engine, b: &mut Battle) {
    let atk = e.attack_of(b.actor);
    let dmg = damage(e.rng(), atk, 1.0, b.enemy.defense);
    hit_enemy(b, dmg, format!("{}攻擊！", e.member(b.actor).name));
}

fn hit_enemy(b: &mut Battle, dmg: i64, lead: String) {
    b.enemy.hp = (b.enemy.hp - dmg).max(0);
    b.enemy_flash = 1;
    b.say(format!("{lead}對{}造成 {dmg} 點傷害。", b.enemy.name));
    if b.enemy.hp > 0 && has_status(&b.enemy.status, StatusKind::Sleep) {
        b.enemy.status.retain(|a| a.kind != StatusKind::Sleep);
        b.say(format!("{}醒過來了。", b.enemy.name));
    }
    b.then(if b.enemy.hp == 0 {
        After::Win
    } else {
        After::NextActor
    });
}

fn use_skill(e: &mut Engine, b: &mut Battle, sk: &rpg_schema::model::Skill) {
    let who = b.actor;
    let name = e.member(who).name.clone();
    if e.member(who).mp < sk.mp {
        b.say(format!("{name}的 MP 不夠。"));
        b.then(After::Command);
        return;
    }
    match sk.kind {
        SkillKind::Attack => {
            e.member_mut(who).mp -= sk.mp;
            let atk = e.attack_of(who);
            let dmg = damage(e.rng(), atk, sk.power(), b.enemy.defense);
            b.effect(sk, true, Vec::new());
            hit_enemy(b, dmg, format!("{name}使出了{}！", sk.name));
            if b.enemy.hp > 0 {
                inflict_foe(e, b, sk);
            }
        }
        SkillKind::Status => {
            e.member_mut(who).mp -= sk.mp;
            b.effect(sk, true, Vec::new());
            b.say(format!("{name}使出了{}！", sk.name));
            if !inflict_foe(e, b, sk) {
                b.say(format!("{}沒有中招。", b.enemy.name));
            }
            b.then(After::NextActor);
        }
        SkillKind::Heal => {
            let targets: Vec<usize> = if sk.all {
                e.alive_members()
            } else {
                vec![e.weakest_member()]
            };
            let hurt = targets.iter().any(|&t| {
                let m = e.member(t);
                m.hp < m.max_hp
            });
            if !hurt {
                b.say("大家的 HP 都是滿的。");
                b.then(After::Command);
                return;
            }
            e.member_mut(who).mp -= sk.mp;
            b.say(format!("{name}使出了{}！", sk.name));
            b.effect(sk, false, targets.clone());
            for t in targets {
                let m = e.member_mut(t);
                let before = m.hp;
                m.hp = (m.hp + sk.heal).min(m.max_hp);
                let healed = m.hp - before;
                let tn = m.name.clone();
                b.say(format!("{tn}回復了 {healed} HP。"));
            }
            b.then(After::NextActor);
        }
    }
}

fn try_escape(e: &mut Engine, b: &mut Battle) {
    if !b.can_escape {
        b.say("這場戰鬥無法逃跑！");
        b.then(After::Command);
    } else if e.rng().chance(0.5) {
        b.say("順利逃走了。");
        b.then(After::Escaped);
    } else {
        b.say("逃跑失敗！");
        b.then(After::EnemyTurn);
    }
}

/// 從 0..n 隨機挑一個。
fn pick(e: &mut Engine, n: usize) -> usize {
    ((e.rng().next_f64() * n as f64) as usize).min(n.saturating_sub(1))
}

/// 決定敵人下一招並預告（戰鬥開始與每回合結束時）。
pub(crate) fn plan_intent(e: &mut Engine, b: &mut Battle) {
    let skill = if !b.enemy.skills.is_empty() && e.rng().chance(ENEMY_SKILL_CHANCE) {
        let i = pick(e, b.enemy.skills.len());
        let id = b.enemy.skills[i].clone();
        e.game.project.skills.get(&id).cloned()
    } else {
        None
    };
    b.intent = Some(match skill {
        Some(sk) => Intent {
            skill: Some(sk.id.clone()),
            label: sk.name.clone(),
            all: sk.all && sk.kind != SkillKind::Heal,
            heal: sk.kind == SkillKind::Heal,
            inflict: sk.inflict,
        },
        None => Intent {
            skill: None,
            label: "攻擊".into(),
            all: false,
            heal: false,
            inflict: None,
        },
    });
}

/// 狀態持續的回合數。
fn status_turns(e: &mut Engine, k: StatusKind) -> u32 {
    match k {
        StatusKind::Poison => 5,
        StatusKind::Paralysis => 3,
        StatusKind::Sleep => 2 + e.rng().chance(0.5) as u32,
    }
}

/// 加上狀態（已有就重算回合數）。
fn add_status(list: &mut Vec<Affliction>, k: StatusKind, turns: u32) {
    match list.iter_mut().find(|a| a.kind == k) {
        Some(a) => a.turns = a.turns.max(turns),
        None => list.push(Affliction { kind: k, turns }),
    }
}

/// 狀態附加成功的訊息。
fn status_msg(name: &str, k: StatusKind) -> String {
    match k {
        StatusKind::Poison => format!("{name}中毒了！"),
        StatusKind::Paralysis => format!("{name}麻痺了！"),
        StatusKind::Sleep => format!("{name}睡著了！"),
    }
}

/// 技能對敵人附加狀態；有中就回傳 true。
fn inflict_foe(e: &mut Engine, b: &mut Battle, sk: &Skill) -> bool {
    let Some(k) = sk.inflict else {
        return false;
    };
    if !e.rng().chance(sk.inflict_rate()) {
        return false;
    }
    let turns = status_turns(e, k);
    add_status(&mut b.enemy.status, k, turns);
    b.say(status_msg(&b.enemy.name, k));
    true
}

/// 技能對隊員附加狀態；有中就回傳 true。
fn inflict_member(e: &mut Engine, b: &mut Battle, t: usize, sk: &Skill) -> bool {
    let Some(k) = sk.inflict else {
        return false;
    };
    if e.member(t).hp == 0 || !e.rng().chance(sk.inflict_rate()) {
        return false;
    }
    let turns = status_turns(e, k);
    add_status(&mut e.member_mut(t).status, k, turns);
    b.say(status_msg(&e.member(t).name, k));
    true
}

/// 輪到行動時，睡著或麻痺就回傳訊息（動不了）。
fn blocked(e: &mut Engine, list: &[Affliction], name: &str) -> Option<String> {
    if has_status(list, StatusKind::Sleep) {
        return Some(format!("{name}睡著了，動不了。"));
    }
    if has_status(list, StatusKind::Paralysis) && e.rng().chance(PARALYSIS_CHANCE) {
        return Some(format!("{name}身體麻痺，動不了！"));
    }
    None
}

/// 讓這位隊員開始選指令；動不了就跳過他。
fn start_command(e: &mut Engine, b: &mut Battle, i: usize) {
    b.actor = i;
    let name = e.member(i).name.clone();
    let st = e.member(i).status.clone();
    match blocked(e, &st, &name) {
        Some(m) => {
            b.say(m);
            b.then(After::NextActor);
        }
        None => {
            b.phase = BattlePhase::Command;
            b.cursor = 0;
        }
    }
}

fn enemy_turn(e: &mut Engine, b: &mut Battle) {
    let alive = e.alive_members();
    if alive.is_empty() {
        b.then(After::Lose);
        return;
    }
    let st = b.enemy.status.clone();
    let foe = b.enemy.name.clone();
    match blocked(e, &st, &foe) {
        Some(m) => b.say(m),
        None => enemy_act(e, b, alive),
    }
    end_round(e, b);
    if b.enemy.hp == 0 {
        b.then(After::Win);
        return;
    }
    if e.alive_members().is_empty() {
        if e.member_count() > 1 {
            b.say("隊伍全滅了……");
        }
        b.then(After::Lose);
        return;
    }
    plan_intent(e, b);
    b.then(After::Begin);
}

/// 敵人照預告出招。
fn enemy_act(e: &mut Engine, b: &mut Battle, alive: Vec<usize>) {
    let skill = b
        .intent
        .as_ref()
        .and_then(|i| i.skill.clone())
        .and_then(|id| e.game.project.skills.get(&id).cloned());
    match skill {
        Some(sk) if sk.kind == SkillKind::Heal => {
            b.effect(&sk, true, Vec::new());
            let before = b.enemy.hp;
            b.enemy.hp = (b.enemy.hp + sk.heal).min(b.enemy.max_hp);
            b.say(format!(
                "{}使出了{}！回復了 {} HP。",
                b.enemy.name,
                sk.name,
                b.enemy.hp - before
            ));
        }
        Some(sk) => {
            b.say(format!("{}使出了{}！", b.enemy.name, sk.name));
            let targets = if sk.all {
                alive
            } else {
                vec![alive[pick(e, alive.len())]]
            };
            b.effect(&sk, false, targets.clone());
            let mut any = false;
            for t in targets {
                if sk.kind != SkillKind::Status {
                    let def = e.defense_of(t);
                    let dmg = damage(e.rng(), b.enemy.attack, sk.power(), def);
                    hurt_member(e, b, t, dmg);
                }
                any |= inflict_member(e, b, t, &sk);
            }
            if sk.kind == SkillKind::Status && !any {
                b.say("沒有人中招。");
            }
        }
        None => {
            let t = alive[pick(e, alive.len())];
            let def = e.defense_of(t);
            let dmg = damage(e.rng(), b.enemy.attack, 1.0, def);
            b.say(format!("{}的攻擊！", b.enemy.name));
            hurt_member(e, b, t, dmg);
        }
    }
}

/// 回合結束：中毒扣血、狀態回合數減一、防禦解除。
fn end_round(e: &mut Engine, b: &mut Battle) {
    for i in e.alive_members() {
        if !has_status(&e.member(i).status, StatusKind::Poison) {
            continue;
        }
        let m = e.member_mut(i);
        let dmg = (m.max_hp / 10).max(1);
        m.hp = (m.hp - dmg).max(0);
        let (name, down) = (m.name.clone(), m.hp == 0);
        b.say(format!("{name}受到毒的傷害 {dmg} 點。"));
        if down {
            e.member_mut(i).status.clear();
            b.say(format!("{name}倒下了……"));
        }
    }
    if b.enemy.hp > 0 && has_status(&b.enemy.status, StatusKind::Poison) {
        let dmg = (b.enemy.max_hp / 10).max(1);
        b.enemy.hp = (b.enemy.hp - dmg).max(0);
        b.enemy_flash = 1;
        b.say(format!("{}受到毒的傷害 {dmg} 點。", b.enemy.name));
    }
    for i in 0..e.member_count() {
        let name = e.member(i).name.clone();
        for k in tick(&mut e.member_mut(i).status) {
            b.say(recover_msg(&name, k));
        }
    }
    let foe = b.enemy.name.clone();
    if b.enemy.hp > 0 {
        for k in tick(&mut b.enemy.status) {
            b.say(recover_msg(&foe, k));
        }
    }
    b.guard = 0;
}

/// 回合數減一，回傳到期的狀態。
fn tick(list: &mut Vec<Affliction>) -> Vec<StatusKind> {
    let mut gone = Vec::new();
    list.retain_mut(|a| {
        a.turns = a.turns.saturating_sub(1);
        if a.turns == 0 {
            gone.push(a.kind);
        }
        a.turns > 0
    });
    gone
}

fn recover_msg(name: &str, k: StatusKind) -> String {
    match k {
        StatusKind::Sleep => format!("{name}醒過來了。"),
        _ => format!("{name}的{}好了。", k.name()),
    }
}

fn hurt_member(e: &mut Engine, b: &mut Battle, t: usize, dmg: i64) {
    let dmg = if b.guarding(t) {
        ((dmg as f64 * GUARD_FACTOR).round() as i64).max(1)
    } else {
        dmg
    };
    let m = e.member_mut(t);
    m.hp = (m.hp - dmg).max(0);
    let (name, down) = (m.name.clone(), m.hp == 0);
    let woke = !down && has_status(&m.status, StatusKind::Sleep);
    if down {
        m.status.clear();
    } else if woke {
        m.status.retain(|a| a.kind != StatusKind::Sleep);
    }
    b.player_flash = 1;
    b.hurt = t;
    b.say(format!("{name}受到 {dmg} 點傷害。"));
    if down {
        b.say(format!("{name}倒下了……"));
    } else if woke {
        b.say(format!("{name}醒過來了。"));
    }
}

fn advance(e: &mut Engine, b: &mut Battle) -> Outcome {
    match b.after {
        After::Command => {
            b.phase = BattlePhase::Command;
            b.cursor = 0;
            Outcome::Continue
        }
        After::Begin => {
            match e.alive_members().first() {
                Some(&i) => start_command(e, b, i),
                None => b.then(After::Lose),
            }
            Outcome::Continue
        }
        After::NextActor => {
            let next = e.alive_members().into_iter().find(|&i| i > b.actor);
            match next {
                Some(i) => start_command(e, b, i),
                None => enemy_turn(e, b),
            }
            Outcome::Continue
        }
        After::EnemyTurn => {
            enemy_turn(e, b);
            Outcome::Continue
        }
        After::Win => {
            // 第一次進入 Win：發獎勵並顯示訊息；訊息看完後才真的結束。
            if !b.rewarded {
                b.rewarded = true;
                b.say(format!("打倒了{}！", b.enemy.name));
                b.say(format!(
                    "獲得 {} 經驗值、{} 金幣。",
                    b.enemy.exp, b.enemy.gold
                ));
                e.state.player.gold += b.enemy.gold;
                if let Some(d) = b.enemy.drop.clone() {
                    if e.rng().chance(b.enemy.drop_rate) {
                        e.add_item(&d, 1);
                        b.say(format!(
                            "{}掉下了【{}】。",
                            b.enemy.name,
                            e.game.item_name(&d)
                        ));
                    }
                }
                // 經驗值只給還站著的隊員
                for i in e.alive_members() {
                    for m in e.gain_exp_of(i, b.enemy.exp) {
                        b.say(m);
                    }
                }
                b.phase = BattlePhase::Message;
                Outcome::Continue
            } else {
                Outcome::Won
            }
        }
        After::Lose => Outcome::Lost,
        After::Escaped => Outcome::Escaped,
    }
}
