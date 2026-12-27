//! 回合制戰鬥：隊伍依序選指令（攻擊、技能、道具、防禦、逃跑），全員行動完換敵人。
//! 敵人下一招會先預告（`Foe::intent`）；狀態異常（中毒、麻痺、睡眠）只在戰鬥中有效。
//! 一場最多 4 隻怪（v0.8.8，issue #38）：攻擊與單體技能要選目標，全體技能打全部。
//! 戰術格子戰鬥（v0.9.0，issue #43）：`grid` 有值時，每位隊員先移動再選指令，
//! 攻擊與技能只打得到距離內的敵人，怪物也會走過來；戰場在 rpg_schema::tactics。

use std::collections::{BTreeSet, VecDeque};

use rpg_schema::tactics::{dist, Grid, MEMBER_MOVE};

use rpg_schema::model::{
    BuffDef, BuffStat, Encounter, Enemy, ItemKind, Skill, SkillKind, StatusKind, Step,
};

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
    /// 速度（時間制戰鬥，issue #53）。
    pub agility: i64,
    /// 屬性倍率、閃避、會心（issue #54）。
    pub elements: std::collections::BTreeMap<String, f64>,
    pub evade: f64,
    pub crit: f64,
    /// 身上的能力增減。
    pub buffs: Vec<ActiveBuff>,
    /// 行動模式（issue #56）。
    pub actions: Vec<rpg_schema::model::EnemyAction>,
    /// 身上的狀態異常。
    pub status: Vec<Affliction>,
    /// 預告的下一招。
    pub intent: Option<Intent>,
}

/// 一場戰鬥最多幾隻怪。
pub const MAX_FOES: usize = 4;

/// 選目標後要做的事。
#[derive(Debug, Clone, PartialEq)]
enum Pending {
    Attack,
    Skill(String),
}

/// 怪物資料變成戰鬥中的一隻怪。
pub fn make_foe(e: &Enemy) -> Foe {
    Foe {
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
        agility: e.agility.unwrap_or(10).max(1),
        elements: e.elements.clone(),
        evade: e.evade.unwrap_or(0.0).clamp(0.0, 1.0),
        crit: e.crit.unwrap_or(0.0).clamp(0.0, 1.0),
        buffs: Vec::new(),
        actions: e.actions.clone(),
        status: Vec::new(),
        intent: None,
    }
}

/// 隊員的會心一擊機率。
pub const MEMBER_CRIT: f64 = 0.04;
/// 會心一擊的傷害倍率。
pub const CRIT_FACTOR: f64 = 1.5;

/// 生效中的能力增減。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ActiveBuff {
    pub stat: BuffStat,
    pub rate: f64,
    pub turns: u32,
}

/// 能力增減合起來的倍率。
pub fn buff_mult(list: &[ActiveBuff], stat: BuffStat) -> f64 {
    list.iter()
        .filter(|b| b.stat == stat)
        .map(|b| b.rate)
        .product::<f64>()
        .clamp(0.25, 4.0)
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
    /// 戰術戰鬥：選要走到哪一格。
    Move,
    /// 選指令：攻擊、技能、道具、逃跑。
    Command,
    /// 選技能。
    Skills,
    /// 選道具。
    Items,
    /// 選要打哪一隻怪（怪物兩隻以上時）。
    Target,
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
    /// 這場的怪物（打倒的 HP 是 0，仍留在清單裡）。
    pub enemies: Vec<Foe>,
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
    /// 剛被打的是哪一隻怪。
    pub enemy_hurt: usize,
    /// 選目標時要做的事（攻擊或技能 ID）。
    pending: Option<Pending>,
    /// 隊員剛被打（播放器震動用）。
    pub player_flash: u8,
    /// 剛被打的是哪位隊員。
    pub hurt: usize,
    /// 最近一次技能特效（播放器看 fx_seq 變了就播一次）。
    pub fx: Option<SkillFx>,
    pub fx_seq: u32,
    /// 這回合選了防禦的隊員（位元）。
    guard: u32,
    /// 時間制戰鬥（issue #53）：每個人的行動值，滿 100 就輪到他。
    pub time: bool,
    pub member_ct: Vec<f64>,
    pub foe_ct: Vec<f64>,
    /// 時間制：距離上次「回合結束」（中毒、狀態倒數）行動了幾次。
    acts: u32,
    /// 隊員身上的能力增減（issue #54）。
    pub member_buffs: Vec<Vec<ActiveBuff>>,
    /// 第幾回合（從 1 開始，issue #56）。
    pub turn: u32,
    /// 戰鬥事件與發生過沒有（不能重複的只發生一次；可重複的每回合最多一次）。
    pub events: Vec<rpg_schema::model::BattleEvent>,
    pub fired: Vec<Option<u32>>,
    rewarded: bool,
    /// 戰術格子戰鬥的戰場；None 是一般回合制。
    pub grid: Option<Grid>,
    /// 選目標時能選的怪物編號（戰術戰鬥只有距離內的）。
    pub cands: Vec<usize>,
}

