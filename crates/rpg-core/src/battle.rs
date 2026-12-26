//! 回合制戰鬥：隊伍依序選指令（攻擊、技能、道具、逃跑），全員行動完換敵人。

use std::collections::VecDeque;

use rpg_schema::model::{Encounter, Enemy, ItemKind, SkillKind, Step};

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
}

pub const COMMANDS: [&str; 4] = ["攻擊", "技能", "道具", "逃跑"];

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
            after: After::Command,
            actor: 0,
            enemy_flash: 0,
            player_flash: 0,
            hurt: 0,
            fx: None,
            fx_seq: 0,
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

fn enemy_turn(e: &mut Engine, b: &mut Battle) {
    let alive = e.alive_members();
    if alive.is_empty() {
        b.then(After::Lose);
        return;
    }
    let skill = if !b.enemy.skills.is_empty() && e.rng().chance(ENEMY_SKILL_CHANCE) {
        let i = pick(e, b.enemy.skills.len());
        e.game.project.skills.get(&b.enemy.skills[i]).cloned()
    } else {
        None
    };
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
            for t in targets {
                let def = e.defense_of(t);
                let dmg = damage(e.rng(), b.enemy.attack, sk.power(), def);
                hurt_member(e, b, t, dmg);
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
    let left = e.alive_members();
    match left.first() {
        None => {
            if e.member_count() > 1 {
                b.say("隊伍全滅了……");
            }
            b.then(After::Lose);
        }
        Some(&first) => {
            b.actor = first;
            b.then(After::Command);
        }
    }
}

fn hurt_member(e: &mut Engine, b: &mut Battle, t: usize, dmg: i64) {
    let m = e.member_mut(t);
    m.hp = (m.hp - dmg).max(0);
    let (name, down) = (m.name.clone(), m.hp == 0);
    b.player_flash = 1;
    b.hurt = t;
    b.say(format!("{name}受到 {dmg} 點傷害。"));
    if down {
        b.say(format!("{name}倒下了……"));
    }
}

fn advance(e: &mut Engine, b: &mut Battle) -> Outcome {
    match b.after {
        After::Command => {
            b.phase = BattlePhase::Command;
            b.cursor = 0;
            Outcome::Continue
        }
        After::NextActor => {
            let next = e.alive_members().into_iter().find(|&i| i > b.actor);
            match next {
                Some(i) => {
                    b.actor = i;
                    b.phase = BattlePhase::Command;
                    b.cursor = 0;
                }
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
