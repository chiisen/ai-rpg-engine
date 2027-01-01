//! AI 寫入層的資料結構。所有型別都可以用 schemars 產生 JSON Schema。

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

fn default_spawn() -> String {
    "default".to_string()
}
fn default_one() -> u32 {
    1
}
fn default_true() -> bool {
    true
}
fn is_true(v: &bool) -> bool {
    *v
}
fn is_false(v: &bool) -> bool {
    !*v
}
fn is_zero_i64(v: &i64) -> bool {
    *v == 0
}
fn is_one(v: &u32) -> bool {
    *v == 1
}
fn is_default_spawn(v: &String) -> bool {
    v == "default"
}

// ───────────────────────── 專案設定 ─────────────────────────

/// project.json：標題、起點、玩家初始狀態。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ProjectConfig {
    /// 遊戲標題。
    pub title: String,
    /// 新遊戲的起點。
    pub start: StartPoint,
    /// 玩家初始狀態。
    #[serde(default)]
    pub player: PlayerInit,
    /// 升級成長曲線。
    #[serde(default)]
    pub growth: Growth,
    /// 自訂圖塊。鍵是圖塊名稱。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tiles: BTreeMap<String, TileDef>,
    /// 用參數產生的角色圖。鍵是圖片名稱（例如 npc_hermit），NPC、玩家的 sprite 寫這個名稱就會用產生的圖，
    /// 並自動有 _up、_down、_left、_right 四個方向。專案 assets 裡有同名 PNG 時以 PNG 為準。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub characters: BTreeMap<String, CharacterSpec>,
    /// 用參數產生的怪物圖（issue #67）：鍵是圖片名稱（怪物的 sprite 寫這個），
    /// shape：slime、bat、skeleton、ghost、plant、eye，加 color（與 color2）。專案有同名 PNG 時以 PNG 為準。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub monsters: BTreeMap<String, crate::spritegen::MonsterSpec>,
    /// 用參數產生的圖塊圖（issue #67）：鍵是圖片名稱，pattern：floor、wall、roof、grass、water、wood、sand，
    /// 加 color（與 color2）。在 tiles 宣告同名圖塊（例如 {"blue_floor": {}}）就能放進地圖。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tile_gen: BTreeMap<String, crate::spritegen::TileGenSpec>,
    /// 用參數產生的音效。鍵是音效名稱；用內建事件名稱（cursor、confirm、chest、door、encounter、hit、hurt、
    /// victory、defeat、level_up、buy、heal、save、quest、error）就會取代內建音效，其他名稱給 sound 指令用。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sounds: BTreeMap<String, crate::synth::SoundSpec>,
    /// 用參數產生的背景音樂。鍵是曲名（地圖的 music 欄位寫這個名稱；戰鬥用 battle）。
    /// 沒寫參數的曲名也會播放，依名稱自動決定風格。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub music: BTreeMap<String, crate::synth::MusicSpec>,
    /// 遊戲一開始用的語言（例如 en）。沒寫就用原文（繁體中文）。玩家在標題畫面切換過會記住自己的選擇。
    /// 翻譯放在 locales/{語言}.json：{"原文": "譯文"}，原文可以含 {player} 之類的空位。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// 換地圖時自動存檔（issue #57）；不寫就是開著，false 關掉。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub autosave: Option<bool>,
    /// 標題畫面（issue #58）：背景圖、副標題、標題字色。標題音樂寫在 music 的 title。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_screen: Option<TitleScreen>,
    /// 全滅時（issue #58）：rescue（預設，救回起點、金錢減半）或 game_over（遊戲結束畫面，可讀檔或回標題）。
    #[serde(default, skip_serializing_if = "DefeatRule::is_rescue")]
    pub on_defeat: DefeatRule,
    /// 自訂技能特效（issue #66）：名稱 → 粒子參數，技能的 effect 寫這個名稱。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub effects: BTreeMap<String, crate::effects::EffectSpec>,
    /// 製作人員名單（結局捲動、匯出時寫進素材作者檔）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub credits: Vec<String>,
    /// 一格幾像素：16（預設）、32 或 48。設成 32 或 48 時，內建圖塊與角色換成 32×32 的版本
    /// （LPC Revised，OGA-BY 3.0）；專案自己的圖照原尺寸畫，比一格大的圖底部對齊格子、往上長。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tile_size: Option<u32>,
    /// 可以加入隊伍的夥伴。鍵是夥伴 ID（join_party 指令用）。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub companions: BTreeMap<String, Companion>,
    /// 介面外觀（v0.8.8，issue #41）：顏色、字級、對話框與狀態框的位置。
    #[serde(default, skip_serializing_if = "UiConfig::is_default")]
    pub ui: UiConfig,
    /// 戰鬥畫面視角（v0.10.0，issue #52）：front（預設）或 side。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub battle_view: Option<BattleView>,
    /// 戰鬥方式（v0.10.0，issue #53）：turn（預設，隊伍選完換怪物）或 time（依速度輪流行動）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub battle_mode: Option<BattleMode>,
    /// 職業（v0.10.0，issue #55）：鍵是職業 ID。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub classes: BTreeMap<String, ClassDef>,
    /// 共用事件（v0.10.0，issue #46）：可重複呼叫的指令組，用 {"cmd": "call", "event": ID} 執行。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub common_events: BTreeMap<String, CommonEvent>,
}

/// 共用事件：一組指令。auto_when 有寫時，每次進入地圖（包含開新遊戲、讀檔後）條件成立就自動執行。
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CommonEvent {
    pub steps: Vec<Step>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_when: Option<Condition>,
}

/// 介面外觀設定。都可省略，沒寫就用預設。
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct UiConfig {
    /// 顏色，格式 "#RRGGBB" 或 "#RRGGBBAA"。
    #[serde(default, skip_serializing_if = "UiColors::is_default")]
    pub colors: UiColors,
    /// 全部文字的放大倍率，0.8～1.3，預設 1。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_scale: Option<f32>,
    #[serde(default, skip_serializing_if = "DialogueUi::is_default")]
    pub dialogue: DialogueUi,
    #[serde(default, skip_serializing_if = "HudUi::is_default")]
    pub hud: HudUi,
}

