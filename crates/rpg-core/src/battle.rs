//! 一對一回合制戰鬥：攻擊、道具、逃跑。

use std::collections::VecDeque;

use rpg_schema::model::{Encounter, Enemy, ItemKind, Step};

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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BattlePhase {
    /// 選指令：攻擊、道具、逃跑。
    Command,
    /// 選道具。
    Items,
    /// 顯示訊息，按確認繼續。
    Message,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum After {
    Command,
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
    /// 敵人剛被打（播放器閃爍用），0 表示沒有。
    pub enemy_flash: u8,
    /// 玩家剛被打（播放器震動用）。
    pub player_flash: u8,
    rewarded: bool,
}

pub const COMMANDS: [&str; 3] = ["攻擊", "道具", "逃跑"];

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
            enemy_flash: 0,
            player_flash: 0,
            rewarded: false,
        }
    }

    fn say(&mut self, m: impl Into<String>) {
        self.messages.push_back(m.into());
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
                    0 => player_attack(e, b),
                    1 => {
                        if battle_items(e).is_empty() {
                            b.say("沒有可以用的道具。");
                            b.after = After::Command;
                            b.phase = BattlePhase::Message;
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
        BattlePhase::Items => {
            let items = battle_items(e);
            match input {
                Input::Cancel => {
                    b.phase = BattlePhase::Command;
                    b.cursor = 1;
                }
                Input::Up if !items.is_empty() => {
                    b.cursor = (b.cursor + items.len() - 1) % items.len()
                }
                Input::Down if !items.is_empty() => b.cursor = (b.cursor + 1) % items.len(),
                Input::Confirm => {
                    if let Some((id, _, _)) = items.get(b.cursor) {
                        let msg = e.use_item(id, true).unwrap_or_default();
                        let healed = !msg.contains("已經是滿的");
                        b.say(msg);
                        b.after = if healed {
                            After::EnemyTurn
                        } else {
                            After::Command
                        };
                        b.phase = BattlePhase::Message;
                        b.cursor = 0;
                    }
                }
                _ => {}
            }
            Outcome::Continue
        }
    }
}

fn player_attack(e: &mut Engine, b: &mut Battle) {
    let atk = e.total_attack();
    let dmg = damage(e.rng(), atk, 1.0, b.enemy.defense);
    b.enemy.hp = (b.enemy.hp - dmg).max(0);
    b.enemy_flash = 1;
    b.say(format!(
        "{}攻擊！對{}造成 {dmg} 點傷害。",
        e.state.player.name, b.enemy.name
    ));
    b.after = if b.enemy.hp == 0 {
        After::Win
    } else {
        After::EnemyTurn
    };
    b.phase = BattlePhase::Message;
}

fn try_escape(e: &mut Engine, b: &mut Battle) {
    if !b.can_escape {
        b.say("這場戰鬥無法逃跑！");
        b.after = After::Command;
    } else if e.rng().chance(0.5) {
        b.say("順利逃走了。");
        b.after = After::Escaped;
    } else {
        b.say("逃跑失敗！");
        b.after = After::EnemyTurn;
    }
    b.phase = BattlePhase::Message;
}

fn advance(e: &mut Engine, b: &mut Battle) -> Outcome {
    match b.after {
        After::Command => {
            b.phase = BattlePhase::Command;
            b.cursor = 0;
            Outcome::Continue
        }
        After::EnemyTurn => {
            let def = e.total_defense();
            let dmg = damage(e.rng(), b.enemy.attack, 1.0, def);
            let p = &mut e.state.player;
            p.hp = (p.hp - dmg).max(0);
            b.player_flash = 1;
            b.say(format!(
                "{}的攻擊！{}受到 {dmg} 點傷害。",
                b.enemy.name, p.name
            ));
            if p.hp == 0 {
                b.say(format!("{}倒下了……", p.name));
                b.after = After::Lose;
            } else {
                b.after = After::Command;
            }
            b.phase = BattlePhase::Message;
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
                for m in e.gain_exp(b.enemy.exp) {
                    b.say(m);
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
