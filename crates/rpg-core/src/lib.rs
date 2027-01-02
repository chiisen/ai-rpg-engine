//! rpg-core：執行期邏輯。不依賴渲染與 IO，可無頭測試。
//!
//! 播放器把輸入轉成 [`Input`] 交給 [`Engine::press`]，再依 [`Engine::mode`] 畫畫面。

pub mod balance;
pub mod battle;
pub mod coverage;
pub mod debug;
pub mod fuzz;
pub mod invariants;
pub mod regress;
pub mod rng;
pub mod savefile;
pub mod sim;
pub use rpg_schema::tactics;
pub mod state;

use std::collections::{BTreeMap, HashMap, VecDeque};

use rpg_schema::model::*;
use rpg_schema::{CompiledGame, InstanceKind};

pub use battle::{Battle, BattlePhase, Foe};
pub use rng::Rng;
pub use state::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    Up,
    Down,
    Left,
    Right,
    Confirm,
    Cancel,
}

impl Input {
    pub fn facing(self) -> Option<Facing> {
        match self {
            Input::Up => Some(Facing::Up),
            Input::Down => Some(Facing::Down),
            Input::Left => Some(Facing::Left),
            Input::Right => Some(Facing::Right),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Toast {
    pub text: String,
    pub ttl: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ChoiceAction {
    /// 對話自己的第 n 個選項。
    Normal(usize),
    AcceptQuest(String),
    DeclineQuest,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChoiceOption {
    pub label: String,
    pub action: ChoiceAction,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DialogueView {
    pub dialogue: String,
    pub line: usize,
    pub choices: Vec<ChoiceOption>,
    pub cursor: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MenuState {
    pub cursor: usize,
    /// 選單正在看哪位隊員（左右切換；裝備與道具用在這位身上）。
    pub member: usize,
    /// 使用或裝備前的「是／否」確認。
    pub confirm: Option<ConfirmBox>,
}

/// 任務完成演出的內容。
#[derive(Debug, Clone, PartialEq)]
pub struct Celebration {
    pub quest: String,
    /// 獎勵（「經驗值 +30」「金幣 +50」「【鐵劍】×1」）。
    pub rewards: Vec<String>,
}

/// 選單與商店動作前的確認框：按確認選「是」才執行，取消或選「否」就關掉。
#[derive(Debug, Clone, PartialEq)]
pub struct ConfirmBox {
    pub text: String,
    /// 0 是「是」，1 是「否」。
    pub cursor: usize,
}

impl ConfirmBox {
    pub fn new(text: String) -> Self {
        ConfirmBox { text, cursor: 0 }
    }
}

/// 確認框的兩個選項。
pub const CONFIRM_CHOICES: [&str; 2] = ["是", "否"];

/// 簡單訊息框（告示牌、旅館、存檔點）。
#[derive(Debug, Clone, PartialEq)]
pub struct MessageView {
    pub speaker: Option<String>,
    pub text: String,
    /// 空的就是單純訊息，按確認關閉。
    pub choices: Vec<String>,
    pub cursor: usize,
    pub on_yes: MessageAction,
    /// 花錢或存檔前的「是／否」確認（選了第一個選項之後才出現）。
    pub confirm: Option<ConfirmBox>,
}

/// 訊息框選第一個選項時要做的事。
#[derive(Debug, Clone, PartialEq)]
pub enum MessageAction {
    None,
    Inn { price: i64 },
    Save { heal: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShopTab {
    Buy,
    Sell,
}

/// 商店畫面。
#[derive(Debug, Clone, PartialEq)]
pub struct ShopView {
    pub name: String,
    pub goods: Vec<String>,
    pub buys: bool,
    pub tab: ShopTab,
    pub cursor: usize,
    /// 買賣前的「是／否」確認。
    pub confirm: Option<ConfirmBox>,
}

/// 地圖上實例頭上的記號。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeadMark {
    /// 有任務可以接（!）。
    QuestOffer,
    /// 任務目標完成、可以回報（?）。
    QuestReady,
    /// 告示牌還沒看過（!）。
    Unread,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Mode {
    Explore,
    Dialogue(DialogueView),
    Battle(Box<Battle>),
    Menu(MenuState),
    Message(MessageView),
    Shop(ShopView),
    /// 輸入名字（issue #59）。
    NameInput(NameInput),
    /// 輸入數字（issue #59）。
    NumberInput(NumberInput),
}

/// 名字輸入畫面：選項依序是建議名字、字母與數字、刪除、確定。
#[derive(Debug, Clone, PartialEq)]
pub struct NameInput {
    /// player 或夥伴 ID。
    pub who: String,
    pub text: String,
    pub max: usize,
    pub suggestions: Vec<String>,
    pub cursor: usize,
}

/// 字母表（一列 NAME_COLS 個）。
pub const NAME_CHARS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
pub const NAME_COLS: usize = 13;

/// 名字輸入畫面的一個選項。
#[derive(Debug, Clone, PartialEq)]
pub enum NameKey {
    Suggest(String),
    Char(char),
    Delete,
    Done,
}

impl NameInput {
    /// 依序列出所有選項。
    pub fn keys(&self) -> Vec<NameKey> {
        let mut v: Vec<NameKey> = self
            .suggestions
            .iter()
            .cloned()
            .map(NameKey::Suggest)
            .collect();
        v.extend(NAME_CHARS.chars().map(NameKey::Char));
        v.push(NameKey::Delete);
        v.push(NameKey::Done);
        v
    }
}

/// 數字輸入畫面。
#[derive(Debug, Clone, PartialEq)]
pub struct NumberInput {
    pub var: String,
    pub digits: Vec<u8>,
    pub cursor: usize,
}

impl NumberInput {
    pub fn value(&self) -> i64 {
        self.digits.iter().fold(0i64, |a, d| a * 10 + *d as i64)
    }
}

/// 佇列裡的動作：一般指令或引擎內部動作。
/// 佇列很短（一段劇情的幾個指令），指令本身大一點沒關係，不另外裝箱。
#[derive(Debug, Clone, PartialEq)]
#[allow(clippy::large_enum_variant)]
enum Action {
    Step(Step),
    OfferQuest(String),
    CompleteQuest(String),
}

/// 用來比較按鍵前後狀態、決定音效的摘要。
struct Snap {
    kind: u8,
    cursor: usize,
    line: usize,
    enemy_hp: i64,
    battles_won: u32,
    level: u32,
    gold: i64,
    hp: i64,
    items: u64,
    quests: u64,
    map: String,
    save: bool,
}

/// 一次移動（播放器用來做平滑補間）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Move {
    pub from: (i32, i32),
    pub to: (i32, i32),
    /// 移動後換了地圖。
    pub warped: bool,
    /// 走出地圖邊緣進到相鄰地圖（不是傳送）。
    pub seamless: bool,
}

pub struct Engine {
    pub game: CompiledGame,
    pub state: SaveState,
    pub mode: Mode,
    pub toasts: Vec<Toast>,
    /// 最近一次移動，播放器讀取後可清掉。
    pub last_move: Option<Move>,
    /// 玩家在存檔點選了記錄；播放器寫檔後清掉。
    pub save_requested: bool,
    /// 跑到 ending 指令（issue #58）：要先列的幾行字；播放器播完名單後回標題。
    pub ending: Option<Vec<String>>,
    /// 全滅且 on_defeat 是 game_over（issue #58）：播放器顯示遊戲結束畫面。
    pub game_over: bool,
    /// 這次按鍵要播的音效名稱，播放器取走後清掉。
    pub sounds: Vec<String>,
    /// 任務完成演出（播放器顯示後清掉；無頭模式不理它）。
    pub celebration: Option<Celebration>,
    /// 除錯快照用：最近一次「平靜時刻」的狀態與之後的輸入。
    pub recorder: debug::Recorder,
    /// 給 Some 就把每個按鍵和直接使用道具記下來（黃金破關紀錄用）。
    pub trace: Option<Vec<String>>,
    /// 過場的畫面事件（走位、轉向、鏡頭、淡入淡出、停頓），播放器依序播放後清掉；
    /// 引擎在執行指令時就已經把位置改好，無頭模式不理它。
    pub cut_events: Vec<CutEvent>,
    /// NPC 自主移動走了一步（播放器用來補間動畫，播放器取走後清空）。
    pub npc_steps: Vec<NpcStep>,
    /// 每個 NPC 離下一步還有多久。
    npc_timers: HashMap<String, f32>,
    /// NPC 隨機走動用的亂數（不影響戰鬥與遇敵的亂數）。
    npc_rng: Rng,
    queue: VecDeque<Action>,
    rng: Rng,
    /// 上次按鍵後跑了幾次外掛指令（issue #64）：防止外掛互相呼叫停不下來。
    plugin_calls: u32,
}

/// 一次按鍵之間最多跑幾次外掛指令。
const MAX_PLUGIN_CALLS: u32 = 256;

const TOAST_SECONDS: f32 = 2.6;

/// 對話頭像：指定的圖片，或從角色走路圖裁出頭部。
#[derive(Debug, Clone, PartialEq)]
pub enum Portrait {
    Image(String),
    Character(String),
}

/// NPC 自主移動的一步。
#[derive(Debug, Clone, PartialEq)]
pub struct NpcStep {
    pub id: String,
    pub from: (i32, i32),
    pub to: (i32, i32),
}

/// 過場的畫面事件（v0.8.8，issue #39）。
#[derive(Debug, Clone, PartialEq)]
pub enum CutEvent {
    /// who 是 player 或 NPC ID；path 含起點，一格一格。
    Move {
        who: String,
        path: Vec<(i32, i32)>,
    },
    Face {
        who: String,
        face: Facing,
    },
    /// 鏡頭移到格子；None 是回到主角。
    Camera {
        to: Option<(i32, i32)>,
    },
    /// dark：淡出變黑（true）或淡入（false）。
    Fade {
        dark: bool,
        seconds: f32,
    },
    Wait {
        seconds: f32,
    },
    /// 畫面效果（issue #48）：播到這裡時開始，不佔過場時間。
    Shake {
        power: f32,
        seconds: f32,
    },
    Flash {
        color: [f32; 4],
        seconds: f32,
    },
    /// 色調漸變到 color（None 是沒有色調）。
    Tint {
        color: Option<[f32; 4]>,
        seconds: f32,
    },
    Weather {
        weather: Option<rpg_schema::model::WeatherKind>,
    },
    /// 圖片變成 to（None 是收掉），花 seconds 秒漸變（issue #49）。
    Picture {
        id: String,
        to: Option<Picture>,
        seconds: f32,
    },
}

impl Engine {
    /// 新遊戲。
    pub fn new(game: CompiledGame, seed: u64) -> Engine {
        let cfg = &game.project.config;
        let p = &cfg.player;
        let start = game.maps.get(&cfg.start.map);
        let (x, y) = start
            .and_then(|m| m.spawns.get(&cfg.start.spawn).copied())
            .unwrap_or((0, 0));
        let mut inventory = BTreeMap::new();
        for s in &p.items {
            *inventory.entry(s.item.clone()).or_insert(0) += s.count;
        }
        let state = SaveState {
            version: SaveState::VERSION,
            map: cfg.start.map.clone(),
            x,
            y,
            facing: Facing::Down,
            player: PlayerState {
                name: p.name.clone(),
                sprite: p.sprite.clone(),
                level: p.level.max(1),
                exp: 0,
                hp: p.hp,
                max_hp: p.hp,
                attack: p.attack,
                defense: p.defense,
                gold: p.gold,
                weapon: None,
                armor: None,
                gear: BTreeMap::new(),
                mp: p.mp,
                max_mp: p.mp,
                status: Vec::new(),
            },
            inventory,
            flags: BTreeMap::new(),
            instances: BTreeMap::new(),
            quests: BTreeMap::new(),
            play_seconds: 0.0,
            steps: 0,
            battles_won: 0,
            party: Vec::new(),
            riding: None,
            timer: None,
            tint: None,
            weather: None,
            pictures: BTreeMap::new(),
        };
        let mut e = Engine {
            game,
            state,
            mode: Mode::Explore,
            toasts: Vec::new(),
            last_move: None,
            save_requested: false,
            ending: None,
            game_over: false,
            sounds: Vec::new(),
            celebration: None,
            recorder: debug::Recorder::default(),
            trace: None,
            cut_events: Vec::new(),
            npc_steps: Vec::new(),
            npc_timers: HashMap::new(),
            npc_rng: Rng::new(seed ^ 0x9e37_79b9),
            queue: VecDeque::new(),
            plugin_calls: 0,
            rng: Rng::new(seed),
        };
        // 起始地圖的過場
        e.queue_cutscenes();
        e.pump();
        e.recorder.reset(&e.state, e.rng.state());
        e
    }

    /// 從存檔繼續。
    pub fn from_save(game: CompiledGame, save: SaveState, seed: u64) -> Engine {
        let mut e = Engine::new(game, seed);
        e.state = save;
        e.upgrade_save();
        e.fix_position();
        e.recorder.reset(&e.state, e.rng.state());
        e
    }

    /// 熱重載：換上新資料，保留玩家狀態。
    pub fn reload(&mut self, game: CompiledGame) {
        self.game = game;
        if let Mode::Dialogue(d) = &self.mode {
            if !self.game.project.dialogues.contains_key(&d.dialogue) {
                self.mode = Mode::Explore;
            }
        }
        self.fix_position();
        self.refresh_quests(false);
    }

    /// 舊版（v1）存檔沒有 MP：依專案設定補上主角的最大 MP。
    fn upgrade_save(&mut self) {
        let cfg = &self.game.project.config;
        let p = &mut self.state.player;
        if p.max_mp == 0 && cfg.player.mp > 0 {
            p.max_mp = cfg.player.mp + cfg.growth.mp * (p.level.saturating_sub(1)) as i64;
            p.mp = p.max_mp;
        }
        self.state.version = SaveState::VERSION;
    }

    // ───────────────────────── 隊伍 ─────────────────────────

    /// 隊伍人數（含主角）。
    pub fn member_count(&self) -> usize {
        1 + self.state.party.len()
    }

    /// 第 i 位隊員：0 是主角，之後是夥伴。
    pub fn member(&self, i: usize) -> &PlayerState {
        match i {
            0 => &self.state.player,
            _ => &self.state.party[i - 1].stats,
        }
    }

    /// 隊員的速度（issue #53）：設定值（預設 10）加上等級減一。
    pub fn member_agility(&self, i: usize) -> i64 {
        let cfg = &self.game.project.config;
        let base = match i {
            0 => cfg.player.agility,
            _ => self
                .state
                .party
                .get(i - 1)
                .and_then(|m| cfg.companions.get(&m.id))
                .and_then(|c| c.agility),
        }
        .unwrap_or(10);
        base + self.member(i).level as i64 - 1
    }

    pub fn member_mut(&mut self, i: usize) -> &mut PlayerState {
        match i {
            0 => &mut self.state.player,
            _ => &mut self.state.party[i - 1].stats,
        }
    }

    /// 還站著的隊員。
    pub fn alive_members(&self) -> Vec<usize> {
        (0..self.member_count())
            .filter(|&i| self.member(i).hp > 0)
            .collect()
    }

    /// 這位隊員的技能學習表（主角看 project.player，夥伴看 companions）。
    fn learn_table(&self, i: usize) -> Vec<SkillLearn> {
        let cfg = &self.game.project.config;
        let own: &[SkillLearn] = match i {
            0 => &cfg.player.skills,
            _ => cfg
                .companions
                .get(&self.state.party[i - 1].id)
                .map(|c| c.skills.as_slice())
                .unwrap_or(&[]),
        };
        // 職業會學的技能（issue #55）
        let mut v = own.to_vec();
        if let Some(c) = self.class_of(i) {
            for l in &c.skills {
                if !v.iter().any(|x| x.skill == l.skill) {
                    v.push(l.clone());
                }
            }
        }
        v
    }

    /// 某職業的成長（沒寫的照 project.json 的 growth）。
    fn growth_for(&self, class: Option<&String>) -> Growth {
        let cfg = &self.game.project.config;
        let mut g = cfg.growth.clone();
        if let Some(cg) = class
            .and_then(|c| cfg.classes.get(c))
            .and_then(|c| c.growth.as_ref())
        {
            g.hp = cg.hp.unwrap_or(g.hp);
            g.attack = cg.attack.unwrap_or(g.attack);
            g.defense = cg.defense.unwrap_or(g.defense);
            g.mp = cg.mp.unwrap_or(g.mp);
        }
        g
    }

    /// 第 i 位隊員的職業 ID。
    fn class_id(&self, i: usize) -> Option<String> {
        let cfg = &self.game.project.config;
        match i {
            0 => cfg.player.class.clone(),
            _ => self
                .state
                .party
                .get(i - 1)
                .and_then(|m| cfg.companions.get(&m.id))
                .and_then(|c| c.class.clone()),
        }
    }

    /// 這位隊員目前會的技能（ID、技能），依學會等級排序。
    pub fn skills_of(&self, i: usize) -> Vec<(String, Skill)> {
        let level = self.member(i).level;
        let table = self.learn_table(i);
        let mut v: Vec<&SkillLearn> = table.iter().filter(|l| l.level <= level).collect();
        v.sort_by_key(|l| l.level);
        v.into_iter()
            .filter_map(|l| {
                self.game
                    .project
                    .skills
                    .get(&l.skill)
                    .map(|s| (l.skill.clone(), s.clone()))
            })
            .collect()
    }

    /// 夥伴加入；回傳是否真的加入。
    pub fn join_party(&mut self, id: &str) -> bool {
        if self.state.party.iter().any(|m| m.id == id) || self.member_count() >= MAX_PARTY {
            return false;
        }
        let Some(c) = self.game.project.config.companions.get(id).cloned() else {
            return false;
        };
        let g = self.growth_for(c.class.as_ref());
        let up = c.level.saturating_sub(1) as i64;
        let max_hp = c.hp + g.hp * up;
        let max_mp = if c.mp > 0 { c.mp + g.mp * up } else { 0 };
        self.state.party.push(Member {
            id: id.to_string(),
            stats: PlayerState {
                name: c.name.clone(),
                sprite: c.sprite.clone(),
                level: c.level.max(1),
                exp: 0,
                hp: max_hp,
                max_hp,
                attack: c.attack + g.attack * up,
                defense: c.defense + g.defense * up,
                gold: 0,
                weapon: None,
                armor: None,
                gear: BTreeMap::new(),
                mp: max_mp,
                max_mp,
                status: Vec::new(),
            },
        });
        self.toast(format!("{}加入了隊伍！", c.name));
        true
    }

    /// 夥伴離開；身上的裝備原本就在道具欄裡，只是卸下。
    pub fn leave_party(&mut self, id: &str) {
        if let Some(i) = self.state.party.iter().position(|m| m.id == id) {
            let m = self.state.party.remove(i);
            self.toast(format!("{}離開了隊伍。", m.stats.name));
        }
    }

    /// 全隊補滿 HP 與 MP。
    pub fn heal_party(&mut self) {
        for i in 0..self.member_count() {
            let m = self.member_mut(i);
            m.hp = m.max_hp;
            m.mp = m.max_mp;
        }
    }

    /// HP 比例最低、還站著的隊員（回復道具與單體回復技能的對象）。
    pub fn weakest_member(&self) -> usize {
        self.alive_members()
            .into_iter()
            .min_by_key(|&i| {
                let m = self.member(i);
                (m.hp * 1000) / m.max_hp.max(1)
            })
            .unwrap_or(0)
    }

    /// 目前地圖不存在或位置不可通行時，移到安全的位置。
    fn fix_position(&mut self) {
        let start = self.game.project.config.start.clone();
        if !self.game.maps.contains_key(&self.state.map) {
            self.state.map = start.map.clone();
            if let Some(&(x, y)) = self.map().spawns.get(&start.spawn) {
                self.state.x = x;
                self.state.y = y;
            }
        }
        // 坐的載具不見了（熱重載後）就下船
        if self.state.riding.is_some() && self.vehicle().is_none() {
            self.state.riding = None;
        }
        let (x, y) = (self.state.x, self.state.y);
        if !self.passable(x, y) && !self.ride_tile(x, y) {
            if let Some((nx, ny)) = self.nearest_walkable(x, y) {
                self.state.x = nx;
                self.state.y = ny;
            }
        }
    }

    fn nearest_walkable(&self, x: i32, y: i32) -> Option<(i32, i32)> {
        let m = self.map();
        let mut best: Option<(i32, (i32, i32))> = None;
        for yy in 0..m.height {
            for xx in 0..m.width {
                if self.passable(xx, yy) {
                    let d = (xx - x).abs() + (yy - y).abs();
                    if best.is_none_or(|(bd, _)| d < bd) {
                        best = Some((d, (xx, yy)));
                    }
                }
            }
        }
        best.map(|(_, p)| p)
    }

    pub fn map(&self) -> &rpg_schema::CompiledMap {
        &self.game.maps[&self.state.map]
    }

    pub fn tick(&mut self, dt: f32) {
        self.state.play_seconds += dt as f64;
        for t in &mut self.toasts {
            t.ttl -= dt;
        }
        self.toasts.retain(|t| t.ttl > 0.0);
        self.timer_tick(dt);
        // NPC 自主移動：只在自由探索、沒有排隊的指令時
        if !matches!(self.mode, Mode::Explore) || !self.queue.is_empty() {
            return;
        }
        let movers: Vec<(String, f32)> = self
            .map()
            .instances
            .iter()
            .filter_map(|i| match &i.kind {
                InstanceKind::Npc(n) => n.movement.as_ref().map(|m| (i.id.clone(), m.every())),
                _ => None,
            })
            .collect();
        for (id, every) in movers {
            let t = self.npc_timers.entry(id.clone()).or_insert(every);
            *t -= dt;
            if *t <= 0.0 {
                *t = every;
                self.npc_move(&id);
            }
        }
    }

    /// 計時器倒數（issue #65）：探索和對話時才走，戰鬥、選單、商店時暫停。
    /// 時間到時若正在對話，等回到探索再執行 on_end。
    pub fn timer_tick(&mut self, dt: f32) {
        let Some(t) = self.state.timer.as_mut() else {
            return;
        };
        if t.left > 0.0 {
            if !matches!(self.mode, Mode::Explore | Mode::Dialogue(_)) {
                return;
            }
            t.left = (t.left - dt).max(0.0);
        }
        if t.left <= 0.0 && matches!(self.mode, Mode::Explore) && self.queue.is_empty() {
            let t = self.state.timer.take().expect("timer");
            self.sounds.push("error".into());
            self.run_script(t.on_end);
        }
    }

    /// 目前的色調：tint 指令設的優先，沒有就用地圖的。
    pub fn current_tint(&self) -> Option<[f32; 4]> {
        let t = self.state.tint.as_deref().or(self.map().tint.as_deref())?;
        rpg_schema::model::parse_tint(t).flatten()
    }

    /// 目前的天氣：weather 指令（同一張地圖）優先，沒有就用地圖的。
    pub fn current_weather(&self) -> Option<rpg_schema::model::WeatherKind> {
        use rpg_schema::model::WeatherKind;
        let w = match &self.state.weather {
            Some((m, w)) if *m == self.state.map => Some(*w),
            _ => self.map().weather,
        };
        w.filter(|w| *w != WeatherKind::None)
    }

    /// 計時器剩下的秒數（沒有計時器時是 None）。
    pub fn timer_left(&self) -> Option<f32> {
        self.state.timer.as_ref().map(|t| t.left)
    }

    /// 讓目前地圖上所有會走動的 NPC 各走一步（測試用；播放器由 tick 依時間呼叫）。
    pub fn npc_turn(&mut self) {
        let ids: Vec<String> = self
            .map()
            .instances
            .iter()
            .filter(|i| matches!(&i.kind, InstanceKind::Npc(n) if n.movement.is_some()))
            .map(|i| i.id.clone())
            .collect();
        for id in ids {
            self.npc_move(&id);
        }
    }

    /// 一位 NPC 照 movement 走一步；走不過去就原地等。
    fn npc_move(&mut self, id: &str) {
        let Some(inst) = self.map().instances.iter().find(|i| i.id == id).cloned() else {
            return;
        };
        let InstanceKind::Npc(n) = &inst.kind else {
            return;
        };
        let Some(mv) = n.movement.clone() else {
            return;
        };
        if self.npc_hidden(n) {
            return;
        }
        let pos = self.inst_pos(&inst);
        let home = (inst.x, inst.y);
        let (dir, advance) = match mv.kind {
            MoveKind::Random => {
                // 五分之一的機率原地不動
                let k = (self.npc_rng.next_f64() * 5.0) as usize;
                let dirs = [Dir::Up, Dir::Down, Dir::Left, Dir::Right];
                match dirs.get(k) {
                    Some(d) => (*d, false),
                    None => return,
                }
            }
            MoveKind::Patrol => {
                let path: Vec<Dir> = mv
                    .path
                    .as_deref()
                    .unwrap_or("")
                    .chars()
                    .filter_map(Dir::from_letter)
                    .collect();
                if path.is_empty() {
                    return;
                }
                let i = self
                    .state
                    .instances
                    .get(id)
                    .and_then(|s| s.step)
                    .unwrap_or(0);
                (path[i as usize % path.len()], true)
            }
        };
        let (dx, dy) = dir.delta();
        let to = (pos.0 + dx, pos.1 + dy);
        let in_range = mv.kind == MoveKind::Patrol
            || (home.0.abs_diff(to.0) + home.1.abs_diff(to.1)) <= mv.radius();
        let free = in_range
            && self.cell_walkable_static(to.0, to.1)
            && self.instances_at(self.map(), to.0, to.1).is_empty()
            && to != (self.state.x, self.state.y);
        let st = self.state.instances.entry(id.to_string()).or_default();
        st.face = Some(Facing::from_dir(dir));
        if !free {
            return;
        }
        st.pos = Some(to);
        if advance {
            st.step = Some(st.step.unwrap_or(0) + 1);
        }
        self.npc_steps.push(NpcStep {
            id: id.to_string(),
            from: pos,
            to,
        });
    }

    pub fn toast(&mut self, text: impl Into<String>) {
        let text = text.into();
        if let Some(t) = self.toasts.iter_mut().find(|t| t.text == text) {
            t.ttl = TOAST_SECONDS;
            return;
        }
        self.toasts.push(Toast {
            text,
            ttl: TOAST_SECONDS,
        });
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
    }

    // ───────────────────────── 查詢 ─────────────────────────

    pub fn flag(&self, name: &str) -> bool {
        self.state.flags.get(name).is_some_and(|v| v.truthy())
    }

    /// 數值變數（issue #45）：沒設定過是 0；旗標 true 是 1、false 是 0。
    pub fn var(&self, name: &str) -> i64 {
        match self.state.flags.get(name) {
            Some(FlagValue::Int(i)) => *i,
            Some(FlagValue::Bool(b)) => *b as i64,
            None => 0,
        }
    }

    pub fn item_count(&self, id: &str) -> u32 {
        self.state.inventory.get(id).copied().unwrap_or(0)
    }

    /// 地圖上這個實例頭上要畫的記號：NPC 有任務可接、可回報；告示牌還沒看過。
    pub fn head_mark(&self, inst: &rpg_schema::Instance) -> Option<HeadMark> {
        match &inst.kind {
            InstanceKind::Npc(n) if !self.npc_hidden(n) => {
                let mut mark = None;
                for (qid, q) in &self.game.project.quests {
                    if q.giver != n.npc {
                        continue;
                    }
                    match self.quest_state(qid) {
                        QuestState::Ready => return Some(HeadMark::QuestReady),
                        QuestState::NotStarted if self.check(&q.requires) => {
                            mark = Some(HeadMark::QuestOffer)
                        }
                        _ => {}
                    }
                }
                mark
            }
            InstanceKind::Sign(_) if !self.used(&inst.id) => Some(HeadMark::Unread),
            _ => None,
        }
    }

    pub fn quest_state(&self, id: &str) -> QuestState {
        self.state
            .quests
            .get(id)
            .map(|q| q.state)
            .unwrap_or(QuestState::NotStarted)
    }

    pub fn check(&self, c: &Condition) -> bool {
        if let Some(f) = &c.flag {
            if !self.flag(f) {
                return false;
            }
        }
        if let Some(f) = &c.not_flag {
            if self.flag(f) {
                return false;
            }
        }
        if let Some(it) = &c.has_item {
            if self.item_count(it) < c.count.unwrap_or(1) {
                return false;
            }
        }
        if let (Some(q), Some(s)) = (&c.quest, c.state) {
            if self.quest_state(q) != s {
                return false;
            }
        }
        if let Some(all) = &c.all {
            if !all.iter().all(|x| self.check(x)) {
                return false;
            }
        }
        if let Some(any) = &c.any {
            if !any.iter().any(|x| self.check(x)) {
                return false;
            }
        }
        if let Some(m) = &c.in_party {
            if !self.state.party.iter().any(|p| &p.id == m) {
                return false;
            }
        }
        if let Some(v) = &c.var {
            let x = self.var(v);
            if c.at_least.is_some_and(|n| x < n)
                || c.below.is_some_and(|n| x >= n)
                || c.equals.is_some_and(|n| x != n)
            {
                return false;
            }
        }
        if c.gold.is_some_and(|g| self.state.player.gold < g) {
            return false;
        }
        if c.level.is_some_and(|l| self.state.player.level < l) {
            return false;
        }
        if let Some(pc) = &c.plugin {
            // 腳本出錯當作不成立（驗證時已經檢查過函式在不在）
            let game = self.script_state();
            if !self
                .game
                .plugins
                .run_condition(&pc.run, &game, &pc.args)
                .unwrap_or(false)
            {
                return false;
            }
        }
        true
    }

    /// 給擴充腳本看的遊戲狀態（issue #64，唯讀）。
    pub fn script_state(&self) -> serde_json::Value {
        let p = &self.state.player;
        let flags: serde_json::Map<String, serde_json::Value> = self
            .state
            .flags
            .iter()
            .map(|(k, v)| {
                let v = match v {
                    FlagValue::Bool(b) => serde_json::json!(b),
                    FlagValue::Int(i) => serde_json::json!(i),
                };
                (k.clone(), v)
            })
            .collect();
        let quests: serde_json::Map<String, serde_json::Value> = self
            .game
            .project
            .quests
            .keys()
            .map(|q| {
                let s = serde_json::to_value(self.quest_state(q)).unwrap_or_default();
                (q.clone(), s)
            })
            .collect();
        serde_json::json!({
            "map": self.state.map,
            "x": self.state.x,
            "y": self.state.y,
            "name": p.name,
            "level": p.level,
            "exp": p.exp,
            "gold": p.gold,
            "hp": p.hp,
            "max_hp": p.max_hp,
            "mp": p.mp,
            "max_mp": p.max_mp,
            "steps": self.state.steps,
            "play_seconds": self.state.play_seconds as i64,
            "battles_won": self.state.battles_won,
            "flags": flags,
            "items": self.state.inventory,
            "party": self.state.party.iter().map(|m| m.id.clone()).collect::<Vec<_>>(),
            "quests": quests,
        })
    }

    /// 這個 NPC 現在是不是從地圖上消失了（hidden_when 成立）。
    pub fn npc_hidden(&self, n: &NpcBlock) -> bool {
        !n.hidden_when.is_empty() && self.check(&n.hidden_when)
    }

    /// 主角含裝備加成的攻擊力。
    pub fn total_attack(&self) -> i64 {
        self.attack_of(0)
    }

    pub fn total_defense(&self) -> i64 {
        self.defense_of(0)
    }

    /// 第 i 位隊員含裝備加成的攻擊力。
    pub fn attack_of(&self, i: usize) -> i64 {
        self.member(i).attack + self.equip_bonus(i, |it| it.attack)
    }

    /// 武器的屬性（issue #54）。
    pub fn weapon_element(&self, i: usize) -> Option<String> {
        let w = self.member(i).weapon.as_ref()?;
        self.game.project.items.get(w)?.element.clone()
    }

    pub fn defense_of(&self, i: usize) -> i64 {
        self.member(i).defense + self.equip_bonus(i, |it| it.defense)
    }

    fn equip_bonus(&self, i: usize, f: impl Fn(&Item) -> i64) -> i64 {
        self.equipment_of(i)
            .into_iter()
            .filter_map(|(_, id)| self.game.project.items.get(&id))
            .map(f)
            .sum()
    }

    /// 第 i 位隊員某個欄位裝的東西（issue #55）。
    pub fn equipped(&self, i: usize, slot: EquipSlot) -> Option<&str> {
        let p = self.member(i);
        match slot {
            EquipSlot::Weapon => p.weapon.as_deref(),
            EquipSlot::Body => p.armor.as_deref(),
            other => p.gear.get(other.key()).map(String::as_str),
        }
    }

    fn set_equipped(&mut self, i: usize, slot: EquipSlot, id: Option<String>) {
        let p = self.member_mut(i);
        match slot {
            EquipSlot::Weapon => p.weapon = id,
            EquipSlot::Body => p.armor = id,
            other => match id {
                Some(id) => {
                    p.gear.insert(other.key().to_string(), id);
                }
                None => {
                    p.gear.remove(other.key());
                }
            },
        }
    }

    /// 第 i 位隊員身上所有裝備（欄位、道具 ID）。
    pub fn equipment_of(&self, i: usize) -> Vec<(EquipSlot, String)> {
        EquipSlot::ALL
            .iter()
            .filter_map(|&s| self.equipped(i, s).map(|id| (s, id.to_string())))
            .collect()
    }

    /// 第 i 位隊員有沒有裝著這件道具。
    pub fn is_equipped_by(&self, i: usize, id: &str) -> bool {
        EquipSlot::ALL
            .iter()
            .any(|&s| self.equipped(i, s) == Some(id))
    }

    /// 裝著這件道具的隊員編號（0 是主角）。
    pub fn wearers(&self, id: &str) -> Vec<usize> {
        (0..self.member_count())
            .filter(|&i| self.is_equipped_by(i, id))
            .collect()
    }

    /// 第 i 位想裝備，但每一件都穿在別人身上時，回傳提示訊息。
    fn worn_by_others(&self, i: usize, item: &Item) -> Option<String> {
        let wearers = self.wearers(&item.id);
        let first = *wearers.first()?;
        if wearers.contains(&i) || (wearers.len() as u32) < self.item_count(&item.id) {
            return None;
        }
        Some(format!(
            "{}由{}裝備中。",
            item.name,
            self.member(first).name
        ))
    }

    /// 第 i 位隊員的職業。
    pub fn class_of(&self, i: usize) -> Option<&rpg_schema::model::ClassDef> {
        let cfg = &self.game.project.config;
        let id = match i {
            0 => cfg.player.class.as_ref(),
            _ => self
                .state
                .party
                .get(i - 1)
                .and_then(|m| cfg.companions.get(&m.id))
                .and_then(|c| c.class.as_ref()),
        }?;
        cfg.classes.get(id)
    }

    /// 職業能不能裝備這件（沒寫 equip_type 或職業沒限制都可以）。
    pub fn can_equip(&self, i: usize, item: &Item) -> bool {
        match (self.class_of(i), &item.equip_type) {
            (Some(c), Some(t)) if !c.equip.is_empty() => c.equip.contains(t),
            _ => true,
        }
    }

    /// 換上這件裝備後的攻擊與防禦（選單顯示換裝前後用）。
    pub fn stats_with(&self, i: usize, item: &Item) -> (i64, i64) {
        let Some(slot) = item.equip_slot() else {
            return (self.attack_of(i), self.defense_of(i));
        };
        let old = self
            .equipped(i, slot)
            .and_then(|id| self.game.project.items.get(id));
        let (oa, od) = old.map_or((0, 0), |o| (o.attack, o.defense));
        let wearing = self.equipped(i, slot) == Some(item.id.as_str());
        if wearing {
            (self.attack_of(i) - oa, self.defense_of(i) - od)
        } else {
            (
                self.attack_of(i) - oa + item.attack,
                self.defense_of(i) - od + item.defense,
            )
        }
    }

    pub fn exp_to_next(&self) -> i64 {
        self.game.project.config.growth.exp_per_level.max(1) * self.state.player.level as i64
    }

    /// 文字代入 {player}、{gold}、{var:名稱}。
    pub fn format(&self, text: &str) -> String {
        let mut out = text
            .replace("{player}", &self.state.player.name)
            .replace("{gold}", &self.state.player.gold.to_string());
        while let Some(i) = out.find("{var:") {
            let Some(j) = out[i..].find('}') else { break };
            let name = out[i + 5..i + j].to_string();
            out.replace_range(i..i + j + 1, &self.var(&name).to_string());
        }
        out
    }

    /// 目前對話行的（說話者、文字）。
    pub fn dialogue_line(&self) -> Option<(Option<String>, String)> {
        let Mode::Dialogue(v) = &self.mode else {
            return None;
        };
        let d = self.game.project.dialogues.get(&v.dialogue)?;
        let line = d.lines.get(v.line);
        let speaker = line
            .and_then(|l| l.speaker())
            .or(d.speaker.as_deref())
            .map(|s| self.format(s));
        let text = line.map(|l| self.format(l.text())).unwrap_or_default();
        Some((speaker, text))
    }

    /// 目前這句對話的頭像與立繪（v0.8.8，issue #40）。
    /// 頭像沒指定時，用說話者的角色圖（目前地圖上同名的 NPC、主角或夥伴）。
    pub fn dialogue_art(&self) -> (Option<Portrait>, Option<String>) {
        let Mode::Dialogue(v) = &self.mode else {
            return (None, None);
        };
        let Some(d) = self.game.project.dialogues.get(&v.dialogue) else {
            return (None, None);
        };
        let line = d.lines.get(v.line);
        let bust = line
            .and_then(|l| l.bust())
            .or(d.bust.as_deref())
            .filter(|b| *b != "none")
            .map(str::to_string);
        let portrait = match line.and_then(|l| l.portrait()).or(d.portrait.as_deref()) {
            Some("none") => None,
            Some(p) => Some(Portrait::Image(p.to_string())),
            None => {
                let speaker = line.and_then(|l| l.speaker()).or(d.speaker.as_deref());
                speaker
                    .and_then(|s| self.speaker_sprite(&self.format(s)))
                    .map(Portrait::Character)
            }
        };
        (portrait, bust)
    }

    /// 說話者名字對應的角色圖。
    fn speaker_sprite(&self, name: &str) -> Option<String> {
        if name == self.state.player.name {
            return Some(self.state.player.sprite.clone());
        }
        if let Some(m) = self.state.party.iter().find(|m| m.stats.name == name) {
            return Some(m.stats.sprite.clone());
        }
        self.map().instances.iter().find_map(|i| match &i.kind {
            InstanceKind::Npc(n) if n.name.as_deref().unwrap_or(&n.npc) == name => {
                Some(n.sprite.clone().unwrap_or_else(|| format!("npc_{}", n.npc)))
            }
            _ => None,
        })
    }

    /// 對話目前是否顯示選項（最後一行且有選項）。
    pub fn dialogue_showing_choices(&self) -> bool {
        match &self.mode {
            Mode::Dialogue(v) => {
                let n = self
                    .game
                    .project
                    .dialogues
                    .get(&v.dialogue)
                    .map(|d| d.lines.len())
                    .unwrap_or(0);
                !v.choices.is_empty() && v.line + 1 >= n
            }
            _ => false,
        }
    }

    /// 背包清單（依道具 ID 排序）：（ID、名稱、數量、主角是否裝備中）。
    pub fn inventory_list(&self) -> Vec<(String, String, u32, bool)> {
        self.inventory_list_of(0)
    }

    /// 同 [`Engine::inventory_list`]，看第 i 位隊員有沒有裝備。
    pub fn inventory_list_of(&self, i: usize) -> Vec<(String, String, u32, bool)> {
        let p = self.member(i.min(self.member_count() - 1));
        self.state
            .inventory
            .iter()
            .filter(|(_, n)| **n > 0)
            .map(|(id, n)| {
                let equipped = EquipSlot::ALL.iter().any(|&s| match s {
                    EquipSlot::Weapon => p.weapon.as_deref() == Some(id),
                    EquipSlot::Body => p.armor.as_deref() == Some(id),
                    other => p.gear.get(other.key()) == Some(id),
                });
                (
                    id.clone(),
                    self.game.item_name(id).to_string(),
                    *n,
                    equipped,
                )
            })
            .collect()
    }

    /// 任務清單：（名稱、狀態、進度文字）。
    pub fn quest_list(&self) -> Vec<(String, QuestState, String)> {
        let mut out = Vec::new();
        for (id, q) in &self.game.project.quests {
            let st = self.quest_state(id);
            if st == QuestState::NotStarted {
                continue;
            }
            let progress: Vec<String> = q
                .objectives
                .iter()
                .map(|o| {
                    let (cur, need) = self.objective_progress(id, o);
                    let what = if let Some(e) = &o.defeat {
                        format!(
                            "打倒{}",
                            self.game
                                .project
                                .enemies
                                .get(e)
                                .map(|x| x.name.as_str())
                                .unwrap_or(e)
                        )
                    } else if let Some(i) = &o.collect {
                        format!("收集{}", self.game.item_name(i))
                    } else {
                        format!("和{}交談", o.talk.as_deref().unwrap_or("?"))
                    };
                    format!("{what} {}/{need}", cur.min(need))
                })
                .collect();
            out.push((q.name.clone(), st, progress.join("、")));
        }
        out
    }

    fn objective_progress(&self, qid: &str, o: &Objective) -> (u32, u32) {
        let counters = self.state.quests.get(qid).map(|q| &q.counters);
        let cur = if let Some(e) = &o.defeat {
            counters.and_then(|c| c.get(e)).copied().unwrap_or(0)
        } else if let Some(i) = &o.collect {
            self.item_count(i)
        } else if let Some(n) = &o.talk {
            counters
                .and_then(|c| c.get(&format!("talk:{n}")))
                .copied()
                .unwrap_or(0)
        } else {
            0
        };
        (cur, o.count)
    }

    // ───────────────────────── 輸入 ─────────────────────────

    pub fn press(&mut self, input: Input) {
        // 遊戲結束畫面由播放器處理，這時引擎不收按鍵
        if self.game_over {
            return;
        }
        if let Some(t) = &mut self.trace {
            t.push(debug::input_name(input).to_string());
        }
        self.recorder.push(input);
        self.plugin_calls = 0;
        self.press_inner(input);
        if self.is_idle() && self.recorder.inputs.len() >= debug::KEEP_INPUTS {
            self.recorder.reset(&self.state, self.rng.state());
        }
    }

    /// 在一般走路畫面、沒有待執行的指令：這時候的狀態可以完整存成快照起點。
    pub fn is_idle(&self) -> bool {
        matches!(self.mode, Mode::Explore) && self.queue.is_empty()
    }

    pub fn rng_state(&self) -> u64 {
        self.rng.state()
    }

    pub fn set_rng_state(&mut self, state: u64) {
        self.rng = Rng::from_state(state);
    }

    fn press_inner(&mut self, input: Input) {
        self.last_move = None;
        let before = self.snapshot();
        let map_before = self.state.map.clone();
        match &self.mode {
            Mode::Explore => self.explore_input(input),
            Mode::Dialogue(_) => self.dialogue_input(input),
            Mode::Battle(_) => self.battle_input(input),
            Mode::Menu(_) => self.menu_input(input),
            Mode::Message(_) => self.message_input(input),
            Mode::Shop(_) => self.shop_input(input),
            Mode::NameInput(_) => self.name_input(input),
            Mode::NumberInput(_) => self.number_input(input),
        }
        self.pump();
        // 進到新地圖：播放這張地圖的過場（過場裡又換地圖就再檢查，最多 4 次）
        let mut last = map_before;
        for _ in 0..4 {
            if self.state.map == last || !matches!(self.mode, Mode::Explore) {
                break;
            }
            last = self.state.map.clone();
            self.queue_cutscenes();
            self.pump();
        }
        let after = self.snapshot();
        self.emit_sounds(input, &before, &after);
    }

    /// 要播的音效（事件名稱或 project.json 的 sounds 名稱）。
    pub fn sound(&mut self, name: impl Into<String>) {
        self.sounds.push(name.into());
    }

    fn snapshot(&self) -> Snap {
        let (kind, cursor, line, enemy_hp) = match &self.mode {
            Mode::Explore => (0, 0, 0, 0),
            Mode::Dialogue(v) => (1, v.cursor, v.line, 0),
            Mode::Battle(b) => (
                2,
                b.cursor + 10 * (b.phase != BattlePhase::Command) as usize,
                b.messages.len(),
                b.enemies.iter().map(|f| f.hp).sum(),
            ),
            Mode::Menu(m) => (
                3,
                m.cursor + 1000 * m.confirm.as_ref().map_or(0, |c| c.cursor + 1),
                m.member,
                0,
            ),
            Mode::Message(m) => (
                4,
                m.cursor + 1000 * m.confirm.as_ref().map_or(0, |c| c.cursor + 1),
                0,
                0,
            ),
            Mode::Shop(v) => (
                5,
                v.cursor
                    + 100 * (v.tab == ShopTab::Sell) as usize
                    + 1000 * v.confirm.as_ref().map_or(0, |c| c.cursor + 1),
                0,
                0,
            ),
            Mode::NameInput(v) => (6, v.cursor, v.text.chars().count(), 0),
            Mode::NumberInput(v) => (7, v.cursor, v.value() as usize, 0),
        };
        Snap {
            kind,
            cursor,
            line,
            enemy_hp,
            battles_won: self.state.battles_won,
            level: self.state.player.level,
            gold: self.state.player.gold,
            hp: self.state.player.hp,
            items: self.state.inventory.values().map(|n| *n as u64).sum(),
            quests: self
                .state
                .quests
                .values()
                .map(|q| q.state as u8 as u64 + 1)
                .sum::<u64>()
                + self.state.quests.len() as u64 * 100,
            map: self.state.map.clone(),
            save: self.save_requested,
        }
    }

    /// 比較按鍵前後的狀態，推出該播的音效；同一次按鍵最多兩個。
    fn emit_sounds(&mut self, input: Input, a: &Snap, b: &Snap) {
        let mut out: Vec<&str> = Vec::new();
        if b.level > a.level {
            out.push("level_up");
        }
        if a.kind != 2 && b.kind == 2 {
            out.push("encounter");
        } else if a.kind == 2 && b.kind != 2 {
            out.push(if b.battles_won > a.battles_won {
                "victory"
            } else {
                "defeat"
            });
        }
        if b.quests != a.quests {
            out.push("quest");
        }
        if b.save && !a.save {
            out.push("save");
        }
        if a.kind == 2 && b.kind == 2 {
            if b.enemy_hp < a.enemy_hp {
                out.push("hit");
            }
            if b.hp < a.hp {
                out.push("hurt");
            }
        }
        if b.items > a.items && b.gold < a.gold || b.gold > a.gold && b.items < a.items {
            out.push("buy");
        } else if b.items > a.items && out.is_empty() {
            out.push("chest");
        }
        if b.hp > a.hp && b.level == a.level && a.kind != 2
            || a.kind == 2 && b.kind == 2 && b.hp > a.hp
        {
            out.push("heal");
        }
        if b.map != a.map && self.last_move.is_some_and(|m| m.warped && !m.seamless) {
            out.push("door");
        }
        if out.is_empty() && a.kind == b.kind && a.kind != 0 {
            if b.cursor != a.cursor {
                out.push("cursor");
            } else if input == Input::Confirm && (b.line != a.line || a.kind == 1) {
                out.push("confirm");
            }
        } else if out.is_empty() && a.kind != b.kind && input == Input::Confirm {
            out.push("confirm");
        }
        for s in out.into_iter().take(2) {
            self.sounds.push(s.to_string());
        }
    }

    fn explore_input(&mut self, input: Input) {
        if let Some(f) = input.facing() {
            self.state.facing = f;
            let (dx, dy) = f.delta();
            self.try_move(self.state.x + dx, self.state.y + dy);
            return;
        }
        match input {
            Input::Confirm => {
                let (dx, dy) = self.state.facing.delta();
                self.interact(self.state.x + dx, self.state.y + dy);
            }
            Input::Cancel => {
                self.mode = Mode::Menu(MenuState {
                    cursor: 0,
                    member: 0,
                    confirm: None,
                })
            }
            _ => {}
        }
    }

    /// 不看動態狀態（關卡、寶箱）的可通行判斷，只看圖塊。
    pub(crate) fn cell_walkable_static(&self, x: i32, y: i32) -> bool {
        Self::tile_walkable(&self.game, self.map(), x, y)
    }

    /// 這格的圖塊屬性（梯子、草叢、傷害地板）。
    pub fn tile_info(&self, x: i32, y: i32) -> Option<&rpg_schema::compile::TileInfo> {
        self.map().tile(x, y).and_then(|t| self.game.tiles.get(t))
    }

    /// 梯子只能上下走：從梯子或往梯子橫著走不行（issue #51）。
    pub fn ladder_ok(&self, from: (i32, i32), to: (i32, i32)) -> bool {
        if from.1 != to.1 {
            return true;
        }
        let ladder = |p: (i32, i32)| self.tile_info(p.0, p.1).is_some_and(|t| t.ladder);
        !ladder(from) && !ladder(to)
    }

    fn tile_walkable(game: &CompiledGame, m: &rpg_schema::CompiledMap, x: i32, y: i32) -> bool {
        m.tile(x, y).is_some_and(|t| game.walkable_tile(t))
    }

    fn used(&self, id: &str) -> bool {
        self.state.instances.get(id).is_some_and(|s| s.used)
    }

    fn mark_used(&mut self, id: &str) {
        self.state.instances.entry(id.to_string()).or_default().used = true;
    }

    /// 這格有沒有擋路的實例；回傳擋路時要顯示的文字。
    fn blocked_by_instance(&self, x: i32, y: i32) -> Option<Option<String>> {
        self.blocked_on(self.map(), x, y)
    }

    fn blocked_on(&self, m: &rpg_schema::CompiledMap, x: i32, y: i32) -> Option<Option<String>> {
        for inst in self.instances_at(m, x, y) {
            match &inst.kind {
                InstanceKind::Npc(n) if n.solid && !self.npc_hidden(n) => return Some(None),
                InstanceKind::Chest(_)
                | InstanceKind::Shop(_)
                | InstanceKind::Inn(_)
                | InstanceKind::Sign(_)
                | InstanceKind::SavePoint(_) => return Some(None),
                InstanceKind::Gate(g) if !self.check(&g.open_when) => {
                    return Some(Some(
                        g.blocked_text
                            .clone()
                            .unwrap_or_else(|| "前面過不去。".into()),
                    ))
                }
                InstanceKind::Script(s)
                    if s.trigger == Trigger::Interact && !(s.once && self.used(&inst.id)) =>
                {
                    return Some(None)
                }
                InstanceKind::Door(d) => {
                    if let Some(k) = &d.locked_by {
                        if !self.used(&inst.id) && self.item_count(k) == 0 {
                            return Some(Some(format!(
                                "門鎖住了。需要【{}】。",
                                self.game.item_name(k)
                            )));
                        }
                    }
                }
                _ => {}
            }
        }
        None
    }

    /// 實例現在的位置（過場走位過就用新位置）。
    pub fn inst_pos(&self, inst: &rpg_schema::Instance) -> (i32, i32) {
        self.state
            .instances
            .get(&inst.id)
            .and_then(|s| s.pos)
            .unwrap_or((inst.x, inst.y))
    }

    /// 實例過場轉向後面向的方向。
    pub fn inst_face(&self, id: &str) -> Option<Facing> {
        self.state.instances.get(id).and_then(|s| s.face)
    }

    /// 某張地圖某格上的實例（含走位過的）。
    pub fn instances_at<'a>(
        &self,
        m: &'a rpg_schema::CompiledMap,
        x: i32,
        y: i32,
    ) -> Vec<&'a rpg_schema::Instance> {
        m.instances
            .iter()
            .filter(|i| self.inst_pos(i) == (x, y))
            .collect()
    }

    /// 這格現在能不能走（含實例）。
    pub fn passable(&self, x: i32, y: i32) -> bool {
        (self.cell_walkable_static(x, y) || self.ride_tile(x, y))
            && self.blocked_by_instance(x, y).is_none()
    }

    /// 任一張地圖的某格現在能不能走（含實例）。
    pub fn passable_on(&self, map: &str, x: i32, y: i32) -> bool {
        let Some(m) = self.game.maps.get(map) else {
            return false;
        };
        let ride = map == self.state.map && self.ride_tile(x, y);
        (Self::tile_walkable(&self.game, m, x, y) || ride) && self.blocked_on(m, x, y).is_none()
    }

    /// 從某張地圖走出 (x, y)（在地圖外）時會到哪裡；沒有相鄰地圖或對面不能走時回傳 None。
    pub fn neighbor_target(&self, map: &str, x: i32, y: i32) -> Option<(String, i32, i32)> {
        let m = self.game.maps.get(map)?;
        let nb = &m.neighbors;
        let target = if x < 0 {
            nb.west.clone()
        } else if x >= m.width {
            nb.east.clone()
        } else if y < 0 {
            nb.north.clone()
        } else if y >= m.height {
            nb.south.clone()
        } else {
            None
        }?;
        let t = self.game.maps.get(&target)?;
        let (tw, th) = (t.width, t.height);
        let (nx, ny) = if x < 0 {
            (tw - 1, y.min(th - 1))
        } else if x >= m.width {
            (0, y.min(th - 1))
        } else if y < 0 {
            (x.min(tw - 1), th - 1)
        } else {
            (x.min(tw - 1), 0)
        };
        self.passable_on(&target, nx, ny)
            .then_some((target, nx, ny))
    }

    /// 正在坐的載具（目前地圖上的實例）。
    pub fn vehicle(&self) -> Option<(rpg_schema::Instance, VehicleBlock)> {
        let id = self.state.riding.as_ref()?;
        self.map().instances.iter().find_map(|i| match &i.kind {
            InstanceKind::Vehicle(v) if &i.id == id => Some((i.clone(), v.clone())),
            _ => None,
        })
    }

    /// 坐著載具時，這格是不是載具能走的圖塊（例如水）。
    pub fn ride_tile(&self, x: i32, y: i32) -> bool {
        let Some((_, v)) = self.vehicle() else {
            return false;
        };
        self.map()
            .tile(x, y)
            .is_some_and(|t| v.on_tiles().contains(&t))
    }

    /// 坐著載具移動：在水上走，往陸地走就下船，載具停在原地。
    fn ride_move(&mut self, x: i32, y: i32) {
        let Some((inst, v)) = self.vehicle() else {
            self.state.riding = None;
            return;
        };
        if !self.map().in_bounds(x, y) {
            self.toast(format!("{}不能離開這張地圖。", v.display_name()));
            return;
        }
        let blocked = self.instances_at(self.map(), x, y).iter().any(|i| {
            i.id != inst.id && !matches!(i.kind, InstanceKind::Npc(ref n) if self.npc_hidden(n))
        });
        if self.ride_tile(x, y) && !blocked {
            let from = (self.state.x, self.state.y);
            self.state.x = x;
            self.state.y = y;
            self.state.steps += 1;
            self.state.instances.entry(inst.id.clone()).or_default().pos = Some((x, y));
            self.last_move = Some(Move {
                from,
                to: (x, y),
                warped: false,
                seamless: false,
            });
            return;
        }
        if self.cell_walkable_static(x, y) && self.blocked_by_instance(x, y).is_none() {
            // 下船：載具留在現在這格
            let here = (self.state.x, self.state.y);
            self.state.instances.entry(inst.id.clone()).or_default().pos = Some(here);
            self.state.riding = None;
            self.toast(format!("離開了{}。", v.display_name()));
            self.try_move(x, y);
        }
    }

    /// 面向載具按確認：條件成立就坐上去。
    fn board(&mut self, inst: &rpg_schema::Instance, v: &VehicleBlock) {
        if !self.check(&v.board_when) {
            let msg = v
                .blocked_text
                .clone()
                .unwrap_or_else(|| format!("現在還不能使用{}。", v.display_name()));
            self.toast(msg);
            return;
        }
        let (x, y) = self.inst_pos(inst);
        let from = (self.state.x, self.state.y);
        self.state.riding = Some(inst.id.clone());
        self.state.x = x;
        self.state.y = y;
        self.last_move = Some(Move {
            from,
            to: (x, y),
            warped: false,
            seamless: false,
        });
        self.toast(format!("坐上了{}。", v.display_name()));
    }

    fn try_move(&mut self, x: i32, y: i32) {
        if self.state.riding.is_some() {
            self.ride_move(x, y);
            return;
        }
        let (w, h) = (self.map().width, self.map().height);
        if x < 0 || y < 0 || x >= w || y >= h {
            self.try_neighbor(x, y);
            return;
        }
        if !self.cell_walkable_static(x, y) {
            return;
        }
        if !self.ladder_ok((self.state.x, self.state.y), (x, y)) {
            return;
        }
        if let Some(msg) = self.blocked_by_instance(x, y) {
            if let Some(m) = msg {
                self.toast(m);
            }
            return;
        }
        let from = (self.state.x, self.state.y);
        self.state.x = x;
        self.state.y = y;
        self.state.steps += 1;
        self.last_move = Some(Move {
            from,
            to: (x, y),
            warped: false,
            seamless: false,
        });
        self.on_enter(x, y);
    }

    /// 走出地圖邊緣：有相鄰地圖就進去，出現在對面邊緣的同一列（或同一欄）。
    fn try_neighbor(&mut self, x: i32, y: i32) {
        let Some((target, nx, ny)) = self.neighbor_target(&self.state.map, x, y) else {
            return;
        };
        let from = (self.state.x, self.state.y);
        self.state.map = target;
        self.state.x = nx;
        self.state.y = ny;
        self.state.steps += 1;
        self.last_move = Some(Move {
            from,
            to: (nx, ny),
            warped: true,
            seamless: true,
        });
        let name = self.map().name.clone();
        self.toast(name);
        self.on_enter(nx, ny);
    }

    fn on_enter(&mut self, x: i32, y: i32) {
        let insts: Vec<_> = self
            .instances_at(self.map(), x, y)
            .into_iter()
            .cloned()
            .collect();
        for inst in insts {
            match &inst.kind {
                InstanceKind::Door(d) => {
                    if let Some(k) = &d.locked_by {
                        if d.consume_key && !self.used(&inst.id) {
                            self.remove_item(k, 1);
                            self.mark_used(&inst.id);
                            self.toast(format!("用掉了【{}】，門打開了。", self.game.item_name(k)));
                        }
                    }
                    self.teleport(&d.door, &d.spawn);
                    return;
                }
                InstanceKind::Script(s) if s.trigger == Trigger::Touch => {
                    if s.once && self.used(&inst.id) {
                        continue;
                    }
                    if s.once {
                        self.mark_used(&inst.id);
                    }
                    for st in s.script.iter().rev() {
                        self.queue.push_front(Action::Step(st.clone()));
                    }
                    return;
                }
                _ => {}
            }
        }
        // 傷害地板（issue #51）：全隊扣血，最低剩 1
        let dmg = self.tile_info(x, y).map(|t| t.damage).unwrap_or(0);
        if dmg > 0 {
            self.state.player.hp = self.state.player.hp.saturating_sub(dmg as i64).max(1);
            for m in &mut self.state.party {
                if m.stats.hp > 0 {
                    m.stats.hp = m.stats.hp.saturating_sub(dmg as i64).max(1);
                }
            }
            self.sounds.push("hurt".into());
        }
        // 區域：從區域外走進來時執行 on_enter；有遇敵組合就取代遇敵區
        let m = self.map();
        let idx = m.index(x, y);
        let region = m.region_at.get(idx).copied().flatten();
        let prev = self.last_move.as_ref().and_then(|mv| {
            let (px, py) = mv.from;
            (!mv.warped && m.in_bounds(px, py))
                .then(|| m.region_at[m.index(px, py)])
                .flatten()
        });
        let mut region_rolled = false;
        if let Some(r) = region {
            let def = self
                .game
                .project
                .maps
                .get(&self.state.map)
                .and_then(|d| d.region.get(&r.to_string()))
                .cloned();
            if let Some(def) = def {
                let key = format!("region:{}:{}", self.state.map, r);
                if prev != Some(r) && !def.on_enter.is_empty() && !(def.once && self.used(&key)) {
                    if def.once {
                        self.mark_used(&key);
                    }
                    self.run_script(def.on_enter.clone());
                    if !matches!(self.mode, Mode::Explore) {
                        return;
                    }
                }
                if !def.encounters.is_empty() {
                    region_rolled = true;
                    if self.rng.chance(def.rate.unwrap_or(0.1) as f64) {
                        let pick = self.rng.range(def.encounters.len());
                        self.start_battle(&def.encounters[pick]);
                        return;
                    }
                }
            }
        }
        // 遇敵
        let m = self.map();
        let idx = m.index(x, y);
        if region_rolled {
            return;
        }
        if let Some(zi) = m.zone_at.get(idx).copied().flatten() {
            let zone = m.zones[zi].clone();
            if !zone.encounters.is_empty() && self.rng.chance(zone.rate) {
                let pick = self.rng.range(zone.encounters.len());
                self.start_battle(&zone.encounters[pick]);
            }
        }
    }

    fn interact(&mut self, x: i32, y: i32) {
        let insts: Vec<_> = self
            .instances_at(self.map(), x, y)
            .into_iter()
            .cloned()
            .collect();
        for inst in insts {
            match &inst.kind {
                InstanceKind::Vehicle(v) if self.state.riding.is_none() => {
                    let v = v.clone();
                    self.board(&inst, &v);
                    return;
                }
                InstanceKind::Npc(n) if !self.npc_hidden(n) => {
                    self.talk_to(n);
                    return;
                }
                InstanceKind::Chest(c) => {
                    if self.used(&inst.id) {
                        self.toast("寶箱是空的。");
                    } else {
                        self.mark_used(&inst.id);
                        self.add_item(&c.chest, c.count);
                        let mut msg = format!("獲得了【{}】", self.game.item_name(&c.chest));
                        if c.count > 1 {
                            msg.push_str(&format!("×{}", c.count));
                        }
                        if c.gold > 0 {
                            self.state.player.gold += c.gold;
                            msg.push_str(&format!("和 {} 金幣", c.gold));
                        }
                        msg.push('！');
                        self.toast(msg);
                        self.refresh_quests(true);
                    }
                    return;
                }
                InstanceKind::Shop(b) => {
                    self.mode = Mode::Shop(ShopView {
                        name: b.name.clone().unwrap_or_else(|| "商人".into()),
                        goods: b.shop.clone(),
                        buys: b.buys,
                        tab: ShopTab::Buy,
                        cursor: 0,
                        confirm: None,
                    });
                    return;
                }
                InstanceKind::Inn(b) => {
                    let text = format!(
                        "歡迎光臨！住一晚 {} 金幣，HP 和 MP 會全部恢復。要休息嗎？（你有 {} 金幣）",
                        b.inn, self.state.player.gold
                    );
                    self.mode = Mode::Message(MessageView {
                        speaker: Some(b.name.clone().unwrap_or_else(|| "旅館老闆".into())),
                        text,
                        choices: vec!["住一晚".into(), "不用了".into()],
                        cursor: 0,
                        on_yes: MessageAction::Inn { price: b.inn },
                        confirm: None,
                    });
                    return;
                }
                InstanceKind::Sign(b) => {
                    // 看過了：頭上的提示記號拿掉
                    self.mark_used(&inst.id);
                    self.mode = Mode::Message(MessageView {
                        speaker: None,
                        text: self.format(&b.sign),
                        choices: Vec::new(),
                        cursor: 0,
                        on_yes: MessageAction::None,
                        confirm: None,
                    });
                    return;
                }
                InstanceKind::SavePoint(b) => {
                    let text = if b.heal {
                        "藍色的水晶發出溫暖的光。要記錄冒險嗎？（HP 也會恢復）"
                    } else {
                        "藍色的水晶發出溫暖的光。要記錄冒險嗎？"
                    };
                    self.mode = Mode::Message(MessageView {
                        speaker: None,
                        text: text.into(),
                        choices: vec!["記錄冒險".into(), "離開".into()],
                        cursor: 0,
                        on_yes: MessageAction::Save { heal: b.heal },
                        confirm: None,
                    });
                    return;
                }
                InstanceKind::Gate(g) if !self.check(&g.open_when) => {
                    let t = g
                        .blocked_text
                        .clone()
                        .unwrap_or_else(|| "前面過不去。".into());
                    self.toast(t);
                    return;
                }
                InstanceKind::Script(s) if s.trigger == Trigger::Interact => {
                    if s.once && self.used(&inst.id) {
                        continue;
                    }
                    if s.once {
                        self.mark_used(&inst.id);
                    }
                    for st in s.script.iter().rev() {
                        self.queue.push_front(Action::Step(st.clone()));
                    }
                    return;
                }
                _ => {}
            }
        }
    }

    fn talk_to(&mut self, n: &NpcBlock) {
        // 會走動的 NPC 說話時轉身面對主角
        if n.movement.is_some() {
            let face = self.state.facing.opposite();
            self.state.instances.entry(n.npc.clone()).or_default().face = Some(face);
        }
        // talk 目標計數
        let quests: Vec<(String, Quest)> = self
            .game
            .project
            .quests
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        for (qid, q) in &quests {
            if self.quest_state(qid) == QuestState::Active
                && q.objectives
                    .iter()
                    .any(|o| o.talk.as_deref() == Some(&n.npc))
            {
                let p = self
                    .state
                    .quests
                    .get_mut(qid)
                    .expect("進行中的任務必有進度");
                *p.counters.entry(format!("talk:{}", n.npc)).or_insert(0) += 1;
            }
        }
        self.refresh_quests(true);
        for (qid, q) in &quests {
            if q.giver != n.npc {
                continue;
            }
            match self.quest_state(qid) {
                QuestState::NotStarted if self.check(&q.requires) => {
                    self.queue.push_back(Action::OfferQuest(qid.clone()));
                    return;
                }
                QuestState::Active => {
                    if let Some(d) = &q.in_progress {
                        self.queue.push_back(Action::Step(Step::Say {
                            dialogue: d.clone(),
                        }));
                    } else {
                        self.toast(format!("任務進行中：{}", q.name));
                    }
                    return;
                }
                QuestState::Ready => {
                    if let Some(d) = &q.turn_in {
                        self.queue.push_back(Action::Step(Step::Say {
                            dialogue: d.clone(),
                        }));
                    }
                    self.queue.push_back(Action::CompleteQuest(qid.clone()));
                    return;
                }
                QuestState::Done => {
                    if let Some(d) = &q.after {
                        self.queue.push_back(Action::Step(Step::Say {
                            dialogue: d.clone(),
                        }));
                        return;
                    }
                }
                _ => {}
            }
        }
        let pick = match &n.talk {
            None => None,
            Some(Talk::One(d)) => Some(d.clone()),
            Some(Talk::Cases(cases)) => cases
                .iter()
                .find(|c| self.check(&c.when))
                .map(|c| c.dialogue.clone()),
        };
        match pick {
            Some(d) => self
                .queue
                .push_back(Action::Step(Step::Say { dialogue: d })),
            None => {
                let name = n.name.clone().unwrap_or_else(|| n.npc.clone());
                self.toast(format!("{name}看著你。"));
            }
        }
    }

    // ───────────────────────── 指令執行 ─────────────────────────

    /// 執行一串指令（共用事件、測試與除錯用），跟 NPC 的腳本一樣排進佇列。
    pub fn run_script(&mut self, steps: Vec<Step>) {
        for st in steps {
            self.queue.push_back(Action::Step(st));
        }
        self.pump();
    }

    /// 在探索模式下依序執行佇列，直到遇到會停下來的指令（對話、戰鬥）。
    fn pump(&mut self) {
        // 保險：共用事件互相呼叫之類的無限迴圈，跑太多步就整個丟掉（驗證會先擋）
        let mut budget = 10_000u32;
        while matches!(self.mode, Mode::Explore) {
            let Some(a) = self.queue.pop_front() else {
                break;
            };
            budget -= 1;
            if budget == 0 {
                self.queue.clear();
                self.toast("指令太多，可能有無限迴圈，已停止。");
                break;
            }
            self.run_action(a);
        }
    }

    fn run_action(&mut self, a: Action) {
        match a {
            Action::Step(s) => self.run_step(s),
            Action::OfferQuest(qid) => {
                let Some(q) = self.game.project.quests.get(&qid).cloned() else {
                    return;
                };
                self.open_dialogue(
                    &q.offer,
                    vec![
                        ChoiceOption {
                            label: q.accept_label().to_string(),
                            action: ChoiceAction::AcceptQuest(qid.clone()),
                        },
                        ChoiceOption {
                            label: q.decline_label().to_string(),
                            action: ChoiceAction::DeclineQuest,
                        },
                    ],
                );
            }
            Action::CompleteQuest(qid) => self.complete_quest(&qid),
        }
    }

    /// 把目前地圖上條件成立、還沒播過的過場排進佇列；共用事件的 auto_when 成立也一起執行。
    fn queue_cutscenes(&mut self) {
        let Some(m) = self.game.project.maps.get(&self.state.map) else {
            return;
        };
        let list = m.cutscenes.clone();
        let map = self.state.map.clone();
        let mut steps = Vec::new();
        let autos: Vec<Vec<Step>> = self
            .game
            .project
            .config
            .common_events
            .values()
            .filter(|c| c.auto_when.as_ref().is_some_and(|w| self.check(w)))
            .map(|c| c.steps.clone())
            .collect();
        for a in autos {
            steps.extend(a);
        }
        for c in list {
            let key = format!("cutscene:{map}:{}", c.id);
            if c.once && self.used(&key) {
                continue;
            }
            if let Some(w) = &c.when {
                if !self.check(w) {
                    continue;
                }
            }
            if c.once {
                self.mark_used(&key);
            }
            steps.extend(c.steps);
        }
        for st in steps.into_iter().rev() {
            self.queue.push_front(Action::Step(st));
        }
    }

    /// 過場指令的對象在目前地圖上的實例（NPC）。
    fn actor_instance(&self, who: &str) -> Option<rpg_schema::Instance> {
        self.map()
            .instances
            .iter()
            .find(|i| i.id == who && matches!(i.kind, InstanceKind::Npc(_)))
            .cloned()
    }

    fn run_step(&mut self, s: Step) {
        match s {
            Step::Move { who, path } => {
                let dirs: Vec<Dir> = path.chars().filter_map(Dir::from_letter).collect();
                if who == "player" {
                    let mut pts = vec![(self.state.x, self.state.y)];
                    for d in dirs {
                        self.state.facing = Facing::from_dir(d);
                        let (dx, dy) = d.delta();
                        let (nx, ny) = (self.state.x + dx, self.state.y + dy);
                        // 主角走位會被牆擋住，免得卡進牆裡
                        if !self.passable(nx, ny) {
                            break;
                        }
                        self.state.x = nx;
                        self.state.y = ny;
                        pts.push((nx, ny));
                    }
                    if pts.len() > 1 {
                        self.cut_events.push(CutEvent::Move { who, path: pts });
                    }
                } else if let Some(inst) = self.actor_instance(&who) {
                    let (mut x, mut y) = self.inst_pos(&inst);
                    let mut pts = vec![(x, y)];
                    let mut face = None;
                    for d in dirs {
                        face = Some(Facing::from_dir(d));
                        let (dx, dy) = d.delta();
                        if !self.map().in_bounds(x + dx, y + dy) {
                            break;
                        }
                        x += dx;
                        y += dy;
                        pts.push((x, y));
                    }
                    let st = self.state.instances.entry(inst.id.clone()).or_default();
                    st.pos = Some((x, y));
                    if face.is_some() {
                        st.face = face;
                    }
                    if pts.len() > 1 {
                        self.cut_events.push(CutEvent::Move { who, path: pts });
                    }
                }
            }
            Step::Face { who, dir } => {
                let face = Facing::from_dir(dir);
                if who == "player" {
                    self.state.facing = face;
                } else if let Some(inst) = self.actor_instance(&who) {
                    self.state.instances.entry(inst.id).or_default().face = Some(face);
                } else {
                    return;
                }
                self.cut_events.push(CutEvent::Face { who, face });
            }
            Step::Camera { to, who } => {
                let to = match (to, who) {
                    (Some([x, y]), _) => Some((x, y)),
                    (None, Some(w)) if w != "player" => {
                        self.actor_instance(&w).map(|i| self.inst_pos(&i))
                    }
                    _ => None,
                };
                self.cut_events.push(CutEvent::Camera { to });
            }
            Step::Fade { to, seconds } => self.cut_events.push(CutEvent::Fade {
                dark: to == FadeTo::Out,
                seconds: seconds.unwrap_or(0.6).clamp(0.0, 10.0),
            }),
            Step::Wait { seconds } => self.cut_events.push(CutEvent::Wait {
                seconds: seconds.clamp(0.0, 10.0),
            }),
            Step::Shake { power, seconds } => self.cut_events.push(CutEvent::Shake {
                power: power.unwrap_or(4.0).clamp(0.0, 32.0),
                seconds: seconds.unwrap_or(0.5).clamp(0.0, 10.0),
            }),
            Step::Flash { color, seconds } => self.cut_events.push(CutEvent::Flash {
                color: color
                    .as_deref()
                    .and_then(rpg_schema::model::parse_flash)
                    .unwrap_or([1.0; 4]),
                seconds: seconds.unwrap_or(0.4).clamp(0.0, 10.0),
            }),
            Step::Tint { tint, seconds } => {
                self.state.tint = (tint != "map").then_some(tint);
                self.cut_events.push(CutEvent::Tint {
                    color: self.current_tint(),
                    seconds: seconds.unwrap_or(1.0).clamp(0.0, 10.0),
                });
            }
            Step::ShowPicture {
                id,
                image,
                text,
                x,
                y,
                scale,
                opacity,
                fit,
                seconds,
            } => {
                let pic = Picture {
                    image,
                    text,
                    x: x.unwrap_or(320.0),
                    y: y.unwrap_or(180.0),
                    scale: scale.unwrap_or(1.0).clamp(0.01, 16.0),
                    opacity: opacity.unwrap_or(1.0).clamp(0.0, 1.0),
                    fit,
                };
                self.state.pictures.insert(id.clone(), pic.clone());
                self.cut_events.push(CutEvent::Picture {
                    id,
                    to: Some(pic),
                    seconds: seconds.unwrap_or(0.4).clamp(0.0, 10.0),
                });
            }
            Step::MovePicture {
                id,
                x,
                y,
                scale,
                opacity,
                seconds,
            } => {
                if let Some(p) = self.state.pictures.get_mut(&id) {
                    p.x = x.unwrap_or(p.x);
                    p.y = y.unwrap_or(p.y);
                    p.scale = scale.map(|s| s.clamp(0.01, 16.0)).unwrap_or(p.scale);
                    p.opacity = opacity.map(|o| o.clamp(0.0, 1.0)).unwrap_or(p.opacity);
                    let to = Some(p.clone());
                    self.cut_events.push(CutEvent::Picture {
                        id,
                        to,
                        seconds: seconds.unwrap_or(0.6).clamp(0.0, 10.0),
                    });
                }
            }
            Step::HidePicture { id, seconds } => {
                let ids: Vec<String> = if id == "all" {
                    self.state.pictures.keys().cloned().collect()
                } else {
                    vec![id]
                };
                for id in ids {
                    if self.state.pictures.remove(&id).is_some() {
                        self.cut_events.push(CutEvent::Picture {
                            id,
                            to: None,
                            seconds: seconds.unwrap_or(0.4).clamp(0.0, 10.0),
                        });
                    }
                }
            }
            Step::Ending { lines } => {
                self.ending = Some(lines);
            }
            Step::Weather { weather } => {
                self.state.weather = Some((self.state.map.clone(), weather));
                self.cut_events.push(CutEvent::Weather {
                    weather: self.current_weather(),
                });
            }
            Step::Say { dialogue } => {
                let choices = self
                    .game
                    .project
                    .dialogues
                    .get(&dialogue)
                    .map(|d| {
                        d.choices
                            .iter()
                            .enumerate()
                            .filter(|(_, c)| self.check(&c.when))
                            .map(|(i, c)| ChoiceOption {
                                label: self.format(&c.label),
                                action: ChoiceAction::Normal(i),
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                self.open_dialogue(&dialogue, choices);
            }
            Step::Toast { text } => {
                let t = self.format(&text);
                self.toast(t);
            }
            Step::GiveItem { item, count } => {
                self.add_item(&item, count);
                self.refresh_quests(true);
            }
            Step::TakeItem { item, count } => {
                self.remove_item(&item, count);
                self.refresh_quests(true);
            }
            Step::GiveGold { amount } => self.state.player.gold += amount,
            Step::TakeGold { amount } => {
                self.state.player.gold = (self.state.player.gold - amount).max(0)
            }
            Step::SetFlag { flag, value } => {
                self.state.flags.insert(flag, value);
            }
            Step::SetVar { var, op, value } => {
                let now = self.var(&var);
                let v = match op {
                    VarOp::Set => value,
                    VarOp::Add => now.saturating_add(value),
                    VarOp::Sub => now.saturating_sub(value),
                };
                self.state.flags.insert(var, FlagValue::Int(v));
            }
            Step::InputName {
                who,
                max,
                suggestions,
            } => {
                let text = if who == "player" {
                    self.state.player.name.clone()
                } else {
                    match self.state.party.iter().find(|m| m.id == who) {
                        Some(m) => m.stats.name.clone(),
                        None => return,
                    }
                };
                let max = max.unwrap_or(8).clamp(1, 16) as usize;
                let n = suggestions.len();
                self.mode = Mode::NameInput(NameInput {
                    who,
                    text: text.chars().take(max).collect(),
                    max,
                    suggestions,
                    // 游標預設在「確定」：不想改名直接按確認
                    cursor: n + NAME_CHARS.chars().count() + 1,
                });
            }
            Step::InputNumber { var, digits } => {
                let n = digits.unwrap_or(4).clamp(1, 8) as usize;
                let cur = self.var(&var).clamp(0, 10i64.pow(n as u32) - 1);
                let digits = (0..n)
                    .rev()
                    .map(|i| ((cur / 10i64.pow(i as u32)) % 10) as u8)
                    .collect();
                self.mode = Mode::NumberInput(NumberInput {
                    var,
                    digits,
                    cursor: 0,
                });
            }
            Step::Timer {
                action,
                seconds,
                on_end,
            } => match action {
                rpg_schema::model::TimerAction::Stop => self.state.timer = None,
                rpg_schema::model::TimerAction::Start => {
                    let total = seconds.unwrap_or(60.0).max(0.1);
                    self.state.timer = Some(state::TimerState {
                        left: total,
                        total,
                        on_end,
                    });
                }
            },
            Step::Plugin { run: call, args } => {
                self.plugin_calls += 1;
                if self.plugin_calls > MAX_PLUGIN_CALLS {
                    if self.plugin_calls == MAX_PLUGIN_CALLS + 1 {
                        self.toast(format!("外掛 {call} 被呼叫太多次，先停下來"));
                    }
                    return;
                }
                let game = self.script_state();
                match self.game.plugins.run_command(&call, &game, &args) {
                    Ok(steps) => {
                        for st in steps.into_iter().rev() {
                            self.queue.push_front(Action::Step(st));
                        }
                    }
                    Err(e) => self.toast(format!("外掛錯誤：{e}")),
                }
            }
            Step::Call { event } => {
                if let Some(c) = self.game.project.config.common_events.get(&event) {
                    for st in c.steps.clone().into_iter().rev() {
                        self.queue.push_front(Action::Step(st));
                    }
                }
            }
            Step::Random {
                chance,
                then,
                otherwise,
            } => {
                let branch = if self.rng().chance(chance) {
                    then
                } else {
                    otherwise
                };
                for st in branch.into_iter().rev() {
                    self.queue.push_front(Action::Step(st));
                }
            }
            Step::Teleport { map, spawn } => self.teleport(&map, &spawn),
            Step::Battle { encounter } => self.start_battle(&encounter),
            Step::Heal => self.heal_party(),
            Step::JoinParty { member } => {
                self.join_party(&member);
            }
            Step::LeaveParty { member } => self.leave_party(&member),
            Step::Sound { name } => self.sound(name),
            Step::If {
                when,
                then,
                otherwise,
            } => {
                let branch = if self.check(&when) { then } else { otherwise };
                for st in branch.into_iter().rev() {
                    self.queue.push_front(Action::Step(st));
                }
            }
        }
    }

    fn open_dialogue(&mut self, id: &str, choices: Vec<ChoiceOption>) {
        if !self.game.project.dialogues.contains_key(id) {
            return;
        }
        self.mode = Mode::Dialogue(DialogueView {
            dialogue: id.to_string(),
            line: 0,
            choices,
            cursor: 0,
        });
    }

    fn dialogue_input(&mut self, input: Input) {
        let showing = self.dialogue_showing_choices();
        let Mode::Dialogue(v) = &mut self.mode else {
            return;
        };
        let n_lines = self
            .game
            .project
            .dialogues
            .get(&v.dialogue)
            .map(|d| d.lines.len())
            .unwrap_or(0);
        if showing {
            match input {
                Input::Up => v.cursor = (v.cursor + v.choices.len() - 1) % v.choices.len(),
                Input::Down => v.cursor = (v.cursor + 1) % v.choices.len(),
                Input::Confirm => {
                    let opt = v.choices[v.cursor].clone();
                    let did = v.dialogue.clone();
                    self.mode = Mode::Explore;
                    self.choose(&did, opt.action);
                }
                _ => {}
            }
            return;
        }
        if matches!(input, Input::Confirm | Input::Cancel) {
            if v.line + 1 < n_lines {
                v.line += 1;
            } else {
                self.mode = Mode::Explore;
            }
        }
    }

    fn choose(&mut self, dialogue: &str, action: ChoiceAction) {
        match action {
            ChoiceAction::Normal(i) => {
                let Some(c) = self
                    .game
                    .project
                    .dialogues
                    .get(dialogue)
                    .and_then(|d| d.choices.get(i))
                    .cloned()
                else {
                    return;
                };
                let mut actions: Vec<Action> = c.actions.into_iter().map(Action::Step).collect();
                if let Some(n) = c.next {
                    actions.push(Action::Step(Step::Say { dialogue: n }));
                }
                for a in actions.into_iter().rev() {
                    self.queue.push_front(a);
                }
            }
            ChoiceAction::AcceptQuest(qid) => {
                let Some(q) = self.game.project.quests.get(&qid).cloned() else {
                    return;
                };
                self.state.quests.insert(
                    qid.clone(),
                    QuestProgress {
                        state: QuestState::Active,
                        counters: BTreeMap::new(),
                    },
                );
                self.toast(format!("接下任務：{}", q.name));
                for st in q.on_accept.into_iter().rev() {
                    self.queue.push_front(Action::Step(st));
                }
                self.refresh_quests(true);
            }
            ChoiceAction::DeclineQuest => {}
        }
    }

    fn complete_quest(&mut self, qid: &str) {
        let Some(q) = self.game.project.quests.get(qid).cloned() else {
            return;
        };
        if self.quest_state(qid) != QuestState::Ready {
            return;
        }
        if q.take_items {
            for o in &q.objectives {
                if let Some(i) = &o.collect {
                    self.remove_item(i, o.count);
                }
            }
        }
        if let Some(p) = self.state.quests.get_mut(qid) {
            p.state = QuestState::Done;
        }
        let r = &q.rewards;
        let mut rewards = Vec::new();
        if r.exp > 0 {
            rewards.push(format!("經驗值 +{}", r.exp));
        }
        if r.gold > 0 {
            self.state.player.gold += r.gold;
            rewards.push(format!("金幣 +{}", r.gold));
        }
        for s in &r.items {
            self.add_item(&s.item, s.count);
            rewards.push(format!("【{}】×{}", self.game.item_name(&s.item), s.count));
        }
        self.celebration = Some(Celebration {
            quest: q.name.clone(),
            rewards,
        });
        self.sound("fanfare");
        if r.exp > 0 {
            for m in self.gain_exp(r.exp) {
                self.toast(m);
            }
        }
        for st in q.on_complete.into_iter().rev() {
            self.queue.push_front(Action::Step(st));
        }
    }

    /// 更新任務狀態：目標全部達成 → ready；collect 道具不足 → 回到 active。
    fn refresh_quests(&mut self, announce: bool) {
        let ids: Vec<String> = self.game.project.quests.keys().cloned().collect();
        for qid in ids {
            let q = self.game.project.quests[&qid].clone();
            let st = self.quest_state(&qid);
            if st != QuestState::Active && st != QuestState::Ready {
                continue;
            }
            let done = q.objectives.iter().all(|o| {
                let (c, n) = self.objective_progress(&qid, o);
                c >= n
            });
            let new = if done {
                QuestState::Ready
            } else {
                QuestState::Active
            };
            if new != st {
                if let Some(p) = self.state.quests.get_mut(&qid) {
                    p.state = new;
                }
                if new == QuestState::Ready && announce {
                    self.toast(format!("任務目標完成：{}（回去找委託人）", q.name));
                }
            }
        }
    }

    pub fn add_item(&mut self, id: &str, n: u32) {
        *self.state.inventory.entry(id.to_string()).or_insert(0) += n;
    }

    pub fn remove_item(&mut self, id: &str, n: u32) {
        let e = self.state.inventory.entry(id.to_string()).or_insert(0);
        *e = e.saturating_sub(n);
        if *e == 0 {
            self.state.inventory.remove(id);
            for i in 0..self.member_count() {
                for slot in EquipSlot::ALL {
                    if self.equipped(i, slot) == Some(id) {
                        self.set_equipped(i, slot, None);
                    }
                }
            }
        }
    }

    /// 這件裝備有幾位隊員穿著。
    fn equipped_count(&self, id: &str) -> u32 {
        self.wearers(id).len() as u32
    }

    fn teleport(&mut self, map: &str, spawn: &str) {
        let Some(m) = self.game.maps.get(map) else {
            return;
        };
        let Some(&(x, y)) = m.spawns.get(spawn).or_else(|| m.spawns.get("default")) else {
            return;
        };
        let from = (self.state.x, self.state.y);
        // 被傳送走：載具留在原地
        self.state.riding = None;
        self.state.map = map.to_string();
        self.state.x = x;
        self.state.y = y;
        self.last_move = Some(Move {
            from,
            to: (x, y),
            warped: true,
            seamless: false,
        });
        let name = self.map().name.clone();
        self.toast(name);
    }

    /// 主角增加經驗值，回傳升級訊息。
    pub fn gain_exp(&mut self, amount: i64) -> Vec<String> {
        self.gain_exp_of(0, amount)
    }

    /// 第 i 位隊員增加經驗值，回傳升級與學會技能的訊息。
    pub fn gain_exp_of(&mut self, i: usize, amount: i64) -> Vec<String> {
        let mut msgs = Vec::new();
        self.member_mut(i).exp += amount;
        let g = self.growth_for(self.class_id(i).as_ref());
        loop {
            let need = g.exp_per_level.max(1) * self.member(i).level as i64;
            if self.member(i).exp < need {
                break;
            }
            let p = self.member_mut(i);
            p.exp -= need;
            p.level += 1;
            p.max_hp += g.hp;
            p.attack += g.attack;
            p.defense += g.defense;
            if p.max_mp > 0 {
                p.max_mp += g.mp;
            }
            p.hp = p.max_hp;
            p.mp = p.max_mp;
            let (name, level) = (p.name.clone(), p.level);
            msgs.push(format!("{name}升到了 {level} 級！"));
            let learned: Vec<String> = self
                .learn_table(i)
                .iter()
                .filter(|l| l.level == level)
                .filter_map(|l| self.game.project.skills.get(&l.skill))
                .map(|s| s.name.clone())
                .collect();
            for sk in learned {
                msgs.push(format!("{name}學會了【{sk}】！"));
            }
        }
        msgs
    }

    // ───────────────────────── 訊息框 ─────────────────────────

    fn message_input(&mut self, input: Input) {
        let Mode::Message(m) = &mut self.mode else {
            return;
        };
        if let Some(c) = &mut m.confirm {
            if let Some(yes) = Self::confirm_input(c, input) {
                let action = m.on_yes.clone();
                self.mode = Mode::Explore;
                if yes {
                    self.message_yes(action);
                }
            }
            return;
        }
        let n = m.choices.len();
        match input {
            Input::Up | Input::Left if n > 0 => m.cursor = (m.cursor + n - 1) % n,
            Input::Down | Input::Right if n > 0 => m.cursor = (m.cursor + 1) % n,
            Input::Cancel => self.mode = Mode::Explore,
            Input::Confirm => {
                let yes = n > 0 && m.cursor == 0;
                let action = m.on_yes.clone();
                if !yes {
                    self.mode = Mode::Explore;
                    return;
                }
                // 花錢、存檔再確認一次；錢不夠直接提示
                let text = match &action {
                    MessageAction::Inn { price } if self.state.player.gold < *price => {
                        self.mode = Mode::Explore;
                        self.toast("金幣不夠。");
                        self.sound("error");
                        return;
                    }
                    MessageAction::Inn { price } => Some(self.t2(
                        "要用 {} 金幣住一晚嗎？（你有 {} 金幣）",
                        &price.to_string(),
                        &self.state.player.gold.to_string(),
                    )),
                    MessageAction::Save { .. } => {
                        Some("確定要記錄冒險嗎？之前的紀錄會被取代。".to_string())
                    }
                    MessageAction::None => None,
                };
                match text {
                    Some(t) => {
                        if let Mode::Message(m) = &mut self.mode {
                            m.confirm = Some(ConfirmBox::new(t));
                        }
                    }
                    None => {
                        self.mode = Mode::Explore;
                        self.message_yes(action);
                    }
                }
            }
            _ => {}
        }
    }

    fn message_yes(&mut self, action: MessageAction) {
        match action {
            MessageAction::None => {}
            MessageAction::Inn { price } => {
                if self.state.player.gold < price {
                    self.toast("金幣不夠。");
                    self.sound("error");
                    return;
                }
                self.state.player.gold -= price;
                self.heal_party();
                self.toast("好好睡了一覺，HP 和 MP 全部恢復了！");
            }
            MessageAction::Save { heal } => {
                if heal {
                    self.heal_party();
                }
                self.save_requested = true;
            }
        }
    }

    // ───────────────────────── 商店 ─────────────────────────

    /// 道具的售價（買價）。
    pub fn price_of(&self, id: &str) -> i64 {
        self.game.project.items.get(id).map_or(0, |i| i.price)
    }

    /// 賣給商店的價格：買價的一半。
    pub fn sell_price_of(&self, id: &str) -> i64 {
        self.price_of(id) / 2
    }

    /// 商店目前分頁的清單：(道具 ID, 名稱, 價格, 持有數)。
    pub fn shop_list(&self) -> Vec<(String, String, i64, u32)> {
        let Mode::Shop(v) = &self.mode else {
            return Vec::new();
        };
        match v.tab {
            ShopTab::Buy => v
                .goods
                .iter()
                .map(|id| {
                    (
                        id.clone(),
                        self.game.item_name(id).to_string(),
                        self.price_of(id),
                        self.item_count(id),
                    )
                })
                .collect(),
            ShopTab::Sell => self
                .state
                .inventory
                .iter()
                .filter(|(id, n)| **n > 0 && self.sell_price_of(id) > 0)
                .map(|(id, n)| {
                    (
                        id.clone(),
                        self.game.item_name(id).to_string(),
                        self.sell_price_of(id),
                        *n,
                    )
                })
                .collect(),
        }
    }

    /// 確認框的按鍵：回傳 Some(true) 選了「是」、Some(false) 關掉、None 還在選。
    fn confirm_input(c: &mut ConfirmBox, input: Input) -> Option<bool> {
        match input {
            Input::Up | Input::Down | Input::Left | Input::Right => {
                c.cursor = 1 - c.cursor;
                None
            }
            Input::Confirm => Some(c.cursor == 0),
            Input::Cancel => Some(false),
        }
    }

    fn shop_input(&mut self, input: Input) {
        let list = self.shop_list();
        let Mode::Shop(v) = &mut self.mode else {
            return;
        };
        if let Some(c) = &mut v.confirm {
            if let Some(yes) = Self::confirm_input(c, input) {
                v.confirm = None;
                if yes {
                    self.shop_commit(&list);
                }
            }
            return;
        }
        let n = list.len();
        match input {
            Input::Cancel => self.mode = Mode::Explore,
            Input::Up if n > 0 => v.cursor = (v.cursor + n - 1) % n,
            Input::Down if n > 0 => v.cursor = (v.cursor + 1) % n,
            Input::Left | Input::Right if v.buys => {
                v.tab = match v.tab {
                    ShopTab::Buy => ShopTab::Sell,
                    ShopTab::Sell => ShopTab::Buy,
                };
                v.cursor = 0;
            }
            Input::Confirm => {
                let tab = v.tab;
                let Some((id, name, price, owned)) = list.get(v.cursor).cloned() else {
                    return;
                };
                // 買不起、裝備中不能賣：直接提示，不用確認
                let text = match tab {
                    ShopTab::Buy => {
                        if self.state.player.gold < price {
                            self.toast("金幣不夠。");
                            self.sound("error");
                            return;
                        }
                        format!("要用 {price} 金幣買【{name}】嗎？（持有 {owned}）")
                    }
                    ShopTab::Sell => {
                        if self.equipped_count(&id) >= self.item_count(&id) {
                            self.toast("裝備中的東西不能賣。");
                            return;
                        }
                        format!("要以 {price} 金幣賣掉【{name}】嗎？（持有 {owned}）")
                    }
                };
                if let Mode::Shop(v) = &mut self.mode {
                    v.confirm = Some(ConfirmBox::new(text));
                }
            }
            _ => {}
        }
    }

    /// 填兩個空位的訊息（原文，顯示時再翻譯）。
    fn t2(&self, template: &str, a: &str, b: &str) -> String {
        template.replacen("{}", a, 1).replacen("{}", b, 1)
    }

    /// 確認後真的買或賣目前游標上的東西。
    fn shop_commit(&mut self, list: &[(String, String, i64, u32)]) {
        let Mode::Shop(v) = &self.mode else {
            return;
        };
        let tab = v.tab;
        let Some((id, name, price, _)) = list.get(v.cursor).cloned() else {
            return;
        };
        match tab {
            ShopTab::Buy => {
                if self.state.player.gold < price {
                    self.toast("金幣不夠。");
                    self.sound("error");
                    return;
                }
                self.state.player.gold -= price;
                self.add_item(&id, 1);
                // 連續買賣時只留最新的數量，舊訊息不要疊滿畫面
                self.toasts.clear();
                let owned = self.item_count(&id);
                self.toast(format!("買了【{name}】。（持有 {owned}）"));
                self.refresh_quests(true);
            }
            ShopTab::Sell => {
                if self.equipped_count(&id) >= self.item_count(&id) {
                    self.toast("裝備中的東西不能賣。");
                    return;
                }
                self.remove_item(&id, 1);
                self.state.player.gold += price;
                self.toasts.clear();
                let owned = self.item_count(&id);
                self.toast(format!(
                    "賣掉了【{name}】，得到 {price} 金幣。（持有 {owned}）"
                ));
                let len = self.shop_list().len();
                if let Mode::Shop(v) = &mut self.mode {
                    if v.cursor >= len {
                        v.cursor = len.saturating_sub(1);
                    }
                }
            }
        }
    }

    // ───────────────────────── 選單 ─────────────────────────

    fn menu_input(&mut self, input: Input) {
        let list = self.inventory_list();
        let count = self.member_count();
        let Mode::Menu(m) = &mut self.mode else {
            return;
        };
        if let Some(c) = &mut m.confirm {
            if let Some(yes) = Self::confirm_input(c, input) {
                m.confirm = None;
                if yes {
                    self.menu_commit(&list);
                }
            }
            return;
        }
        match input {
            Input::Cancel => self.mode = Mode::Explore,
            Input::Left => m.member = (m.member + count - 1) % count,
            Input::Right => m.member = (m.member + 1) % count,
            Input::Up if !list.is_empty() => m.cursor = (m.cursor + list.len() - 1) % list.len(),
            Input::Down if !list.is_empty() => m.cursor = (m.cursor + 1) % list.len(),
            Input::Confirm => {
                let Some((id, _, _, _)) = list.get(m.cursor) else {
                    return;
                };
                let who = m.member;
                let id = id.clone();
                let Some(item) = self.game.project.items.get(&id) else {
                    return;
                };
                let member = self.member(who).name.clone();
                let text = match item.kind {
                    ItemKind::Weapon | ItemKind::Armor => {
                        let wearing = self.is_equipped_by(who, &id);
                        // 換裝前後的能力差（issue #55）
                        let (a0, d0) = (self.attack_of(who), self.defense_of(who));
                        let (a1, d1) = self.stats_with(who, item);
                        let diff = format!("（攻擊 {a0} → {a1}、防禦 {d0} → {d1}）");
                        if self.worn_by_others(who, item).is_some()
                            || (!wearing && !self.can_equip(who, item))
                        {
                            None
                        } else if wearing {
                            Some(
                                self.t2("要讓{}卸下【{}】嗎？", &member, &item.name)
                                    + diff.as_str(),
                            )
                        } else {
                            Some(
                                self.t2("要讓{}裝備【{}】嗎？", &member, &item.name)
                                    + diff.as_str(),
                            )
                        }
                    }
                    ItemKind::Consumable => {
                        Some(self.t2("要對{}使用【{}】嗎？", &member, &item.name))
                    }
                    // 其他（重要道具）用不到，直接顯示原因
                    _ => None,
                };
                match text {
                    Some(t) => {
                        if let Mode::Menu(m) = &mut self.mode {
                            m.confirm = Some(ConfirmBox::new(t));
                        }
                    }
                    None => self.menu_commit(&list),
                }
            }
            _ => {}
        }
    }

    /// 確認後真的使用或裝備目前游標上的道具。
    fn menu_commit(&mut self, list: &[(String, String, u32, bool)]) {
        let Mode::Menu(m) = &self.mode else {
            return;
        };
        let Some((id, _, _, _)) = list.get(m.cursor) else {
            return;
        };
        let (id, who) = (id.clone(), m.member);
        if let Some(msg) = self.use_item_on(&id, false, Some(who)) {
            self.toast(msg);
        }
        let len = self.inventory_list().len();
        if let Mode::Menu(m) = &mut self.mode {
            if m.cursor >= len {
                m.cursor = len.saturating_sub(1);
            }
        }
    }

    /// 使用或裝備道具，回傳訊息。in_battle 時不能換裝備。
    /// 回復道具用在 HP（或 MP）比例最低的隊員，裝備給主角。
    pub fn use_item(&mut self, id: &str, in_battle: bool) -> Option<String> {
        if let Some(t) = &mut self.trace {
            t.push(format!("use:{id}:{in_battle}"));
        }
        self.use_item_on(id, in_battle, None)
    }

    /// 同 [`Engine::use_item`]，target 指定用在哪位隊員（None 就自動選）。
    pub fn use_item_on(
        &mut self,
        id: &str,
        in_battle: bool,
        target: Option<usize>,
    ) -> Option<String> {
        let item = self.game.project.items.get(id)?.clone();
        if self.item_count(id) == 0 {
            return None;
        }
        match item.kind {
            ItemKind::Consumable => {
                let curable = |m: &PlayerState| {
                    m.hp > 0 && m.status.iter().any(|a| item.cures.contains(&a.kind))
                };
                let t = target
                    .filter(|&t| t < self.member_count())
                    .unwrap_or_else(|| {
                        // 只解狀態的道具給身上有那個狀態的隊員
                        let sick = (0..self.member_count()).find(|&i| curable(self.member(i)));
                        match sick {
                            Some(i) if item.heal == 0 && item.mp == 0 => i,
                            _ if item.heal == 0 && item.mp > 0 => self.lowest_mp_member(),
                            _ => self.weakest_member(),
                        }
                    });
                let p = self.member(t);
                let hp_full = item.heal == 0 || p.hp >= p.max_hp;
                let mp_full = item.mp == 0 || p.mp >= p.max_mp;
                let cure = curable(p);
                if p.hp == 0 && in_battle {
                    return Some(format!("{}倒下了，用不了。", p.name));
                }
                if hp_full && mp_full && !cure {
                    return Some(if item.heal > 0 {
                        format!("{}的 HP 已經是滿的。", p.name)
                    } else if item.mp > 0 {
                        format!("{}的 MP 已經是滿的。", p.name)
                    } else {
                        format!("{}沒有需要治療的狀態。", p.name)
                    });
                }
                let p = self.member_mut(t);
                let (hp0, mp0) = (p.hp, p.mp);
                p.hp = (p.hp + item.heal).min(p.max_hp);
                p.mp = (p.mp + item.mp).min(p.max_mp);
                let mut cured = Vec::new();
                p.status.retain(|a| {
                    let gone = item.cures.contains(&a.kind);
                    if gone {
                        cured.push(a.kind.name());
                    }
                    !gone
                });
                let (dh, dm, name) = (p.hp - hp0, p.mp - mp0, p.name.clone());
                self.remove_item(id, 1);
                self.refresh_quests(true);
                let mut parts = Vec::new();
                if dh > 0 {
                    parts.push(format!("{dh} HP"));
                }
                if dm > 0 {
                    parts.push(format!("{dm} MP"));
                }
                let (parts, cured) = (parts.join("、"), cured.join("、"));
                Some(match (parts.is_empty(), cured.is_empty()) {
                    (false, true) => format!("{name}使用了{}，回復 {parts}。", item.name),
                    (true, false) => format!("{name}使用了{}，{cured}解除了。", item.name),
                    (false, false) => {
                        format!("{name}使用了{}，回復 {parts}，{cured}解除了。", item.name)
                    }
                    (true, true) => format!("{name}使用了{}。", item.name),
                })
            }
            ItemKind::Weapon | ItemKind::Armor if !in_battle => {
                let t = target.filter(|&t| t < self.member_count()).unwrap_or(0);
                let slot = item.equip_slot().unwrap_or(EquipSlot::Body);
                let wearing = self.equipped(t, slot) == Some(id);
                let name = self.member(t).name.clone();
                // 先說在誰身上，再說職業限制：只說「不能裝備」會看不出道具正在被使用
                if let Some(msg) = self.worn_by_others(t, &item) {
                    return Some(msg);
                }
                if !wearing && !self.can_equip(t, &item) {
                    return Some(format!("{name}不能裝備{}。", item.name));
                }
                if wearing {
                    self.set_equipped(t, slot, None);
                    Some(format!("{name}卸下了{}。", item.name))
                } else {
                    self.set_equipped(t, slot, Some(id.to_string()));
                    Some(format!("{name}裝備了{}！", item.name))
                }
            }
            ItemKind::Weapon | ItemKind::Armor => Some("戰鬥中不能換裝備。".into()),
            _ => Some(format!("{}現在用不到。", item.name)),
        }
    }

    /// MP 比例最低、會用 MP 的隊員（回復 MP 道具的對象）。
    fn lowest_mp_member(&self) -> usize {
        (0..self.member_count())
            .filter(|&i| self.member(i).max_mp > 0)
            .min_by_key(|&i| {
                let m = self.member(i);
                (m.mp * 1000) / m.max_mp.max(1)
            })
            .unwrap_or(0)
    }

    // ───────────────────────── 戰鬥（細節在 battle.rs） ─────────────────────────

    /// 名字輸入：方向鍵在字母表上移動，確認選字；取消等於刪一個字，沒字可刪就用目前的名字結束。
    fn name_input(&mut self, input: Input) {
        let Mode::NameInput(mut v) = std::mem::replace(&mut self.mode, Mode::Explore) else {
            return;
        };
        let keys = v.keys();
        let n = keys.len();
        let ns = v.suggestions.len();
        match input {
            Input::Left => v.cursor = (v.cursor + n - 1) % n,
            Input::Right => v.cursor = (v.cursor + 1) % n,
            Input::Up | Input::Down => {
                // 建議名字一列；字母表每列 NAME_COLS 個；最後一列是刪除、確定
                let row_of = |i: usize| -> isize {
                    if i < ns {
                        -1
                    } else {
                        ((i - ns) / NAME_COLS) as isize
                    }
                };
                let cur_row = row_of(v.cursor);
                let col = if v.cursor < ns {
                    0
                } else {
                    (v.cursor - ns) % NAME_COLS
                };
                let rows = (n - ns).div_ceil(NAME_COLS) as isize;
                let mut r = cur_row + if input == Input::Up { -1 } else { 1 };
                let first = if ns > 0 { -1 } else { 0 };
                if r < first {
                    r = rows - 1;
                } else if r >= rows {
                    r = first;
                }
                v.cursor = if r == -1 {
                    0
                } else {
                    (ns + r as usize * NAME_COLS + col).min(n - 1)
                };
            }
            Input::Confirm => match &keys[v.cursor] {
                NameKey::Suggest(s) => v.text = s.chars().take(v.max).collect(),
                NameKey::Char(c) => {
                    if v.text.chars().count() < v.max {
                        v.text.push(*c);
                    }
                }
                NameKey::Delete => {
                    v.text.pop();
                }
                NameKey::Done => return self.finish_name(v),
            },
            Input::Cancel => {
                if v.text.pop().is_none() {
                    return self.finish_name(v);
                }
            }
        }
        self.mode = Mode::NameInput(v);
    }

    /// 播放器用：鍵盤直接打字（只收字母與數字以外的可見字元也行）。
    pub fn name_input_type(&mut self, c: char) {
        if let Mode::NameInput(v) = &mut self.mode {
            if !c.is_control() && v.text.chars().count() < v.max {
                v.text.push(c);
            }
        }
    }

    /// 播放器用：退格刪字。
    pub fn name_input_backspace(&mut self) {
        if let Mode::NameInput(v) = &mut self.mode {
            v.text.pop();
        }
    }

    fn finish_name(&mut self, v: NameInput) {
        let name = v.text.trim().to_string();
        if !name.is_empty() {
            if v.who == "player" {
                self.state.player.name = name;
            } else if let Some(m) = self.state.party.iter_mut().find(|m| m.id == v.who) {
                m.stats.name = name;
            }
        }
        self.mode = Mode::Explore;
    }

    /// 數字輸入：上下改數字、左右換位，確認存進變數；取消不改變數直接結束。
    fn number_input(&mut self, input: Input) {
        let Mode::NumberInput(mut v) = std::mem::replace(&mut self.mode, Mode::Explore) else {
            return;
        };
        let n = v.digits.len();
        match input {
            Input::Left => v.cursor = (v.cursor + n - 1) % n,
            Input::Right => v.cursor = (v.cursor + 1) % n,
            Input::Up => v.digits[v.cursor] = (v.digits[v.cursor] + 1) % 10,
            Input::Down => v.digits[v.cursor] = (v.digits[v.cursor] + 9) % 10,
            Input::Confirm => {
                let val = v.value();
                self.state.flags.insert(v.var, FlagValue::Int(val));
                return;
            }
            Input::Cancel => return,
        }
        self.mode = Mode::NumberInput(v);
    }

    /// 用遇敵組合 ID 開戰（測試與指令 battle 用）。
    pub fn start_battle(&mut self, encounter: &str) {
        let Some(enc) = self.game.project.encounters.get(encounter).cloned() else {
            return;
        };
        let foes: Vec<_> = enc
            .enemies
            .iter()
            .filter_map(|e| self.game.project.enemies.get(e))
            .cloned()
            .collect();
        if foes.is_empty() {
            return;
        }
        let mut b = Battle::new(encounter, &enc, &foes);
        if enc.tactics {
            b = b.with_grid(&enc, self.member_count(), &foes);
        } else {
            let mode = enc.battle_mode.or(self.game.project.config.battle_mode);
            b.time = mode == Some(rpg_schema::model::BattleMode::Time);
        }
        battle::plan_intent(self, &mut b);
        self.mode = Mode::Battle(Box::new(b));
    }

    fn battle_input(&mut self, input: Input) {
        let Mode::Battle(b) = std::mem::replace(&mut self.mode, Mode::Explore) else {
            return;
        };
        let mut b = *b;
        let outcome = battle::handle_input(self, &mut b, input);
        match outcome {
            battle::Outcome::Continue => self.mode = Mode::Battle(Box::new(b)),
            battle::Outcome::Won => self.finish_win(&b),
            battle::Outcome::Lost => self.finish_loss(),
            battle::Outcome::Escaped => {
                self.revive_downed();
                self.mode = Mode::Explore;
            }
        }
    }

    fn finish_win(&mut self, b: &Battle) {
        self.state.battles_won += 1;
        let ids: Vec<String> = self.state.quests.keys().cloned().collect();
        for qid in ids {
            let Some(q) = self.game.project.quests.get(&qid) else {
                continue;
            };
            let p = self.state.quests.get_mut(&qid).expect("剛取出的鍵必存在");
            if p.state != QuestState::Active {
                continue;
            }
            // 一場打倒幾隻就算幾隻
            for f in &b.enemies {
                if q.objectives
                    .iter()
                    .any(|o| o.defeat.as_deref() == Some(&f.id))
                {
                    *p.counters.entry(f.id.clone()).or_insert(0) += 1;
                }
            }
        }
        self.revive_downed();
        self.refresh_quests(true);
        for st in b.on_win.iter().rev() {
            self.queue.push_front(Action::Step(st.clone()));
        }
        self.mode = Mode::Explore;
    }

    /// 倒下的隊員戰後（打贏或逃走）以 1 HP 爬起來；狀態異常也一起解除。
    fn revive_downed(&mut self) {
        for i in 0..self.member_count() {
            let m = self.member_mut(i);
            m.hp = m.hp.max(1);
            m.status.clear();
        }
    }

    fn finish_loss(&mut self) {
        self.queue.clear();
        if self.game.project.config.on_defeat == rpg_schema::model::DefeatRule::GameOver {
            self.game_over = true;
            self.mode = Mode::Explore;
            return;
        }
        self.rescue();
    }

    /// 全滅後救回起點：HP 補滿、清掉異常狀態、金錢減半。
    /// 試玩與亂按測試遇到遊戲結束也用這個繼續。
    pub fn rescue(&mut self) {
        let start = self.game.project.config.start.clone();
        self.game_over = false;
        self.queue.clear();
        self.teleport(&start.map, &start.spawn);
        for i in 0..self.member_count() {
            self.member_mut(i).status.clear();
        }
        self.heal_party();
        self.state.player.gold /= 2;
        self.toast("你被救回了村子，金錢少了一半……");
        self.mode = Mode::Explore;
    }

    pub(crate) fn rng(&mut self) -> &mut Rng {
        &mut self.rng
    }

    // ───────────────────────── 輔助：尋路（測試與自動走路用） ─────────────────────────

    /// 找一條走到 (tx, ty) 的路，回傳方向輸入。只考慮目前可通行的格子。
    pub fn path_to(&self, tx: i32, ty: i32) -> Option<Vec<Input>> {
        let m = self.map();
        let start = (self.state.x, self.state.y);
        if start == (tx, ty) {
            return Some(Vec::new());
        }
        let mut prev: BTreeMap<(i32, i32), ((i32, i32), Input)> = BTreeMap::new();
        let mut q = VecDeque::from([start]);
        let dirs = [
            (Input::Up, 0, -1),
            (Input::Down, 0, 1),
            (Input::Left, -1, 0),
            (Input::Right, 1, 0),
        ];
        while let Some(cur) = q.pop_front() {
            for (inp, dx, dy) in dirs {
                let nx = (cur.0 + dx, cur.1 + dy);
                if !m.in_bounds(nx.0, nx.1) || prev.contains_key(&nx) || nx == start {
                    continue;
                }
                if !self.passable(nx.0, nx.1) || !self.ladder_ok(cur, nx) {
                    continue;
                }
                // 坐船時下了船就不能再回到水上
                if self.state.riding.is_some()
                    && self.cell_walkable_static(cur.0, cur.1)
                    && !self.cell_walkable_static(nx.0, nx.1)
                    && cur != start
                {
                    continue;
                }
                prev.insert(nx, (cur, inp));
                if nx == (tx, ty) {
                    let mut path = Vec::new();
                    let mut c = nx;
                    while c != start {
                        let (p, i) = prev[&c];
                        path.push(i);
                        c = p;
                    }
                    path.reverse();
                    return Some(path);
                }
                q.push_back(nx);
            }
        }
        None
    }
}