impl UiConfig {
    pub fn is_default(&self) -> bool {
        *self == UiConfig::default()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct UiColors {
    /// 一般文字。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// 次要文字（說明、提示）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dim: Option<String>,
    /// 強調色（說話者名字、金錢、游標選到的項目）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent: Option<String>,
    /// HP 條。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hp: Option<String>,
    /// MP 文字。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mp: Option<String>,
    /// 怪物 HP 條。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enemy_hp: Option<String>,
    /// 經驗條。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exp: Option<String>,
    /// 面板（對話框、選單、狀態框）的底色。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panel: Option<String>,
}

impl UiColors {
    pub fn is_default(&self) -> bool {
        *self == UiColors::default()
    }

    /// 每個顏色欄位的名稱與值。
    pub fn entries(&self) -> [(&'static str, Option<&str>); 8] {
        [
            ("text", self.text.as_deref()),
            ("dim", self.dim.as_deref()),
            ("accent", self.accent.as_deref()),
            ("hp", self.hp.as_deref()),
            ("mp", self.mp.as_deref()),
            ("enemy_hp", self.enemy_hp.as_deref()),
            ("exp", self.exp.as_deref()),
            ("panel", self.panel.as_deref()),
        ]
    }
}

/// 解析 "#RRGGBB" 或 "#RRGGBBAA"，回傳 0～1 的 RGBA。
pub fn parse_color(s: &str) -> Option<[f32; 4]> {
    let h = s.strip_prefix('#')?;
    if !(h.len() == 6 || h.len() == 8) || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |i: usize| {
        u8::from_str_radix(&h[i..i + 2], 16)
            .ok()
            .map(|v| v as f32 / 255.0)
    };
    let a = if h.len() == 8 { byte(6)? } else { 1.0 };
    Some([byte(0)?, byte(2)?, byte(4)?, a])
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct DialogueUi {
    /// 對話框在畫面下方（bottom，預設）或上方（top）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<VPos>,
    /// 對話文字字級，12～24，預設 17。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<f32>,
    /// 逐字顯示的速度：slow、normal（預設）、fast、instant（一次全部顯示）。文字裡的 {speed:…} 可以局部改。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_speed: Option<String>,
}

impl DialogueUi {
    pub fn is_default(&self) -> bool {
        *self == DialogueUi::default()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct HudUi {
    /// 顯示左上角的狀態框，預設 true。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show: Option<bool>,
    /// 狀態框在上方（top，預設）或下方（bottom）的左側。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<VPos>,
    /// 顯示右上角的任務追蹤，預設 true。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quest: Option<bool>,
    /// 顯示畫面下方的操作提示，預設 true。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hints: Option<bool>,
}

impl HudUi {
    pub fn is_default(&self) -> bool {
        *self == HudUi::default()
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum VPos {
    Top,
    Bottom,
}

/// 允許的格子大小。
pub const TILE_SIZES: &[u32] = &[16, 32, 48];

impl ProjectConfig {
    /// 一格幾像素（沒寫就是 16）。
    pub fn tile_size(&self) -> u32 {
        self.tile_size.unwrap_or(16)
    }
}

/// 角色外觀參數。每個欄位都有預設值，只寫想改的就好。
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct CharacterSpec {
    pub skin: Skin,
    pub hair: HairStyle,
    pub hair_color: Palette,
    pub outfit: Outfit,
    pub outfit_color: Palette,
    pub accessory: Accessory,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Skin {
    Light,
    #[default]
    Fair,
    Tan,
    Brown,
    Dark,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum HairStyle {
    #[default]
    Short,
    Long,
    Spiky,
    Ponytail,
    Bald,
    /// 兜帽，顏色跟衣服一樣。
    Hood,
    /// 鐵頭盔。
    Helmet,
}

/// 頭髮與衣服共用的顏色。
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Palette {
    Black,
    #[default]
    Brown,
    Blonde,
    Red,
    Orange,
    Yellow,
    Green,
    Teal,
    Blue,
    Purple,
    Pink,
    White,
    Gray,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Outfit {
    /// 短上衣加長褲（勇者、村民）。
    #[default]
    Tunic,
    /// 長袍（法師、村長）。
    Robe,
    /// 鎧甲（士兵），衣服顏色是飾邊。
    Armor,
    /// 長裙。
    Dress,
    /// 白襯衫加背心（商人、旅館）。
    Vest,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Accessory {
    #[default]
    None,
    /// 鬍子，顏色跟頭髮一樣。
    Beard,
    Glasses,
    /// 披風，顏色是衣服顏色的深色。
    Cape,
    Crown,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct StartPoint {
    /// 起點地圖 ID。
    pub map: String,
    /// 起點地圖上的出生點名稱。
    #[serde(default = "default_spawn", skip_serializing_if = "is_default_spawn")]
    pub spawn: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct PlayerInit {
    pub name: String,
    pub sprite: String,
    pub level: u32,
    pub hp: i64,
    pub attack: i64,
    pub defense: i64,
    pub gold: i64,
    /// 初始道具。
    pub items: Vec<ItemStack>,
    /// 最大 MP（用技能要花 MP）。
    #[serde(skip_serializing_if = "is_zero_i64")]
    pub mp: i64,
    /// 會的技能與學會的等級，例如 [{"skill": "power_strike", "level": 1}]。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<SkillLearn>,
    /// 速度（v0.10.0，issue #53）：時間制戰鬥裡越快越常行動；預設 10，每升一級加 1。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agility: Option<i64>,
    /// 職業（v0.10.0，issue #55）：project.json 的 classes 裡的 ID。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
}

impl Default for PlayerInit {
    fn default() -> Self {
        Self {
            name: "勇者".into(),
            sprite: "hero".into(),
            level: 1,
            hp: 100,
            attack: 10,
            defense: 3,
            gold: 0,
            items: Vec::new(),
            mp: 0,
            skills: Vec::new(),
            agility: None,
            class: None,
        }
    }
}

/// 到幾級學會哪個技能。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SkillLearn {
    /// 技能 ID（data/skills.json）。
    pub skill: String,
    /// 幾級學會，預設 1（一開始就會）。
    #[serde(default = "default_level", skip_serializing_if = "is_level_one")]
    pub level: u32,
}

fn default_level() -> u32 {
    1
}

fn is_level_one(l: &u32) -> bool {
    *l == 1
}

/// 可以加入隊伍的夥伴（project.json 的 companions，鍵是夥伴 ID）。
/// 用 join_party／leave_party 指令加入或離開。數值是加入時的初始值，之後跟主角一樣升級。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Companion {
    pub name: String,
    /// 地圖與選單用的圖片。
    pub sprite: String,
    #[serde(default = "default_level", skip_serializing_if = "is_level_one")]
    pub level: u32,
    pub hp: i64,
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub mp: i64,
    pub attack: i64,
    pub defense: i64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<SkillLearn>,
    /// 速度（見 player 的 agility）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agility: Option<i64>,
    /// 職業（見 player 的 class）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
}

/// 隊伍最多幾人（含主角）。
pub const MAX_PARTY: usize = 4;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct Growth {
    /// 升到下一級需要 exp_per_level × 目前等級 的經驗值。
    pub exp_per_level: i64,
    /// 每升一級增加的最大 HP。
    pub hp: i64,
    pub attack: i64,
    pub defense: i64,
    /// 每升一級增加的最大 MP（最大 MP 是 0 的角色不會增加）。
    pub mp: i64,
}

impl Default for Growth {
    fn default() -> Self {
        Self {
            exp_per_level: 20,
            hp: 10,
            attack: 2,
            defense: 1,
            mp: 3,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TileDef {
    #[serde(default = "default_true")]
    pub walkable: bool,
    /// 圖片名稱，預設與圖塊同名。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprite: Option<String>,
    /// 自動圖塊：與相鄰的不同圖塊交界處自動畫出邊緣。
    #[serde(default, skip_serializing_if = "is_false")]
    pub autotile: bool,
    /// 梯子（v0.10.0，issue #51）：只能上下走進、走出、在上面移動。
    #[serde(default, skip_serializing_if = "is_false")]
    pub ladder: bool,
    /// 草叢：站在上面時下半身被草蓋住。
    #[serde(default, skip_serializing_if = "is_false")]
    pub bush: bool,
    /// 傷害地板：每走一步全隊扣這麼多 HP（最低剩 1，不會因此倒下）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub damage: Option<u32>,
    /// 發光（issue #70）：火把、窗戶、熔岩這類圖塊，天色暗的時候周圍會亮。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub light: Option<LightSpec>,
}

/// 光源的顏色與半徑。
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct LightSpec {
    /// 顏色 #RRGGBB，預設暖黃色 #ffcc77。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// 半徑幾格，0.5～12，預設 3。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<f32>,
}

impl LightSpec {
    pub fn rgb(&self) -> [f32; 3] {
        self.color
            .as_deref()
            .and_then(crate::effects::parse_color)
            .unwrap_or([1.0, 0.8, 0.47])
    }
    pub fn radius(&self) -> f32 {
        self.radius.unwrap_or(3.0).clamp(0.5, 12.0)
    }
}

/// 地圖上的一個光源（issue #70）。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MapLight {
    pub x: i32,
    pub y: i32,
    /// 顏色 #RRGGBB，預設暖黃色。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// 半徑幾格，預設 3。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<f32>,
}

impl MapLight {
    pub fn spec(&self) -> LightSpec {
        LightSpec {
            color: self.color.clone(),
            radius: self.radius,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ItemStack {
    pub item: String,
    #[serde(default = "default_one", skip_serializing_if = "is_one")]
    pub count: u32,
}

/// 內建的自動圖塊（邊緣自動接合）。
pub const BUILTIN_AUTOTILES: &[&str] = &["water", "wall"];

/// 內建圖塊與是否可通行。
pub const BUILTIN_TILES: &[(&str, bool)] = &[
    ("grass", true),
    ("grass_tall", true),
    ("dirt", true),
    ("sand", true),
    ("floor_wood", true),
    ("floor_stone", true),
    ("bridge", true),
    ("wall", false),
    ("water", false),
    ("tree", false),
    ("rock", false),
];

// ───────────────────────── 條件與指令 ─────────────────────────

/// 條件。所有寫出的欄位都必須成立（AND）；空物件永遠成立。
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Condition {
    /// 旗標為真（或整數非 0）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flag: Option<String>,
    /// 旗標為假或未設定。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_flag: Option<String>,
    /// 持有道具（含身上裝備）數量 ≥ count。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_item: Option<String>,
    /// has_item 需要的數量，預設 1。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
    /// 任務 ID，搭配 state。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quest: Option<String>,
    /// 任務狀態。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<QuestState>,
    /// 全部成立。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub all: Option<Vec<Condition>>,
    /// 任一成立。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub any: Option<Vec<Condition>>,
    /// 這位夥伴（project.json companions 的 ID）在隊伍裡。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_party: Option<String>,
    /// 數值變數（v0.10.0，issue #45），搭配 at_least、below、equals 比較；沒設定過的變數當作 0。
    /// 變數和旗標共用名稱：set_flag 設 true 的變數值是 1。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub var: Option<String>,
    /// var 的值 ≥ 這個數。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_least: Option<i64>,
    /// var 的值 < 這個數。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub below: Option<i64>,
    /// var 的值 = 這個數。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equals: Option<i64>,
    /// 身上的金幣 ≥ 這個數。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gold: Option<i64>,
    /// 主角等級 ≥ 這個數。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<u32>,
    /// 擴充腳本的條件（issue #64）：外掛函式回傳 true 才成立。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin: Option<PluginCall>,
}

/// 呼叫擴充腳本（issue #64）：run 是「外掛.函式」（plugins/外掛.rhai 裡的函式），args 是傳給腳本的參數。
/// （欄位叫 run 不叫 call：call 是 Rhai 的保留字，腳本裡寫 `#{run: ...}` 才不會出錯。）
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PluginCall {
    pub run: String,
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub args: serde_json::Map<String, serde_json::Value>,
}

impl Condition {
    pub fn is_empty(&self) -> bool {
        *self == Condition::default()
    }
}

#[derive(
    Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, PartialOrd, Ord,
)]
#[serde(rename_all = "snake_case")]
pub enum QuestState {
    NotStarted,
    Active,
    Ready,
    Done,
}

impl QuestState {
    pub fn label(self) -> &'static str {
        match self {
            QuestState::NotStarted => "未接",
            QuestState::Active => "進行中",
            QuestState::Ready => "可回報",
            QuestState::Done => "完成",
        }
    }
}

/// 旗標值：布林或整數。
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(untagged)]
pub enum FlagValue {
    Bool(bool),
    Int(i64),
}

impl Default for FlagValue {
    fn default() -> Self {
        FlagValue::Bool(true)
    }
}

impl FlagValue {
    pub fn truthy(self) -> bool {
        match self {
            FlagValue::Bool(b) => b,
            FlagValue::Int(i) => i != 0,
        }
    }
}

fn is_flag_true(v: &FlagValue) -> bool {
    *v == FlagValue::Bool(true)
}

/// 指令。積木展開與萬用後門共用。
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
pub enum Step {
    /// 播放一段對話。
    Say {
        dialogue: String,
    },
    /// 畫面上方短暫提示。
    Toast {
        text: String,
    },
    GiveItem {
        item: String,
        #[serde(default = "default_one", skip_serializing_if = "is_one")]
        count: u32,
    },
    TakeItem {
        item: String,
        #[serde(default = "default_one", skip_serializing_if = "is_one")]
        count: u32,
    },
    GiveGold {
        amount: i64,
    },
    TakeGold {
        amount: i64,
    },
    SetFlag {
        flag: String,
        #[serde(default, skip_serializing_if = "is_flag_true")]
        value: FlagValue,
    },
    Teleport {
        map: String,
        #[serde(default = "default_spawn", skip_serializing_if = "is_default_spawn")]
        spawn: String,
    },
    Battle {
        encounter: String,
    },
    /// 補滿全隊的 HP 與 MP。
    Heal,
    /// 夥伴加入隊伍（project.json 的 companions）。已在隊伍裡或隊伍已滿就不做事。
    JoinParty {
        member: String,
    },
    /// 夥伴離開隊伍，身上的裝備放回道具欄。
    LeaveParty {
        member: String,
    },
    /// 播放音效（project.json 的 sounds 或內建事件音效）。
    Sound {
        name: String,
    },
    If {
        when: Condition,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        then: Vec<Step>,
        #[serde(default, rename = "else", skip_serializing_if = "Vec::is_empty")]
        otherwise: Vec<Step>,
    },
    /// 過場走位（v0.8.8，issue #39）：who 是 player 或 NPC ID，path 是方向字母 U、D、L、R（例如 "UUR"）。
    /// 走位不看地形；NPC 走完就留在新位置（會存檔）。
    Move {
        #[serde(default = "default_player", skip_serializing_if = "is_player")]
        who: String,
        path: String,
    },
    /// 轉向：who 是 player 或 NPC ID。
    Face {
        #[serde(default = "default_player", skip_serializing_if = "is_player")]
        who: String,
        dir: Dir,
    },
    /// 鏡頭移到格子 [x, y]，或跟著某個 NPC；都不寫就回到主角身上。過場結束自動回到主角。
    Camera {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<[i32; 2]>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        who: Option<String>,
    },
    /// 畫面淡出（to: out，變黑）或淡入（to: in）；seconds 預設 0.6。過場結束時還是黑的會自動淡入。
    Fade {
        to: FadeTo,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        seconds: Option<f32>,
    },
    /// 停頓幾秒（只影響畫面，按鍵可以快轉）。
    Wait {
        seconds: f32,
    },
    /// 畫面震動（v0.10.0，issue #48）：power 是幅度（像素，預設 4），seconds 預設 0.5。不會擋住後面的指令。
    Shake {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        power: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        seconds: Option<f32>,
    },
    /// 畫面閃一下：color 是顏色名稱（white、red、yellow、blue、black）或 #RRGGBB，預設 white；seconds 預設 0.4。
    Flash {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        seconds: Option<f32>,
    },
    /// 畫面色調：dusk（傍晚）、night（夜晚）、sepia（懷舊）、dark（變暗）、none（清掉）、#RRGGBBAA，
    /// 或 map（回到地圖自己的色調）。會一直保持，換地圖也是，直到再改；seconds 是漸變秒數（預設 1）。
    Tint {
        tint: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        seconds: Option<f32>,
    },
    /// 天氣：rain、snow、fog、none。只影響目前地圖，換地圖就回到該地圖自己的 weather。
    Weather {
        weather: WeatherKind,
    },
    /// 顯示圖片或標題卡（v0.10.0，issue #49）：id 是圖片欄位名稱（同 id 再顯示會換掉）；
    /// image 是圖片 ID（專案 assets/pictures、sprites 底下的 PNG），或用 text 顯示一行大字（標題卡）。
    /// x、y 是中心點（畫面 640×360，預設正中央）；fit: cover 鋪滿全螢幕（CG）、contain 完整放進畫面。
    /// 圖片會一直留在畫面上（存檔也記住），用 hide_picture 收掉。
    ShowPicture {
        id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        image: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        x: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        y: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        scale: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        opacity: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fit: Option<PictureFit>,
        /// 淡入秒數，預設 0.4。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        seconds: Option<f32>,
    },
    /// 移動、縮放或改透明度（沒寫的欄位不變）；seconds 預設 0.6。
    MovePicture {
        id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        x: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        y: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        scale: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        opacity: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        seconds: Option<f32>,
    },
    /// 收掉圖片（淡出，seconds 預設 0.4）；id 寫 all 收掉全部。
    HidePicture {
        id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        seconds: Option<f32>,
    },
    /// 結局（issue #58）：畫面捲動製作人員名單（lines 先列，接著 project.json 的 credits 與素材作者），
    /// 播完回到標題畫面。
    Ending {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        lines: Vec<String>,
    },
    /// 數值變數（v0.10.0，issue #45）：op 是 set（預設）、add、sub。變數存在存檔裡，對話可用 {var:名稱} 顯示。
    SetVar {
        var: String,
        #[serde(default, skip_serializing_if = "VarOp::is_set")]
        op: VarOp,
        value: i64,
    },
    /// 輸入名字（v0.10.0，issue #59）：玩家替主角（who: player，預設）或夥伴取名。
    /// 畫面上有字母表可選，也能直接用鍵盤打字；suggestions 是可以一鍵選的建議名字（中文名字放這裡）。
    InputName {
        #[serde(default = "default_player", skip_serializing_if = "is_player")]
        who: String,
        /// 最多幾個字，預設 8。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max: Option<u32>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        suggestions: Vec<String>,
    },
    /// 輸入數字：上下鍵改這一位、左右鍵換位，確定後存進變數 var（密碼、數量）。
    InputNumber {
        var: String,
        /// 幾位數，預設 4（1～8）。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        digits: Option<u32>,
    },
    /// 計時器（v0.10.0，issue #65）：start 開始倒數 seconds 秒，畫面上方顯示剩下時間，時間到執行 on_end；
    /// stop 停掉（不執行 on_end）。同時只有一個計時器，再 start 會重來。戰鬥、選單中暫停。
    Timer {
        #[serde(default, skip_serializing_if = "TimerAction::is_start")]
        action: TimerAction,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        seconds: Option<f32>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        on_end: Vec<Step>,
    },
    /// 執行共用事件（project.json 的 common_events）。
    Call {
        event: String,
    },
    /// 擴充腳本的自訂指令（issue #64）：run 是「外掛.函式」，腳本回傳的指令接著執行。
    Plugin {
        run: String,
        #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
        args: serde_json::Map<String, serde_json::Value>,
    },
    /// 隨機分支：chance（0～1）的機率執行 then，否則執行 else。
    Random {
        chance: f64,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        then: Vec<Step>,
        #[serde(default, rename = "else", skip_serializing_if = "Vec::is_empty")]
        otherwise: Vec<Step>,
    },
}

/// timer 的動作。
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TimerAction {
    #[default]
    Start,
    Stop,
}

impl TimerAction {
    fn is_start(&self) -> bool {
        *self == TimerAction::Start
    }
}

/// set_var 的運算。
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum VarOp {
    #[default]
    Set,
    Add,
    Sub,
}

impl VarOp {
    fn is_set(&self) -> bool {
        *self == VarOp::Set
    }
}

fn default_player() -> String {
    "player".into()
}

fn is_player(s: &String) -> bool {
    s == "player"
}

/// 方向。
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Dir {
    Up,
    Down,
    Left,
    Right,
}

impl Dir {
    /// 方向字母 U、D、L、R。
    pub fn from_letter(c: char) -> Option<Dir> {
        match c.to_ascii_uppercase() {
            'U' => Some(Dir::Up),
            'D' => Some(Dir::Down),
            'L' => Some(Dir::Left),
            'R' => Some(Dir::Right),
            _ => None,
        }
    }

    pub fn delta(self) -> (i32, i32) {
        match self {
            Dir::Up => (0, -1),
            Dir::Down => (0, 1),
            Dir::Left => (-1, 0),
            Dir::Right => (1, 0),
        }
    }
}

/// 圖片怎麼放進畫面。
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PictureFit {
    /// 原尺寸乘上 scale（預設）。
    None,
    /// 等比例鋪滿整個畫面（多的裁掉），適合 CG。
    Cover,
    /// 等比例完整放進畫面。
    Contain,
}

/// 標題畫面設定。
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TitleScreen {
    /// 背景圖 ID（assets/pictures 或 sprites 的 PNG），鋪滿畫面；不寫用內建的草地。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    /// 標題下方的一行字；不寫顯示引擎版本。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    /// 標題字色 #RRGGBB；不寫用金色。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// 標題畫面不畫內建的角色（勇者與史萊姆）。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hide_characters: bool,
}

/// 全滅時怎麼辦。
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DefeatRule {
    #[default]
    Rescue,
    GameOver,
}

impl DefeatRule {
    pub fn is_rescue(&self) -> bool {
        *self == DefeatRule::Rescue
    }
}

/// 天氣種類。
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WeatherKind {
    None,
    Rain,
    Snow,
    Fog,
}

/// 色調名稱或 #RRGGBBAA 轉成顏色（RGBA 0～1）。none 回傳 Some(None)；認不得回傳 None。
pub fn parse_tint(s: &str) -> Option<Option<[f32; 4]>> {
    Some(Some(match s {
        "none" => return Some(None),
        "dusk" => [1.0, 0.5, 0.25, 0.28],
        "night" => [0.05, 0.08, 0.3, 0.5],
        "sepia" => [0.55, 0.4, 0.2, 0.32],
        "dark" => [0.0, 0.0, 0.0, 0.5],
        _ => {
            let c = parse_hex(s)?;
            if s.len() == 7 {
                [c[0], c[1], c[2], 0.35]
            } else {
                c
            }
        }
    }))
}

/// 閃光顏色：名稱或 #RRGGBB。
pub fn parse_flash(s: &str) -> Option<[f32; 4]> {
    Some(match s {
        "white" => [1.0, 1.0, 1.0, 1.0],
        "red" => [1.0, 0.2, 0.15, 1.0],
        "yellow" => [1.0, 0.9, 0.3, 1.0],
        "blue" => [0.3, 0.5, 1.0, 1.0],
        "black" => [0.0, 0.0, 0.0, 1.0],
        _ => parse_hex(s)?,
    })
}

fn parse_hex(s: &str) -> Option<[f32; 4]> {
    let h = s.strip_prefix('#')?;
    if !(h.len() == 6 || h.len() == 8) || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let b = |i: usize| {
        u8::from_str_radix(&h[i..i + 2], 16)
            .map(|v| v as f32 / 255.0)
            .ok()
    };
    Some([b(0)?, b(2)?, b(4)?, if h.len() == 8 { b(6)? } else { 1.0 }])
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FadeTo {
    Out,
    In,
}

/// 過場劇情（v0.8.8，issue #39）：進入這張地圖時，when 成立就自動播放 steps；once 預設 true（只播一次）。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Cutscene {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<Condition>,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub once: bool,
    pub steps: Vec<Step>,
}

// ───────────────────────── 地圖與地圖積木 ─────────────────────────

/// 一張地圖：ASCII grid + legend。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MapDef {
    /// 地圖 ID，必須等於檔名。
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// 背景音樂名稱：專案 assets/audio 有同名的 ogg／wav 就播音檔，否則對應 project.json 的 music
    /// （沒有寫參數時依名稱自動產生）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub music: Option<String>,
    /// 環境音（issue #61）：assets/audio 裡的音檔名稱（風聲、雨聲），和背景音樂分開循環播放。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ambient: Option<String>,
    /// 這張地圖不能衝刺（issue #62），例如室內或劇情場景。
    #[serde(default, skip_serializing_if = "is_false")]
    pub no_dash: bool,
    /// 光源（issue #70）：[{"x", "y", "color", "radius"}]。天色暗（tint 是 night、dark 這類）時，
    /// 只有光源周圍是亮的。存檔水晶與房子的門口會自己發光。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lights: Vec<MapLight>,
    /// 積木格子底下的預設地面，預設 grass。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub floor: Option<String>,
    /// 每列一個字串，每列長度相同，限 ASCII 可列印字元。
    pub grid: Vec<String>,
    /// 字母 → 圖塊名稱（字串）或積木（物件，剛好一個積木鍵）。
    pub legend: BTreeMap<String, LegendEntry>,
    /// 無縫相鄰：走出地圖邊緣時進入的地圖。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub neighbors: Option<Neighbors>,
    /// 進入地圖時自動播放的過場劇情（v0.8.8）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cutscenes: Vec<Cutscene>,
    /// 天氣：rain、snow、fog（v0.10.0，issue #48）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weather: Option<WeatherKind>,
    /// 地圖色調：dusk、night、sepia、dark 或 #RRGGBBAA（例如洞窟變暗）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tint: Option<String>,
    /// 區域（v0.10.0，issue #51）：和 grid 一樣大小的 ASCII，每個字母（或數字）是一個區域編號，. 或空白是沒有。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub regions: Vec<String>,
    /// 區域設定：鍵是 regions 裡的字母。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub region: BTreeMap<String, RegionDef>,
    /// 在這張地圖遇敵時的戰鬥背景（見 encounters 的 background）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub battle_background: Option<String>,
    /// 上層（v0.10.0，issue #50）：和 grid 一樣大小的 ASCII，畫在角色上面（屋頂、樹冠、橋）。
    /// 字母照用 legend（只能對到圖塊），「.」或空白是沒有東西；上層不影響通行。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overlay: Vec<String>,
}

/// 一個區域：走進去時遇敵（取代遇敵區）或執行指令。
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct RegionDef {
    /// 這個區域的遇敵組合（每走一步依 rate 機率）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub encounters: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rate: Option<f32>,
    /// 走進區域時執行（從區域外走進來才算）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub on_enter: Vec<Step>,
    /// on_enter 只執行一次，預設 false。
    #[serde(default, skip_serializing_if = "is_false")]
    pub once: bool,
}

/// 地圖四個邊各自相鄰的地圖 ID。從東邊走出去，會出現在東鄰地圖西緣的同一列。
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Neighbors {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub north: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub south: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub east: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub west: Option<String>,
}

impl Neighbors {
    pub fn all(&self) -> Vec<(&'static str, &String)> {
        let mut v = Vec::new();
        for (name, m) in [
            ("north", &self.north),
            ("south", &self.south),
            ("east", &self.east),
            ("west", &self.west),
        ] {
            if let Some(m) = m {
                v.push((name, m));
            }
        }
        v
    }
}

impl MapDef {
    pub fn floor(&self) -> &str {
        self.floor.as_deref().unwrap_or("grass")
    }
}

#[derive(Debug, Clone, Serialize, JsonSchema, PartialEq)]
#[serde(untagged)]
#[allow(clippy::large_enum_variant)]
pub enum LegendEntry {
    /// 圖塊名稱。
    Tile(String),
    /// 積木。
    Block(Block),
}

impl<'de> Deserialize<'de> for LegendEntry {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let v = serde_json::Value::deserialize(d)?;
        match v {
            serde_json::Value::String(s) => Ok(LegendEntry::Tile(s)),
            serde_json::Value::Object(_) => serde_json::from_value::<Block>(v)
                .map(LegendEntry::Block)
                .map_err(|e| D::Error::custom(e.to_string())),
            _ => Err(D::Error::custom(
                "legend 的值必須是圖塊名稱（字串）或積木（物件）",
            )),
        }
    }
}

/// 地圖積木的種類鍵。
pub const BLOCK_KEYS: &[&str] = &[
    "npc",
    "chest",
    "door",
    "encounter_zone",
    "gate",
    "spawn",
    "script",
    "shop",
    "inn",
    "sign",
    "save_point",
    "vehicle",
    "building",
];

#[derive(Debug, Clone, Serialize, JsonSchema, PartialEq)]
#[serde(untagged)]
pub enum Block {
    Npc(NpcBlock),
    Chest(ChestBlock),
    Door(DoorBlock),
    EncounterZone(EncounterZoneBlock),
    Gate(GateBlock),
    Spawn(SpawnBlock),
    Script(ScriptBlock),
    Shop(ShopBlock),
    Inn(InnBlock),
    Sign(SignBlock),
    SavePoint(SavePointBlock),
    Vehicle(VehicleBlock),
    Building(BuildingBlock),
}

impl<'de> Deserialize<'de> for Block {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let map = serde_json::Map::<String, serde_json::Value>::deserialize(d)?;
        let mut found: Vec<&str> = BLOCK_KEYS
            .iter()
            .copied()
            .filter(|k| map.contains_key(*k))
            .collect();
        // door 的 spawn 欄位是目標出生點，不是 spawn 積木
        if found.len() > 1 {
            found.retain(|k| *k != "spawn");
        }
        if found.len() != 1 {
            return Err(D::Error::custom(format!(
                "積木物件必須剛好有一個積木鍵（{}），目前找到 {} 個",
                BLOCK_KEYS.join("、"),
                found.len()
            )));
        }
        let v = serde_json::Value::Object(map);
        let r = match found[0] {
            "npc" => serde_json::from_value(v).map(Block::Npc),
            "chest" => serde_json::from_value(v).map(Block::Chest),
            "door" => serde_json::from_value(v).map(Block::Door),
            "encounter_zone" => serde_json::from_value(v).map(Block::EncounterZone),
            "gate" => serde_json::from_value(v).map(Block::Gate),
            "spawn" => serde_json::from_value(v).map(Block::Spawn),
            "shop" => serde_json::from_value(v).map(Block::Shop),
            "inn" => serde_json::from_value(v).map(Block::Inn),
            "sign" => serde_json::from_value(v).map(Block::Sign),
            "save_point" => serde_json::from_value(v).map(Block::SavePoint),
            "building" => serde_json::from_value(v).map(Block::Building),
            "vehicle" => serde_json::from_value(v).map(Block::Vehicle),
            _ => serde_json::from_value(v).map(Block::Script),
        };
        r.map_err(|e| D::Error::custom(format!("{} 積木：{e}", found[0])))
    }
}

impl Block {
    pub fn kind(&self) -> &'static str {
        match self {
            Block::Npc(_) => "npc",
            Block::Chest(_) => "chest",
            Block::Door(_) => "door",
            Block::EncounterZone(_) => "encounter_zone",
            Block::Gate(_) => "gate",
            Block::Spawn(_) => "spawn",
            Block::Script(_) => "script",
            Block::Shop(_) => "shop",
            Block::Inn(_) => "inn",
            Block::Sign(_) => "sign",
            Block::SavePoint(_) => "save_point",
            Block::Vehicle(_) => "vehicle",
            Block::Building(_) => "building",
        }
    }
    /// 單一實例積木的字母在 grid 只能出現一次。
    pub fn single_instance(&self) -> bool {
        !matches!(
            self,
            Block::EncounterZone(_) | Block::Gate(_) | Block::Building(_)
        )
    }
    /// 積木格子底下的圖塊。
    pub fn tile(&self) -> Option<&str> {
        match self {
            Block::Npc(b) => b.tile.as_deref(),
            Block::Chest(b) => b.tile.as_deref(),
            Block::Door(b) => b.tile.as_deref(),
            Block::EncounterZone(b) => b.tile.as_deref(),
            Block::Gate(b) => b.tile.as_deref(),
            Block::Spawn(b) => b.tile.as_deref(),
            Block::Script(b) => b.tile.as_deref(),
            Block::Shop(b) => b.tile.as_deref(),
            Block::Inn(b) => b.tile.as_deref(),
            Block::Sign(b) => b.tile.as_deref(),
            Block::SavePoint(b) => b.tile.as_deref(),
            // 載具停在水上：預設底下是 on 的第一種圖塊
            Block::Vehicle(b) => b.tile.as_deref().or(Some(b.on_tiles()[0])),
            Block::Building(b) => b.tile.as_deref(),
        }
    }
}

/// NPC：說話、可依條件說不同的話；可擔任任務的 giver。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct NpcBlock {
    /// NPC 的全域 ID。
    pub npc: String,
    /// 顯示名稱，預設等於 ID。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// 圖片，預設 npc_{id}。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprite: Option<String>,
    /// 對話 ID，或依條件挑選的對話清單。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub talk: Option<Talk>,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub solid: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tile: Option<String>,
    /// 條件成立時 NPC 從地圖上消失（例如夥伴加入隊伍後：{"in_party": "lina"}）。
    #[serde(default, skip_serializing_if = "Condition::is_empty")]
    pub hidden_when: Condition,
    /// 自主移動（v0.10.0，issue #47）：{"type": "random", "radius": 2} 在原地附近隨機走，
    /// {"type": "patrol", "path": "RRLL"} 照路線來回走。不寫就站著不動。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub movement: Option<Movement>,
}

/// NPC 的自主移動。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Movement {
    #[serde(rename = "type")]
    pub kind: MoveKind,
    /// random：離原本位置最多幾格（上下左右步數），預設 2。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<u32>,
    /// patrol：方向字母 U、D、L、R，走完從頭再來；被擋住就原地等。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// 幾秒走一步，預設 1.5。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub every: Option<f32>,
}

impl Movement {
    pub fn radius(&self) -> u32 {
        self.radius.unwrap_or(2)
    }

    pub fn every(&self) -> f32 {
        self.every.unwrap_or(1.5).max(0.2)
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MoveKind {
    Random,
    Patrol,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(untagged)]
pub enum Talk {
    One(String),
    Cases(Vec<TalkCase>),
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TalkCase {
    #[serde(default, skip_serializing_if = "Condition::is_empty")]
    pub when: Condition,
    pub dialogue: String,
}

/// 寶箱：給道具，開過自動換圖、不能再開。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ChestBlock {
    /// 道具 ID。
    pub chest: String,
    #[serde(default = "default_one", skip_serializing_if = "is_one")]
    pub count: u32,
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub gold: i64,
    /// 實例 ID，預設 {地圖ID}.{字母}。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tile: Option<String>,
}

/// 門：踏上就傳送到目標地圖的出生點，可上鎖。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct DoorBlock {
    /// 目標地圖 ID。
    pub door: String,
    /// 目標地圖的出生點名稱。
    #[serde(default = "default_spawn", skip_serializing_if = "is_default_spawn")]
    pub spawn: String,
    /// 需要的鑰匙道具 ID。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locked_by: Option<String>,
    /// 第一次通過時扣掉鑰匙並永久開啟。
    #[serde(default, skip_serializing_if = "is_false")]
    pub consume_key: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprite: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tile: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(untagged)]
pub enum OneOrMany {
    One(String),
    Many(Vec<String>),
}

impl OneOrMany {
    pub fn to_vec(&self) -> Vec<String> {
        match self {
            OneOrMany::One(s) => vec![s.clone()],
            OneOrMany::Many(v) => v.clone(),
        }
    }
}

/// 遇敵區：走在這些格子上會隨機遇敵。字母可出現多次。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct EncounterZoneBlock {
    /// 遇敵組合 ID 或陣列。
    pub encounter_zone: OneOrMany,
    /// 每步遇敵機率，預設 0.08。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rate: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tile: Option<String>,
}

impl EncounterZoneBlock {
    pub fn rate(&self) -> f64 {
        self.rate.unwrap_or(0.08)
    }
}

/// 關卡：條件沒達成就擋路。字母可出現多次。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct GateBlock {
    /// 關卡的全域 ID。
    pub gate: String,
    /// 通行條件。
    pub open_when: Condition,
    /// 擋路時顯示的文字。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocked_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprite: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tile: Option<String>,
}

/// 出生點。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SpawnBlock {
    /// 出生點名稱，同一張地圖不可重複。
    pub spawn: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tile: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Trigger {
    /// 面對按確認。
    #[default]
    Interact,
    /// 踏上。
    Touch,
}

fn is_interact(t: &Trigger) -> bool {
    *t == Trigger::Interact
}

/// 萬用後門：直接寫指令。常用的寫法應升級成新積木。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ScriptBlock {
    pub script: Vec<Step>,
    #[serde(default, skip_serializing_if = "is_interact")]
    pub trigger: Trigger,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprite: Option<String>,
    /// 只執行一次，之後消失。
    #[serde(default, skip_serializing_if = "is_false")]
    pub once: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tile: Option<String>,
}

/// 商店：主參數是販賣的道具 ID 陣列，價格取道具的 price，賣出價為一半。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ShopBlock {
    pub shop: Vec<String>,
    /// 店員名稱，預設「商人」。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// 圖片，預設 npc_merchant。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprite: Option<String>,
    /// 能不能把道具賣給商店，預設可以。
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub buys: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tile: Option<String>,
}

/// 旅館：主參數是住一晚的價格，付錢補滿 HP。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct InnBlock {
    pub inn: i64,
    /// 老闆名稱，預設「旅館老闆」。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// 圖片，預設 npc_innkeeper。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprite: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tile: Option<String>,
}

/// 告示牌：主參數是文字，可用 \n 換行。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SignBlock {
    pub sign: String,
    /// 圖片，預設 sign。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprite: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tile: Option<String>,
}

/// 存檔點：調查時可以記錄冒險，並補滿 HP。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SavePointBlock {
    /// 固定寫 true。
    pub save_point: bool,
    /// 存檔時是否補滿 HP，預設是。
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub heal: bool,
    /// 圖片，預設 save_crystal。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprite: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tile: Option<String>,
}

/// 載具（v0.8.8，issue #42）：面向它按確認坐上去，坐著時只能在 on 列出的圖塊（預設水）上移動，
/// 多格建築（issue #73）：字母放在建築的左下角，往上、往右佔 width × height 格，
/// 整塊不能走，只有門那一格能走（門那一格另外放 door 積木就能進室內地圖）。
/// 角色走到建築後面會被擋住。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct BuildingBlock {
    /// 外觀：house（民房）、shop（商店，門口有遮雨棚）、inn（旅館，掛招牌）、tower（石塔）、
    /// wall（城牆，沒有屋頂，門是拱門）。
    pub building: BuildingStyle,
    /// 寬幾格，預設 3。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    /// 高幾格（含屋頂），預設 3。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    /// 門在最下面一列的第幾格（從左邊 0 算起），預設正中間；寫 -1 是沒有門。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub door: Option<i32>,
    /// 牆的顏色 #RRGGBB；不寫用外觀預設的顏色。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wall: Option<String>,
    /// 屋頂的顏色 #RRGGBB。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roof: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tile: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BuildingStyle {
    House,
    Shop,
    Inn,
    Tower,
    Wall,
}