/// 技能特效：種類（fire、ice、thunder、poison、heal、slash）與打到誰。
#[derive(Debug, Clone, PartialEq)]
pub struct SkillFx {
    pub style: String,
    /// true：打在敵人身上（members 是怪物編號）；false：打在 members 這幾位隊員身上。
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
    /// 開戰；`foes` 是遇敵組合裡的怪物（最多取 4 隻）。同名的怪加上 A、B、C 區分。
    pub fn new(encounter: &str, enc: &Encounter, foes: &[Enemy]) -> Battle {
        let foes = &foes[..foes.len().min(MAX_FOES)];
        let mut enemies: Vec<Foe> = foes.iter().map(make_foe).collect();
        let names: Vec<String> = enemies.iter().map(|f| f.name.clone()).collect();
        for (i, f) in enemies.iter_mut().enumerate() {
            if names.iter().filter(|n| **n == names[i]).count() > 1 {
                let k = names[..i].iter().filter(|n| **n == names[i]).count();
                f.name = format!("{}{}", names[i], (b'A' + k as u8) as char);
            }
        }
        let messages: VecDeque<String> = enemies
            .iter()
            .map(|f| format!("{}出現了！", f.name))
            .collect();
        let enemies_len = enemies.len();
        Battle {
            encounter: encounter.to_string(),
            enemies,
            can_escape: enc.can_escape,
            on_win: enc.on_win.clone(),
            phase: BattlePhase::Message,
            cursor: 0,
            messages,
            after: After::Begin,
            actor: 0,
            enemy_flash: 0,
            enemy_hurt: 0,
            pending: None,
            player_flash: 0,
            hurt: 0,
            fx: None,
            fx_seq: 0,
            guard: 0,
            time: false,
            member_ct: vec![0.0; rpg_schema::model::MAX_PARTY],
            foe_ct: vec![0.0; enemies_len],
            acts: 0,
            member_buffs: vec![Vec::new(); rpg_schema::model::MAX_PARTY],
            turn: 1,
            fired: vec![None; enc.events.len()],
            events: enc.events.clone(),
            rewarded: false,
            grid: None,
            cands: Vec::new(),
        }
    }

    /// 改成戰術格子戰鬥（members 是隊員人數）。
    pub fn with_grid(mut self, enc: &Encounter, members: usize, foes: &[Enemy]) -> Battle {
        let foes = &foes[..foes.len().min(MAX_FOES)];
        self.grid = Some(Grid::new(&enc.field, members, foes));
        self
    }

    /// 還活著的怪物編號。
    pub fn alive_foes(&self) -> Vec<usize> {
        (0..self.enemies.len())
            .filter(|&i| self.enemies[i].hp > 0)
            .collect()
    }

    /// 選目標時游標指的怪物編號。
    pub fn target(&self) -> Option<usize> {
        self.cands.get(self.cursor).copied()
    }

    /// 戰術戰鬥：從 from 算距離 r 以內、還活著的怪。一般戰鬥回傳全部活著的。
    pub fn foes_within(&self, from: (i32, i32), r: u32) -> Vec<usize> {
        match &self.grid {
            None => self.alive_foes(),
            Some(g) => self
                .alive_foes()
                .into_iter()
                .filter(|&k| dist(g.foes[k], from) <= r)
                .collect(),
        }
    }

    /// 戰術戰鬥：這位隊員現在站的格子。
    pub fn member_pos(&self, i: usize) -> Option<(i32, i32)> {
        self.grid.as_ref().and_then(|g| g.members.get(i).copied())
    }

    /// 戰術戰鬥：這位隊員打得到的怪（距離 r）。一般戰鬥回傳全部活著的。
    pub fn foes_in_reach(&self, i: usize, r: u32) -> Vec<usize> {
        match self.member_pos(i) {
            Some(p) => self.foes_within(p, r),
            None => self.alive_foes(),
        }
    }

    /// 戰術戰鬥：有人站的格子（還站著的隊員與活著的怪），不算 skip_member 與 skip_foe。
    fn occupied(
        &self,
        e: &Engine,
        skip_member: Option<usize>,
        skip_foe: Option<usize>,
    ) -> BTreeSet<(i32, i32)> {
        let Some(g) = &self.grid else {
            return BTreeSet::new();
        };
        let mut s: BTreeSet<(i32, i32)> = e
            .alive_members()
            .into_iter()
            .filter(|&i| Some(i) != skip_member)
            .filter_map(|i| g.members.get(i).copied())
            .collect();
        s.extend(
            self.alive_foes()
                .into_iter()
                .filter(|&k| Some(k) != skip_foe)
                .map(|k| g.foes[k]),
        );
        s
    }

    /// 戰術戰鬥：建議這位隊員走到哪一格。打得到怪就站到 HP 比例最低的那隻旁邊，不然往最近的怪靠近。
    pub fn suggest_move(&self, e: &Engine, i: usize) -> Option<(i32, i32)> {
        let g = self.grid.as_ref()?;
        let reach = &g.reach;
        let alive = self.alive_foes();
        let ratio = |k: usize| (self.enemies[k].hp * 1000) / self.enemies[k].max_hp.max(1);
        let near = |c: &(i32, i32)| {
            alive
                .iter()
                .filter(|&&k| dist(g.foes[k], *c) <= 1)
                .map(|&k| ratio(k))
                .min()
        };
        let _ = (e, i);
        if let Some(c) = reach
            .iter()
            .filter_map(|c| near(c).map(|r| (r, *c)))
            .min_by_key(|(r, _)| *r)
            .map(|(_, c)| c)
        {
            return Some(c);
        }
        reach
            .iter()
            .min_by_key(|c| {
                alive
                    .iter()
                    .map(|&k| dist(g.foes[k], **c))
                    .min()
                    .unwrap_or(0)
            })
            .copied()
    }