impl BuildingBlock {
    pub fn size(&self) -> (i32, i32) {
        (
            self.width.unwrap_or(3).clamp(1, 12) as i32,
            self.height.unwrap_or(3).clamp(1, 12) as i32,
        )
    }
    /// 門在第幾格（沒有門回傳 None）。
    pub fn door_x(&self) -> Option<i32> {
        let (w, _) = self.size();
        match self.door {
            Some(d) if d < 0 => None,
            Some(d) => Some(d.min(w - 1)),
            None => Some(w / 2),
        }
    }
}

/// 往能走的陸地走就下船，載具停在原地。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct VehicleBlock {
    /// 載具的全域 ID（存檔記它停在哪裡）。
    pub vehicle: String,
    /// 顯示名稱，預設「小船」。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// 圖片，預設 boat。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprite: Option<String>,
    /// 可以行駛的圖塊，預設 ["water"]。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub on: Vec<String>,
    /// 這個條件成立才能上船（例如拿到船票）。
    #[serde(default, skip_serializing_if = "Condition::is_empty")]
    pub board_when: Condition,
    /// 條件不成立時的提示。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocked_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tile: Option<String>,
}

impl VehicleBlock {
    pub fn on_tiles(&self) -> Vec<&str> {
        if self.on.is_empty() {
            vec!["water"]
        } else {
            self.on.iter().map(String::as_str).collect()
        }
    }