    /// 戰術戰鬥：走完以後預設的指令（打得到就攻擊，不然防禦）。
    fn default_command(&self) -> usize {
        if self.grid.is_none() || !self.foes_in_reach(self.actor, 1).is_empty() {
            0
        } else {
            3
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
        BattlePhase::Move => {
            let Some(g) = b.grid.as_mut() else {
                b.phase = BattlePhase::Command;
                return Outcome::Continue;
            };
            let (x, y) = g.cursor;
            let next = match input {
                Input::Up => Some((x, y - 1)),
                Input::Down => Some((x, y + 1)),
                Input::Left => Some((x - 1, y)),
                Input::Right => Some((x + 1, y)),
                _ => None,
            };
            match input {
                _ if next.is_some() => {
                    let n = next.unwrap();
                    if g.reach.contains(&n) {
                        g.cursor = n;
                    }
                }
                Input::Confirm if g.reach.contains(&g.cursor) => {
                    let actor = b.actor;
                    if let Some(p) = g.members.get_mut(actor) {
                        *p = g.cursor;
                    }
                    b.phase = BattlePhase::Command;
                    b.cursor = b.default_command();
                }
                Input::Cancel => g.cursor = g.from,
                _ => {}
            }
            Outcome::Continue
        }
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
                // 戰術戰鬥：取消就回到原位重新移動
                Input::Cancel if b.grid.is_some() => {
                    let actor = b.actor;
                    if let Some(g) = b.grid.as_mut() {
                        if let Some(p) = g.members.get_mut(actor) {
                            g.cursor = *p;
                            *p = g.from;
                        }
                    }
                    b.phase = BattlePhase::Move;
                }
                Input::Confirm => match b.cursor {
                    0 => choose_target(e, b, Pending::Attack),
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
                    if let Some((id, sk)) = skills.get(b.cursor).cloned() {
                        let targeted = match sk.kind {
                            SkillKind::Heal => false,
                            SkillKind::Buff => {
                                !sk.all && sk.buff.as_ref().is_some_and(|d| d.rate < 1.0)
                            }
                            _ => !sk.all,
                        };
                        if e.member(b.actor).mp < sk.mp {
                            use_skill(e, b, &sk, None);
                        } else if targeted {
                            choose_target(e, b, Pending::Skill(id));
                        } else {
                            use_skill(e, b, &sk, None);
                            b.cursor = 0;
                        }
                    }
                }
                _ => {}
            }
            Outcome::Continue
        }
        BattlePhase::Target => {
            let alive = b.cands.clone();
            match input {
                Input::Cancel => {
                    b.cursor = match b.pending.take() {
                        Some(Pending::Skill(id)) => {
                            b.phase = BattlePhase::Skills;
                            e.skills_of(b.actor)
                                .iter()
                                .position(|(sid, _)| *sid == id)
                                .unwrap_or(0)
                        }
                        _ => {
                            b.phase = BattlePhase::Command;
                            0
                        }
                    };
                }
                Input::Left | Input::Up if !alive.is_empty() => {
                    b.cursor = (b.cursor + alive.len() - 1) % alive.len()
                }
                Input::Right | Input::Down if !alive.is_empty() => {
                    b.cursor = (b.cursor + 1) % alive.len()
                }
                Input::Confirm => {
                    if let Some(t) = b.target() {
                        let pending = b.pending.take();
                        b.cursor = 0;
                        run_pending(e, b, pending, t);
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

/// 攻擊或單體技能：只剩一隻怪就直接打，不然進入選目標。
fn choose_target(e: &mut Engine, b: &mut Battle, what: Pending) {
    let range = match &what {
        Pending::Attack => 1,
        Pending::Skill(id) => e.game.project.skills.get(id).map_or(1, |s| s.range()),
    };
    let alive = b.foes_in_reach(b.actor, range);
    if alive.is_empty() && b.grid.is_some() {
        b.say(if range <= 1 {
            "旁邊沒有敵人，先移動到敵人旁邊。"
        } else {
            "距離內沒有敵人。"
        });
        b.then(After::Command);
        return;
    }
    b.cands = alive.clone();
    if alive.len() <= 1 {
        if let Some(&t) = alive.first() {
            b.cursor = 0;
            run_pending(e, b, Some(what), t);
        }
        return;
    }
    // 預設指向 HP 比例最低的那隻
    b.cursor = (0..alive.len())
        .min_by_key(|&k| {
            let f = &b.enemies[alive[k]];
            (f.hp * 1000) / f.max_hp.max(1)
        })
        .unwrap_or(0);
    b.pending = Some(what);
    b.phase = BattlePhase::Target;
}

fn run_pending(e: &mut Engine, b: &mut Battle, what: Option<Pending>, t: usize) {
    match what {
        Some(Pending::Attack) | None => attack(e, b, t),
        Some(Pending::Skill(id)) => {
            match e.skills_of(b.actor).into_iter().find(|(sid, _)| *sid == id) {
                Some((_, sk)) => use_skill(e, b, &sk, Some(t)),
                None => attack(e, b, t),
            }
        }
    }
}

fn attack(e: &mut Engine, b: &mut Battle, t: usize) {
    let lead = format!("{}攻擊！", e.member(b.actor).name);
    let element = e.weapon_element(b.actor);
    strike_foe(e, b, t, 1.0, element.as_deref(), Some(lead));
    b.then(after_hit(b));
}

/// 隊員打第 t 隻怪（issue #54）：閃避、屬性倍率、會心一擊、能力增減都算進去。
fn strike_foe(
    e: &mut Engine,
    b: &mut Battle,
    t: usize,
    power: f64,
    element: Option<&str>,
    lead: Option<String>,
) {
    let who = b.actor;
    let foe = b.enemies[t].name.clone();
    if b.enemies[t].evade > 0.0 && e.rng().chance(b.enemies[t].evade) {
        match lead {
            Some(l) => b.say(format!("{l}{foe}閃開了！")),
            None => b.say(format!("{foe}閃開了！")),
        }
        return;
    }
    let atk = (e.attack_of(who) as f64 * buff_mult(&b.member_buffs[who], BuffStat::Attack)).round()
        as i64;
    let def = (b.enemies[t].defense as f64 * buff_mult(&b.enemies[t].buffs, BuffStat::Defense))
        .round() as i64;
    let mut dmg = damage(e.rng(), atk, power, def) as f64;
    let mult = element
        .and_then(|el| b.enemies[t].elements.get(el).copied())
        .unwrap_or(1.0);
    let crit = e.rng().chance(MEMBER_CRIT);
    if crit {
        b.say("會心一擊！");
        dmg *= CRIT_FACTOR;
    }
    if mult == 0.0 {
        b.say(format!("對{foe}沒有效果。"));
        return;
    }
    dmg *= mult;
    let dmg = (dmg.round() as i64).max(1);
    hit_enemy(b, t, dmg, lead);
    if mult > 1.0 {
        b.say("打中弱點，效果拔群！");
    } else if mult < 1.0 {
        b.say("效果不太好……");
    }
}

/// 第 k 隻怪打隊員 t：會心一擊、能力增減。
fn strike_member(e: &mut Engine, b: &mut Battle, k: usize, t: usize, power: f64) {
    let atk = (b.enemies[k].attack as f64 * buff_mult(&b.enemies[k].buffs, BuffStat::Attack))
        .round() as i64;
    let def =
        (e.defense_of(t) as f64 * buff_mult(&b.member_buffs[t], BuffStat::Defense)).round() as i64;
    let mut dmg = damage(e.rng(), atk, power, def);
    if b.enemies[k].crit > 0.0 && e.rng().chance(b.enemies[k].crit) {
        b.say("痛恨一擊！");
        dmg = ((dmg as f64 * CRIT_FACTOR).round() as i64).max(1);
    }
    hurt_member(e, b, t, dmg);
}

/// 加上能力增減（同一種能力重疊時換成新的）。
fn add_buff(list: &mut Vec<ActiveBuff>, def: &BuffDef) {
    list.retain(|x| x.stat != def.stat || (x.rate >= 1.0) != (def.rate >= 1.0));
    list.push(ActiveBuff {
        stat: def.stat,
        rate: def.rate,
        turns: def.turns.unwrap_or(3).max(1),
    });
}

fn buff_msg(name: &str, def: &BuffDef) -> String {
    let stat = match def.stat {
        BuffStat::Attack => "攻擊力",
        BuffStat::Defense => "防禦力",
    };
    if def.rate >= 1.0 {
        format!("{name}的{stat}提升了！")
    } else {
        format!("{name}的{stat}下降了！")
    }
}

/// 打完之後：怪全倒就贏，不然換下一位。
fn after_hit(b: &Battle) -> After {
    if b.alive_foes().is_empty() {
        After::Win
    } else {
        After::NextActor
    }
}

/// 打第 t 隻怪；lead 是「某某攻擊！」這類開頭，沒有就寫成「怪物受到 N 點傷害」。
fn hit_enemy(b: &mut Battle, t: usize, dmg: i64, lead: Option<String>) {
    let dmg = match &b.grid {
        Some(g) => ((dmg as f64 * g.cover(g.foes[t])).round() as i64).max(1),
        None => dmg,
    };
    let f = &mut b.enemies[t];
    f.hp = (f.hp - dmg).max(0);
    let (name, dead) = (f.name.clone(), f.hp == 0);
    let woke = !dead && has_status(&f.status, StatusKind::Sleep);
    if dead {
        f.status.clear();
    } else if woke {
        f.status.retain(|a| a.kind != StatusKind::Sleep);
    }
    b.enemy_flash = 1;
    b.enemy_hurt = t;
    match lead {
        Some(lead) => b.say(format!("{lead}對{name}造成 {dmg} 點傷害。")),
        None => b.say(format!("{name}受到 {dmg} 點傷害。")),
    }
    if dead {
        b.say(format!("打倒了{name}！"));
    } else if woke {
        b.say(format!("{name}醒過來了。"));
    }
}

fn use_skill(e: &mut Engine, b: &mut Battle, sk: &Skill, target: Option<usize>) {
    let who = b.actor;
    let name = e.member(who).name.clone();
    if e.member(who).mp < sk.mp {
        b.say(format!("{name}的 MP 不夠。"));
        b.then(After::Command);
        return;
    }
    // 單體招式沒指定目標時打第一隻活著的
    let in_reach = b.foes_in_reach(who, sk.range());
    let targets: Vec<usize> = if sk.all {
        in_reach
    } else {
        target
            .or_else(|| in_reach.first().copied())
            .into_iter()
            .collect()
    };
    if targets.is_empty() && sk.kind != SkillKind::Heal {
        b.say("距離內沒有敵人。");
        b.then(After::Command);
        return;
    }
    match sk.kind {
        SkillKind::Attack => {
            e.member_mut(who).mp -= sk.mp;
            b.effect(sk, true, targets.clone());
            b.say(format!("{name}使出了{}！", sk.name));
            for t in targets {
                strike_foe(e, b, t, sk.power(), sk.element.as_deref(), None);
                if b.enemies[t].hp > 0 {
                    inflict_foe(e, b, t, sk);
                }
            }
            b.then(after_hit(b));
        }
        SkillKind::Buff => {
            let Some(def) = sk.buff.clone() else {
                b.then(After::Command);
                return;
            };
            e.member_mut(who).mp -= sk.mp;
            b.say(format!("{name}使出了{}！", sk.name));
            if def.rate >= 1.0 {
                let mates = if sk.all { e.alive_members() } else { vec![who] };
                b.effect(sk, false, mates.clone());
                for m in mates {
                    add_buff(&mut b.member_buffs[m], &def);
                    let n = e.member(m).name.clone();
                    b.say(buff_msg(&n, &def));
                }
            } else {
                b.effect(sk, true, targets.clone());
                for t in targets {
                    add_buff(&mut b.enemies[t].buffs, &def);
                    let n = b.enemies[t].name.clone();
                    b.say(buff_msg(&n, &def));
                }
            }
            b.then(After::NextActor);
        }
        SkillKind::Status => {
            e.member_mut(who).mp -= sk.mp;
            b.effect(sk, true, targets.clone());
            b.say(format!("{name}使出了{}！", sk.name));
            for t in targets {
                if !inflict_foe(e, b, t, sk) {
                    b.say(format!("{}沒有中招。", b.enemies[t].name));
                }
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

/// 每隻活著的怪決定下一招並預告（戰鬥開始與每回合結束時）。
pub(crate) fn plan_intent(e: &mut Engine, b: &mut Battle) {
    for k in 0..b.enemies.len() {
        plan_one(e, b, k);
    }
}

/// 第 k 隻怪的下一招。
fn plan_one(e: &mut Engine, b: &mut Battle, k: usize) {
    {
        if b.enemies[k].hp == 0 {
            b.enemies[k].intent = None;
            return;
        }
        let skills = b.enemies[k].skills.clone();
        let actions = b.enemies[k].actions.clone();
        let skill = if !actions.is_empty() {
            // 行動模式（issue #56）：條件成立的行動依權重挑一個
            let ok: Vec<&rpg_schema::model::EnemyAction> = actions
                .iter()
                .filter(|a| a.when.as_ref().is_none_or(|c| cond_ok(e, b, c, Some(k))))
                .collect();
            let total: u32 = ok.iter().map(|a| a.weight.unwrap_or(1).max(1)).sum();
            if total == 0 {
                None
            } else {
                let mut r = (e.rng().next_f64() * total as f64) as u32;
                let mut chosen = None;
                for a in &ok {
                    let w = a.weight.unwrap_or(1).max(1);
                    if r < w {
                        chosen = Some(*a);
                        break;
                    }
                    r -= w;
                }
                chosen
                    .and_then(|a| a.skill.as_ref())
                    .and_then(|id| e.game.project.skills.get(id))
                    .cloned()
            }
        } else if !skills.is_empty() && e.rng().chance(ENEMY_SKILL_CHANCE) {
            let i = pick(e, skills.len());
            e.game.project.skills.get(&skills[i]).cloned()
        } else {
            None
        };
        b.enemies[k].intent = Some(match skill {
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
}

/// 戰鬥條件成立嗎（issue #56）。who 是行動模式的那隻怪；事件看 cond.enemy。
pub fn cond_ok(
    e: &Engine,
    b: &Battle,
    c: &rpg_schema::model::BattleCond,
    who: Option<usize>,
) -> bool {
    if c.turn.is_some_and(|t| b.turn < t) {
        return false;
    }
    if c.every.is_some_and(|n| n == 0 || !b.turn.is_multiple_of(n)) {
        return false;
    }
    if let Some(r) = c.hp_below {
        let k = who.or(c.enemy).unwrap_or(0);
        let Some(f) = b.enemies.get(k) else {
            return false;
        };
        if f.hp <= 0 || f.hp as f64 >= f.max_hp as f64 * r {
            return false;
        }
    }
    !c.party_at_least
        .is_some_and(|n| (e.alive_members().len() as u32) < n)
}

/// 戰鬥事件（issue #56）：條件成立的事件發生（台詞、援軍、換階段）。有發生回傳 true。
fn fire_events(e: &mut Engine, b: &mut Battle) -> bool {
    let mut any = false;
    for i in 0..b.events.len() {
        let ev = b.events[i].clone();
        let done = match b.fired[i] {
            Some(t) => ev.once || t == b.turn,
            None => false,
        };
        if done || !cond_ok(e, b, &ev.when, None) {
            continue;
        }
        b.fired[i] = Some(b.turn);
        any = true;
        for line in &ev.say {
            b.say(line.clone());
        }
        if let Some(to) = &ev.transform {
            let k = ev.when.enemy.unwrap_or(0);
            if let (Some(def), true) =
                (e.game.project.enemies.get(to).cloned(), k < b.enemies.len())
            {
                let mut f = make_foe(&def);
                f.name = def.name.clone();
                b.enemies[k] = f;
                plan_one(e, b, k);
            }
        }
        for id in &ev.summon {
            if b.grid.is_some() || b.alive_foes().len() >= MAX_FOES {
                break;
            }
            let Some(def) = e.game.project.enemies.get(id).cloned() else {
                continue;
            };
            let f = make_foe(&def);
            b.say(format!("{}出現了！", f.name));
            // 倒下的位置優先給援軍
            let slot = (0..b.enemies.len()).find(|&k| b.enemies[k].hp == 0);
            let k = match slot {
                Some(k) => {
                    b.enemies[k] = f;
                    k
                }
                None if b.enemies.len() < MAX_FOES => {
                    b.enemies.push(f);
                    b.foe_ct.push(0.0);
                    b.enemies.len() - 1
                }
                None => continue,
            };
            plan_one(e, b, k);
        }
    }
    any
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

/// 技能對第 t 隻怪附加狀態；有中就回傳 true。
fn inflict_foe(e: &mut Engine, b: &mut Battle, t: usize, sk: &Skill) -> bool {
    let Some(k) = sk.inflict else {
        return false;
    };
    if b.enemies[t].hp == 0 || !e.rng().chance(sk.inflict_rate()) {
        return false;
    }
    let turns = status_turns(e, k);
    add_status(&mut b.enemies[t].status, k, turns);
    b.say(status_msg(&b.enemies[t].name, k));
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
            enter_move(e, b, i);
        }
    }
}

/// 戰術戰鬥：算出能走的格子，游標放在建議的位置。
fn enter_move(e: &mut Engine, b: &mut Battle, i: usize) {
    let blocked = b.occupied(e, Some(i), None);
    let Some(g) = b.grid.as_mut() else {
        return;
    };
    let Some(&p) = g.members.get(i) else {
        return;
    };
    g.from = p;
    g.reach = g.reachable(p, MEMBER_MOVE, &blocked);
    g.cursor = p;
    if let Some(c) = b.suggest_move(e, i) {
        if let Some(g) = b.grid.as_mut() {
            g.cursor = c;
        }
    }
    b.phase = BattlePhase::Move;
}

/// 怪物依序照預告出手，然後結束這回合。
fn enemy_turn(e: &mut Engine, b: &mut Battle) {
    if e.alive_members().is_empty() {
        b.then(After::Lose);
        return;
    }
    for k in b.alive_foes() {
        if e.alive_members().is_empty() {
            break;
        }
        foe_step(e, b, k);
    }
    end_round(e, b);
    if e.alive_members().is_empty() {
        if e.member_count() > 1 {
            b.say("隊伍全滅了……");
        }
        b.then(After::Lose);
        return;
    }
    if b.alive_foes().is_empty() {
        b.then(After::Win);
        return;
    }
    plan_intent(e, b);
    b.then(After::Begin);
}

/// 第 k 隻怪照預告出手（被睡眠、麻痺擋住就跳過）。
fn foe_step(e: &mut Engine, b: &mut Battle, k: usize) {
    let alive = e.alive_members();
    let st = b.enemies[k].status.clone();
    let foe = b.enemies[k].name.clone();
    match blocked(e, &st, &foe) {
        Some(m) => b.say(m),
        None if b.grid.is_some() => {
            let range = foe_range(e, b, k);
            foe_move(e, b, k, range);
            let pos = b.grid.as_ref().map(|g| g.foes[k]).unwrap_or_default();
            let heal = b.enemies[k].intent.as_ref().is_some_and(|i| i.heal);
            let near: Vec<usize> = alive
                .into_iter()
                .filter(|&i| b.member_pos(i).is_some_and(|p| dist(p, pos) <= range))
                .collect();
            if heal || !near.is_empty() {
                enemy_act(e, b, k, near);
            } else {
                b.say(format!("{foe}靠近了。"));
            }
        }
        None => enemy_act(e, b, k, alive),
    }
}

/// 時間制戰鬥：行動值累積到有人滿 100，輪到他（隊員選指令、怪物出手）。
fn time_next(e: &mut Engine, b: &mut Battle) {
    if e.alive_members().is_empty() {
        b.then(After::Lose);
        return;
    }
    if b.alive_foes().is_empty() {
        b.then(After::Win);
        return;
    }
    // 每個人都行動過一次就算一回合：中毒、狀態倒數
    let people = (e.alive_members().len() + b.alive_foes().len()) as u32;
    if b.acts >= people {
        b.acts = 0;
        let guard = b.guard;
        end_round(e, b);
        b.guard = guard;
        if e.alive_members().is_empty() {
            b.then(After::Lose);
            return;
        }
        if b.alive_foes().is_empty() {
            b.then(After::Win);
            return;
        }
    }
    let who = time_advance(e, b);
    b.acts += 1;
    match who {
        Turn::Member(i) => {
            b.guard &= !(1 << i.min(31));
            start_command(e, b, i);
        }
        Turn::Foe(k) => {
            foe_step(e, b, k);
            plan_one(e, b, k);
            if e.alive_members().is_empty() {
                if e.member_count() > 1 {
                    b.say("隊伍全滅了……");
                }
                b.then(After::Lose);
            } else if b.alive_foes().is_empty() {
                b.then(After::Win);
            } else {
                b.then(After::NextActor);
            }
        }
    }
}

/// 時間制：誰的回合。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Turn {
    Member(usize),
    Foe(usize),
}

/// 推進行動值到有人滿 100，扣掉 100 後回傳是誰（同時滿的話速度快的優先，再來隊員優先）。
fn time_advance(e: &Engine, b: &mut Battle) -> Turn {
    let mut cands: Vec<(Turn, f64, f64)> = e
        .alive_members()
        .into_iter()
        .map(|i| {
            (
                Turn::Member(i),
                b.member_ct[i],
                e.member_agility(i).max(1) as f64,
            )
        })
        .chain(b.alive_foes().into_iter().map(|k| {
            (
                Turn::Foe(k),
                b.foe_ct[k],
                b.enemies[k].agility.max(1) as f64,
            )
        }))
        .collect();
    if cands.is_empty() {
        return Turn::Member(0);
    }
    let wait = cands
        .iter()
        .map(|(_, ct, agi)| ((100.0 - ct) / agi).max(0.0))
        .fold(f64::INFINITY, f64::min);
    for c in &mut cands {
        c.1 += c.2 * wait;
    }
    let mut best = 0;
    for i in 1..cands.len() {
        let (a, b2) = (&cands[i], &cands[best]);
        let better = a.1 > b2.1 + 1e-9 || ((a.1 - b2.1).abs() <= 1e-9 && a.2 > b2.2);
        if better {
            best = i;
        }
    }
    for (i, &(t, ct, _)) in cands.iter().enumerate() {
        let v = if i == best { ct - 100.0 } else { ct };
        match t {
            Turn::Member(m) => b.member_ct[m] = v,
            Turn::Foe(k) => b.foe_ct[k] = v,
        }
    }
    cands[best].0
}

impl Battle {
    /// 時間制：接下來 n 個行動的順序（畫面顯示用，不改狀態）。
    pub fn time_order(&self, e: &Engine, n: usize) -> Vec<Turn> {
        let mut b = self.clone();
        (0..n).map(|_| time_advance(e, &mut b)).collect()
    }
}

/// 戰術戰鬥：第 k 隻怪這回合的出手距離（預告的技能或普通攻擊）。
fn foe_range(e: &Engine, b: &Battle, k: usize) -> u32 {
    let base = b.grid.as_ref().map_or(1, |g| g.foe_range[k]);
    b.enemies[k]
        .intent
        .as_ref()
        .and_then(|i| i.skill.as_ref())
        .and_then(|id| e.game.project.skills.get(id))
        .map_or(base, |s| s.range())
}

/// 戰術戰鬥：第 k 隻怪往最近的隊員走，走到打得到的地方就停。
fn foe_move(e: &Engine, b: &mut Battle, k: usize, range: u32) {
    let blocked = b.occupied(e, None, Some(k));
    let targets: Vec<(i32, i32)> = e
        .alive_members()
        .into_iter()
        .filter_map(|i| b.member_pos(i))
        .collect();
    let Some(g) = b.grid.as_mut() else {
        return;
    };
    if targets.is_empty() {
        return;
    }
    let reach = g.reachable(g.foes[k], g.foe_move[k], &blocked);
    let near = |c: &(i32, i32)| targets.iter().map(|t| dist(*t, *c)).min().unwrap_or(0);
    let best = reach
        .iter()
        .find(|c| near(c) <= range)
        .or_else(|| reach.iter().min_by_key(|c| near(c)))
        .copied();
    if let Some(c) = best {
        g.foes[k] = c;
    }
}

/// 第 k 隻怪照預告出招。
fn enemy_act(e: &mut Engine, b: &mut Battle, k: usize, alive: Vec<usize>) {
    let skill = b.enemies[k]
        .intent
        .as_ref()
        .and_then(|i| i.skill.clone())
        .and_then(|id| e.game.project.skills.get(&id).cloned());
    let foe = b.enemies[k].name.clone();
    match skill {
        Some(sk) if sk.kind == SkillKind::Heal => {
            b.effect(&sk, true, vec![k]);
            let f = &mut b.enemies[k];
            let before = f.hp;
            f.hp = (f.hp + sk.heal).min(f.max_hp);
            let healed = f.hp - before;
            b.say(format!("{foe}使出了{}！回復了 {healed} HP。", sk.name));
        }
        Some(sk)
            if sk.kind == SkillKind::Buff && sk.buff.as_ref().is_some_and(|d| d.rate >= 1.0) =>
        {
            let def = sk.buff.clone().unwrap_or(BuffDef {
                stat: BuffStat::Attack,
                rate: 1.0,
                turns: None,
            });
            b.say(format!("{foe}使出了{}！", sk.name));
            let mates = if sk.all { b.alive_foes() } else { vec![k] };
            b.effect(&sk, true, mates.clone());
            for m in mates {
                add_buff(&mut b.enemies[m].buffs, &def);
                let n = b.enemies[m].name.clone();
                b.say(buff_msg(&n, &def));
            }
        }
        Some(_) | None if alive.is_empty() => {}
        Some(sk) if sk.kind == SkillKind::Buff => {
            let Some(def) = sk.buff.clone() else { return };
            b.say(format!("{foe}使出了{}！", sk.name));
            let targets = if sk.all {
                alive
            } else {
                vec![alive[pick(e, alive.len())]]
            };
            b.effect(&sk, false, targets.clone());
            for t in targets {
                add_buff(&mut b.member_buffs[t], &def);
                let n = e.member(t).name.clone();
                b.say(buff_msg(&n, &def));
            }
        }
        Some(sk) => {
            b.say(format!("{foe}使出了{}！", sk.name));
            let targets = if sk.all {
                alive
            } else {
                vec![alive[pick(e, alive.len())]]
            };
            b.effect(&sk, false, targets.clone());
            let mut any = false;
            for t in targets {
                if sk.kind != SkillKind::Status {
                    strike_member(e, b, k, t, sk.power());
                }
                any |= inflict_member(e, b, t, &sk);
            }
            if sk.kind == SkillKind::Status && !any {
                b.say("沒有人中招。");
            }
        }
        None => {
            let t = alive[pick(e, alive.len())];
            b.say(format!("{foe}的攻擊！"));
            strike_member(e, b, k, t, 1.0);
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
    for k in b.alive_foes() {
        if !has_status(&b.enemies[k].status, StatusKind::Poison) {
            continue;
        }
        let f = &mut b.enemies[k];
        let dmg = (f.max_hp / 10).max(1);
        f.hp = (f.hp - dmg).max(0);
        let (name, dead) = (f.name.clone(), f.hp == 0);
        if dead {
            f.status.clear();
        }
        b.enemy_flash = 1;
        b.enemy_hurt = k;
        b.say(format!("{name}受到毒的傷害 {dmg} 點。"));
        if dead {
            b.say(format!("打倒了{name}！"));
        }
    }
    for i in 0..e.member_count() {
        let name = e.member(i).name.clone();
        for k in tick(&mut e.member_mut(i).status) {
            b.say(recover_msg(&name, k));
        }
    }
    for k in b.alive_foes() {
        let name = b.enemies[k].name.clone();
        for s in tick(&mut b.enemies[k].status) {
            b.say(recover_msg(&name, s));
        }
    }
    // 能力增減倒數
    for i in 0..e.member_count().min(b.member_buffs.len()) {
        let before = b.member_buffs[i].len();
        tick_buffs(&mut b.member_buffs[i]);
        if b.member_buffs[i].len() < before {
            let n = e.member(i).name.clone();
            b.say(format!("{n}的能力變回原樣了。"));
        }
    }
    for k in b.alive_foes() {
        let before = b.enemies[k].buffs.len();
        tick_buffs(&mut b.enemies[k].buffs);
        if b.enemies[k].buffs.len() < before {
            let n = b.enemies[k].name.clone();
            b.say(format!("{n}的能力變回原樣了。"));
        }
    }
    b.guard = 0;
    b.turn += 1;
}

fn tick_buffs(list: &mut Vec<ActiveBuff>) {
    for x in list.iter_mut() {
        x.turns = x.turns.saturating_sub(1);
    }
    list.retain(|x| x.turns > 0);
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
    let dmg = match b.member_pos(t) {
        Some(p) => {
            ((dmg as f64 * b.grid.as_ref().map_or(1.0, |g| g.cover(p))).round() as i64).max(1)
        }
        None => dmg,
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
    // 戰鬥事件：輪到下一個人之前檢查（台詞先顯示，看完再繼續）
    if matches!(b.after, After::Begin | After::NextActor | After::EnemyTurn)
        && !b.alive_foes().is_empty()
        && fire_events(e, b)
    {
        b.phase = BattlePhase::Message;
        return Outcome::Continue;
    }
    match b.after {
        After::Command => {
            b.phase = BattlePhase::Command;
            b.cursor = b.default_command();
            Outcome::Continue
        }
        After::Begin | After::NextActor | After::EnemyTurn if b.time => {
            time_next(e, b);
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
                let exp: i64 = b.enemies.iter().map(|f| f.exp).sum();
                let gold: i64 = b.enemies.iter().map(|f| f.gold).sum();
                b.say(format!("獲得 {exp} 經驗值、{gold} 金幣。"));
                e.state.player.gold += gold;
                for k in 0..b.enemies.len() {
                    let Some(d) = b.enemies[k].drop.clone() else {
                        continue;
                    };
                    if e.rng().chance(b.enemies[k].drop_rate) {
                        e.add_item(&d, 1);
                        let name = b.enemies[k].name.clone();
                        b.say(format!("{name}掉下了【{}】。", e.game.item_name(&d)));
                    }
                }
                // 經驗值只給還站著的隊員
                for i in e.alive_members() {
                    for m in e.gain_exp_of(i, exp) {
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

/// 滑鼠點了戰鬥畫面的哪裡。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BattleClick {
    /// 選單的第幾項（指令、技能、道具），或選目標時的第幾隻怪。
    Row(usize),
    /// 戰術戰場的格子。
    Cell((i32, i32)),
}

/// 把滑鼠點擊換成按鍵：移動游標到點的地方再確定。點到不能用的地方回傳空的。
/// 用按鍵模擬，播放器的傷害數字、音效都照常運作。
pub fn click_inputs(e: &Engine, c: BattleClick) -> Vec<Input> {
    let crate::Mode::Battle(b) = &e.mode else {
        return Vec::new();
    };
    // 游標在 n 項之間往下（或往右）繞圈到 to
    let steps = |from: usize, to: usize, n: usize, key: Input| -> Vec<Input> {
        let mut v = vec![key; (to + n - from % n.max(1)) % n.max(1)];
        v.push(Input::Confirm);
        v
    };
    let foe_index = |list: &[usize], p: (i32, i32)| {
        let g = b.grid.as_ref()?;
        list.iter().position(|&k| g.foes[k] == p)
    };
    match (b.phase, c) {
        (BattlePhase::Command, BattleClick::Row(i)) if i < COMMANDS.len() => {
            steps(b.cursor, i, COMMANDS.len(), Input::Down)
        }
        (BattlePhase::Skills, BattleClick::Row(i)) if i < e.skills_of(b.actor).len() => {
            steps(b.cursor, i, e.skills_of(b.actor).len(), Input::Down)
        }
        (BattlePhase::Items, BattleClick::Row(i)) if i < battle_items(e).len() => {
            steps(b.cursor, i, battle_items(e).len(), Input::Down)
        }
        (BattlePhase::Target, BattleClick::Row(i)) if i < b.cands.len() => {
            steps(b.cursor, i, b.cands.len(), Input::Right)
        }
        (BattlePhase::Target, BattleClick::Cell(p)) => match foe_index(&b.cands, p) {
            Some(i) => steps(b.cursor, i, b.cands.len(), Input::Right),
            None => Vec::new(),
        },
        (BattlePhase::Move, BattleClick::Cell(p)) => {
            let Some(g) = &b.grid else {
                return Vec::new();
            };
            match path_within(&g.reach, g.cursor, p) {
                Some(mut v) => {
                    v.push(Input::Confirm);
                    v
                }
                None => Vec::new(),
            }
        }
        // 選指令時點旁邊的怪：攻擊它（旁邊不只一隻時接著選目標）
        (BattlePhase::Command, BattleClick::Cell(p)) => {
            let near = b.foes_in_reach(b.actor, 1);
            let Some(i) = foe_index(&near, p) else {
                return Vec::new();
            };
            let mut v = steps(b.cursor, 0, COMMANDS.len(), Input::Down);
            if near.len() > 1 {
                let first = (0..near.len())
                    .min_by_key(|&k| {
                        let f = &b.enemies[near[k]];
                        (f.hp * 1000) / f.max_hp.max(1)
                    })
                    .unwrap_or(0);
                v.extend(steps(first, i, near.len(), Input::Right));
            }
            v
        }
        _ => Vec::new(),
    }
}

/// 在 cells 裡從 from 走到 to 的方向鍵（只經過 cells 裡的格子）。
fn path_within(cells: &[(i32, i32)], from: (i32, i32), to: (i32, i32)) -> Option<Vec<Input>> {
    if !cells.contains(&to) {
        return None;
    }
    let mut prev = std::collections::BTreeMap::from([(from, (from, Input::Confirm))]);
    let mut q = VecDeque::from([from]);
    while let Some(c) = q.pop_front() {
        if c == to {
            let mut v = Vec::new();
            let mut at = to;
            while at != from {
                let (p, k) = prev[&at];
                v.push(k);
                at = p;
            }
            v.reverse();
            return Some(v);
        }
        for (d, k) in [
            ((0, -1), Input::Up),
            ((0, 1), Input::Down),
            ((-1, 0), Input::Left),
            ((1, 0), Input::Right),
        ] {
            let n = (c.0 + d.0, c.1 + d.1);
            if cells.contains(&n) && !prev.contains_key(&n) {
                prev.insert(n, (c, k));
                q.push_back(n);
            }
        }
    }
    None
}