    pub fn display_name(&self) -> &str {
        self.name.as_deref().unwrap_or("小船")
    }
}

// ───────────────────────── 對話 ─────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Dialogue {
    /// 預設說話者。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speaker: Option<String>,
    /// 對話框左邊的頭像圖片名稱（v0.8.8）。不寫就用說話者的角色圖裁出頭部；寫 "none" 不顯示。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub portrait: Option<String>,
    /// 對話框上方的大張立繪圖片名稱（v0.8.8）；可以是一般圖片或角色走路圖。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bust: Option<String>,
    /// 字串（用預設說話者）或 {speaker, text, portrait, bust}；每句換不同圖就是換表情。
    pub lines: Vec<Line>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<Choice>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(untagged)]
pub enum Line {
    Text(String),
    Full(FullLine),
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FullLine {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speaker: Option<String>,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub portrait: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bust: Option<String>,
}

impl Line {
    pub fn text(&self) -> &str {
        match self {
            Line::Text(t) => t,
            Line::Full(f) => &f.text,
        }
    }
    pub fn speaker(&self) -> Option<&str> {
        match self {
            Line::Text(_) => None,
            Line::Full(f) => f.speaker.as_deref(),
        }
    }
    pub fn portrait(&self) -> Option<&str> {
        match self {
            Line::Text(_) => None,
            Line::Full(f) => f.portrait.as_deref(),
        }
    }
    pub fn bust(&self) -> Option<&str> {
        match self {
            Line::Text(_) => None,
            Line::Full(f) => f.bust.as_deref(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    pub label: String,
    /// 選擇後跳到的對話；沒有就結束。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
    /// 選擇後執行的指令。
    #[serde(default, rename = "do", skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<Step>,
    /// 不成立時不顯示這個選項。
    #[serde(default, skip_serializing_if = "Condition::is_empty")]
    pub when: Condition,
}

// ───────────────────────── 任務 ─────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Quest {
    pub name: String,
    /// 給任務、收任務的 NPC ID。
    pub giver: String,
    #[serde(default, skip_serializing_if = "Condition::is_empty")]
    pub requires: Condition,
    /// 任務未接時的對話；引擎會自動加上接受／拒絕選項，所以不能有自己的選項。
    pub offer: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accept_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decline_label: Option<String>,
    /// 進行中、目標未完成時的對話。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_progress: Option<String>,
    /// 目標完成後回報的對話，播完發獎勵。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn_in: Option<String>,
    /// 完成後的對話；沒寫就回到 NPC 自己的 talk。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    pub objectives: Vec<Objective>,
    /// 回報時扣掉 collect 目標的道具。
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub take_items: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub on_accept: Vec<Step>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub on_complete: Vec<Step>,
    #[serde(default, skip_serializing_if = "Rewards::is_empty")]
    pub rewards: Rewards,
}

impl Quest {
    pub fn accept_label(&self) -> &str {
        self.accept_label.as_deref().unwrap_or("交給我吧！")
    }
    pub fn decline_label(&self) -> &str {
        self.decline_label.as_deref().unwrap_or("我再想想")
    }
}

/// 任務目標：defeat、collect、talk 三選一。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Objective {
    /// 打倒的怪物 ID。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub defeat: Option<String>,
    /// 收集的道具 ID。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collect: Option<String>,
    /// 交談的 NPC ID。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub talk: Option<String>,
    #[serde(default = "default_one", skip_serializing_if = "is_one")]
    pub count: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Rewards {
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub exp: i64,
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub gold: i64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<ItemStack>,
}

impl Rewards {
    pub fn is_empty(&self) -> bool {
        *self == Rewards::default()
    }
}

// ───────────────────────── 資料積木（表格式） ─────────────────────────

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    #[default]
    Consumable,
    Weapon,
    Armor,
    Key,
    Material,
}

/// 裝備欄位。
#[derive(
    Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, PartialOrd, Ord,
)]
#[serde(rename_all = "snake_case")]
pub enum EquipSlot {
    Weapon,
    Shield,
    Head,
    Body,
    Accessory,
}

impl EquipSlot {
    pub const ALL: [EquipSlot; 5] = [
        EquipSlot::Weapon,
        EquipSlot::Shield,
        EquipSlot::Head,
        EquipSlot::Body,
        EquipSlot::Accessory,
    ];
    pub fn key(self) -> &'static str {
        match self {
            EquipSlot::Weapon => "weapon",
            EquipSlot::Shield => "shield",
            EquipSlot::Head => "head",
            EquipSlot::Body => "body",
            EquipSlot::Accessory => "accessory",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            EquipSlot::Weapon => "武器",
            EquipSlot::Shield => "盾",
            EquipSlot::Head => "頭",
            EquipSlot::Body => "身體",
            EquipSlot::Accessory => "飾品",
        }
    }
}

impl Item {
    /// 這件裝備放在哪個欄位（不是裝備回傳 None）。
    pub fn equip_slot(&self) -> Option<EquipSlot> {
        match self.kind {
            ItemKind::Weapon => Some(self.slot.unwrap_or(EquipSlot::Weapon)),
            ItemKind::Armor => Some(self.slot.unwrap_or(EquipSlot::Body)),
            _ => None,
        }
    }
}

/// 職業（v0.10.0，issue #55）：能力成長、會學的技能、能裝備的種類。
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ClassDef {
    pub name: String,
    /// 每升一級增加的能力；沒寫的照 project.json 的 growth。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub growth: Option<ClassGrowth>,
    /// 這個職業會學的技能（和角色自己的 skills 合併）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<SkillLearn>,
    /// 能裝備的種類（道具的 equip_type）；空的表示都能裝。沒寫 equip_type 的裝備誰都能裝。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub equip: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ClassGrowth {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hp: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attack: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub defense: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mp: Option<i64>,
}

fn is_consumable(k: &ItemKind) -> bool {
    *k == ItemKind::Consumable
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Item {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "is_consumable")]
    pub kind: ItemKind,
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub price: i64,
    /// 消耗品回復的 HP。
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub heal: i64,
    /// 消耗品回復的 MP。
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub mp: i64,
    /// 裝備的攻擊加成。
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub attack: i64,
    /// 裝備的防禦加成。
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub defense: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprite: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// 消耗品可以解除的狀態異常（例如解毒草寫 ["poison"]）；狀態只在戰鬥中有，所以要在戰鬥中用。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cures: Vec<StatusKind>,
    /// 裝備欄位（v0.10.0，issue #55）：weapon、shield、head、body、accessory。
    /// 不寫時武器是 weapon、防具是 body。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<EquipSlot>,
    /// 裝備種類（例如 sword、staff、robe），配合職業的 equip 限制誰能裝。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equip_type: Option<String>,
    /// 武器的屬性（普通攻擊帶這個屬性）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub element: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Enemy {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprite: Option<String>,
    pub hp: i64,
    pub attack: i64,
    pub defense: i64,
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub exp: i64,
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub gold: i64,
    /// 掉落道具 ID。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drop: Option<String>,
    /// 掉落機率 0～1。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drop_rate: Option<f64>,
    /// 會用的技能 ID。每回合有三成機率改用其中一招（怪物不耗 MP）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<String>,
    /// 戰術戰鬥：每回合能走幾格，預設 3。
    #[serde(rename = "move", default, skip_serializing_if = "Option::is_none")]
    pub moves: Option<u32>,
    /// 戰術戰鬥：普通攻擊的距離，預設 1（相鄰）；2 以上是遠距離攻擊。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<u32>,
    /// 速度（時間制戰鬥用），預設 10。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agility: Option<i64>,
    /// 屬性倍率（issue #54）：{"fire": 2.0, "ice": 0.5}；大於 1 是弱點、小於 1 是抗性、0 是無效。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub elements: BTreeMap<String, f64>,
    /// 閃避機率（0～1），預設 0。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evade: Option<f64>,
    /// 會心一擊機率（0～1），預設 0。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crit: Option<f64>,
    /// 行動模式（v0.10.0，issue #56）：每回合從條件成立的行動裡依權重挑一個；不寫就是原本的隨機（三成機率用 skills）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<EnemyAction>,
}

impl Enemy {
    pub fn moves(&self) -> u32 {
        self.moves.unwrap_or(3)
    }

    pub fn range(&self) -> u32 {
        self.range.unwrap_or(1).max(1)
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SkillKind {
    /// 攻擊：傷害 = 攻擊力 × power − 防禦。
    #[default]
    Attack,
    /// 回復：回復 heal 點 HP。
    Heal,
    /// 狀態：不造成傷害，只附加 inflict 的狀態異常（例如催眠術）。
    Status,
    /// 能力增減（v0.10.0，issue #54）：照 buff 調整能力幾回合。倍率大於 1 加在自己隊伍（all 全隊，不然自己），
    /// 小於 1 減在敵人身上（all 全部，不然選一隻）。
    Buff,
}

/// 能力增減：stat 是 attack 或 defense，rate 是倍率（1.3 是加三成、0.7 是減三成），turns 是回合數（預設 3）。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct BuffDef {
    pub stat: BuffStat,
    pub rate: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turns: Option<u32>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BuffStat {
    Attack,
    Defense,
}

/// 屬性的中文名稱（內建 fire、ice、thunder、wind、earth、water、light、dark；其他照原文）。
pub fn element_name(id: &str) -> &str {
    match id {
        "fire" => "火",
        "ice" => "冰",
        "thunder" => "雷",
        "wind" => "風",
        "earth" => "土",
        "water" => "水",
        "light" => "光",
        "dark" => "暗",
        other => other,
    }
}

/// 狀態異常（v0.8.8，issue #37）。只在戰鬥中有效，戰鬥結束就解除。
#[derive(
    Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, PartialOrd, Ord, Hash,
)]
#[serde(rename_all = "snake_case")]
pub enum StatusKind {
    /// 中毒：每回合結束扣最大 HP 的十分之一（至少 1），持續 5 回合。
    Poison,
    /// 麻痺：每次輪到時一半機率動不了，持續 3 回合。
    Paralysis,
    /// 睡眠：動不了，2～3 回合後或被打就醒。
    Sleep,
}

impl StatusKind {
    pub const ALL: [StatusKind; 3] = [StatusKind::Poison, StatusKind::Paralysis, StatusKind::Sleep];

    /// 顯示名稱。
    pub fn name(self) -> &'static str {
        match self {
            StatusKind::Poison => "中毒",
            StatusKind::Paralysis => "麻痺",
            StatusKind::Sleep => "睡眠",
        }
    }

    /// 戰鬥畫面上的一字標記。
    pub fn tag(self) -> &'static str {
        match self {
            StatusKind::Poison => "毒",
            StatusKind::Paralysis => "麻",
            StatusKind::Sleep => "眠",
        }
    }
}

/// 技能（data/skills.json，表格式）。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Skill {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub kind: SkillKind,
    /// 消耗的 MP。
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub mp: i64,
    /// 攻擊技能的倍率，預設 1.5。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub power: Option<f64>,
    /// 回復技能回復的 HP。
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub heal: i64,
    /// 作用在全體（攻擊打所有敵人、回復補所有隊員）。單體回復會選 HP 比例最低的隊員。
    #[serde(default, skip_serializing_if = "is_false")]
    pub all: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// 戰鬥特效：內建 fire、ice、thunder、poison、heal、slash，或 project.json 的 effects 裡的名稱。
    /// 不寫就依名稱與種類自動選。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effect: Option<String>,
    /// 打中時附加的狀態異常：poison、paralysis、sleep（kind=status 一定要寫）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inflict: Option<StatusKind>,
    /// 附加狀態的機率（0～1），預設 1（一定中）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inflict_rate: Option<f64>,
    /// 戰術戰鬥：技能的距離，預設 2；all 的技能打距離內所有敵人。回復技能不看距離。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<u32>,
    /// 屬性（v0.10.0，issue #54）：fire、ice、thunder……，配合怪物的 elements 倍率。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub element: Option<String>,
    /// kind=buff 的能力增減。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub buff: Option<BuffDef>,
}

impl Skill {
    pub fn power(&self) -> f64 {
        self.power.unwrap_or(1.5)
    }

    pub fn range(&self) -> u32 {
        self.range.unwrap_or(2).max(1)
    }

    pub fn inflict_rate(&self) -> f64 {
        self.inflict_rate.unwrap_or(1.0)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Encounter {
    pub id: String,
    /// 怪物 ID 陣列；一場最多 4 隻，同時出現（v0.8.8）。
    pub enemies: Vec<String>,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub can_escape: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub on_win: Vec<Step>,
    /// 戰術格子戰鬥（戰棋，v0.9.0，issue #43）：雙方在格子上輪流移動、攻擊。預設 false 是一般回合制。
    #[serde(default, skip_serializing_if = "is_false")]
    pub tactics: bool,
    /// 戰術戰場的 ASCII 格子（tactics 為 true 時才用）：`.` 平地、`T` 樹林（移動花 2 步、受到的傷害減兩成五）、
    /// `#` 岩石、`~` 水（都不能走）、`a` 我方起始位置、`e` 敵方起始位置。不寫就用內建的 10×6 戰場。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub field: Vec<String>,
    /// 戰鬥事件（v0.10.0，issue #56）：頭目戰的台詞、援軍、換階段。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<BattleEvent>,
    /// 這場的戰鬥方式，沒寫就用 project.json 的 battle_mode（戰術格子戰鬥不受影響）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub battle_mode: Option<BattleMode>,
    /// 戰鬥背景（v0.10.0，issue #52）：內建 grass、forest、cave、shore、town，或專案圖片 ID（assets/pictures）。
    /// 不寫就用地圖的 battle_background，再沒有就依地圖地形自動挑。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
}

/// 怪物的一個行動：skill 是技能 ID（不寫是普通攻擊），weight 是權重（預設 1），when 是條件。
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct EnemyAction {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skill: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<BattleCond>,
}

/// 戰鬥中的條件（全部寫的都要成立）。
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct BattleCond {
    /// 第幾回合起（從 1 開始）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<u32>,
    /// 每幾回合一次（例如 3 是第 3、6、9 回合）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub every: Option<u32>,
    /// 自己（行動模式）或某隻怪（事件，用 enemy 指定第幾隻，從 0 開始）的 HP 比例低於多少（0～1）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hp_below: Option<f64>,
    /// 事件用：看第幾隻怪的 HP（預設 0，也就是頭目通常放第一隻）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enemy: Option<usize>,
    /// 還站著的隊員至少幾人。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub party_at_least: Option<u32>,
}

/// 遇敵組合的戰鬥事件（issue #56）：條件成立時說話、叫援軍、換階段（把某隻怪換成另一種）。
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct BattleEvent {
    pub when: BattleCond,
    /// 顯示的台詞（戰鬥訊息）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub say: Vec<String>,
    /// 叫來的援軍（怪物 ID；最多 4 隻同時在場）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub summon: Vec<String>,
    /// 換階段：把 when.enemy 那隻怪換成這個怪物 ID（HP 補滿）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transform: Option<String>,
    /// 只發生一次，預設 true。
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub once: bool,
}

/// 戰鬥方式。
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BattleMode {
    /// 回合制：隊伍依序選指令，選完換怪物。
    #[default]
    Turn,
    /// 時間制：每個人依速度累積行動值，滿了就輪到他（敵我交錯）。
    Time,
}

/// 戰鬥畫面的視角。
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BattleView {
    /// 前視：只看到怪物（預設）。
    #[default]
    Front,
    /// 側視：隊伍站在右邊，攻擊時往前衝，受傷、倒下都看得到。
    Side,
}

/// 內建的戰鬥背景。
pub const BATTLE_BACKGROUNDS: &[&str] = &["grass", "forest", "cave", "shore", "town"];

impl Skill {
    /// 戰鬥特效的種類：有寫 effect 就用它，不然依名稱（火、冰、雷、毒）與種類（回復）判斷，其餘是斬擊。
    pub fn effect_style(&self) -> &str {
        if let Some(e) = &self.effect {
            return e;
        }
        let n = &self.name;
        let has = |cs: &[char]| n.chars().any(|c| cs.contains(&c));
        if self.kind == SkillKind::Heal {
            "heal"
        } else if has(&['火', '炎', '焰', '爆']) {
            "fire"
        } else if has(&['冰', '凍', '雪', '霜']) {
            "ice"
        } else if has(&['雷', '電', '閃']) {
            "thunder"
        } else if has(&['毒', '粉']) {
            "poison"
        } else {
            "slash"
        }
    }
}
