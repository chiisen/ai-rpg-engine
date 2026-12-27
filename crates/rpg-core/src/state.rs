//! 執行期狀態與存檔。熱重載、存檔、無頭測試都用同一個結構。

use std::collections::BTreeMap;

use rpg_schema::model::{FlagValue, QuestState};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Facing {
    Up,
    #[default]
    Down,
    Left,
    Right,
}

impl Facing {
    /// 反方向（NPC 轉身面對主角用）。
    pub fn opposite(self) -> Facing {
        match self {
            Facing::Up => Facing::Down,
            Facing::Down => Facing::Up,
            Facing::Left => Facing::Right,
            Facing::Right => Facing::Left,
        }
    }

    pub fn from_dir(d: rpg_schema::model::Dir) -> Facing {
        use rpg_schema::model::Dir;
        match d {
            Dir::Up => Facing::Up,
            Dir::Down => Facing::Down,
            Dir::Left => Facing::Left,
            Dir::Right => Facing::Right,
        }
    }

    pub fn delta(self) -> (i32, i32) {
        match self {
            Facing::Up => (0, -1),
            Facing::Down => (0, 1),
            Facing::Left => (-1, 0),
            Facing::Right => (1, 0),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PlayerState {
    pub name: String,
    pub sprite: String,
    pub level: u32,
    /// 距離下一級累積的經驗值。
    pub exp: i64,
    pub hp: i64,
    pub max_hp: i64,
    /// 不含裝備的攻擊與防禦。
    pub attack: i64,
    pub defense: i64,
    pub gold: i64,
    #[serde(default)]
    pub weapon: Option<String>,
    #[serde(default)]
    pub armor: Option<String>,
    /// 其他裝備欄位（issue #55）：shield、head、accessory → 道具 ID。武器與身體仍用 weapon、armor。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub gear: BTreeMap<String, String>,
    /// v2 起才有；舊存檔讀進來是 0，載入時會依專案設定補上。
    #[serde(default)]
    pub mp: i64,
    #[serde(default)]
    pub max_mp: i64,
    /// 戰鬥中的狀態異常；戰鬥結束就清空，所以不寫進存檔。
    #[serde(skip)]
    pub status: Vec<crate::battle::Affliction>,
}

/// 隊伍裡的夥伴：project.json companions 的 ID 加上自己的狀態。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Member {
    pub id: String,
    #[serde(flatten)]
    pub stats: PlayerState,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct InstanceState {
    /// 寶箱已開、門已解鎖、一次性腳本已執行。
    pub used: bool,
    /// 過場走位後的新位置（v0.8.8）；沒有就在地圖原本的位置。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pos: Option<(i32, i32)>,
    /// 過場轉向後面向的方向。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face: Option<Facing>,
    /// 巡邏走到路線的第幾步（issue #47）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct QuestProgress {
    pub state: QuestState,
    /// 擊倒數（鍵為怪物 ID）與交談（鍵為 talk:NPC ID）。
    #[serde(default)]
    pub counters: BTreeMap<String, u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SaveState {
    pub version: u32,
    pub map: String,
    pub x: i32,
    pub y: i32,
    pub facing: Facing,
    pub player: PlayerState,
    pub inventory: BTreeMap<String, u32>,
    pub flags: BTreeMap<String, FlagValue>,
    pub instances: BTreeMap<String, InstanceState>,
    pub quests: BTreeMap<String, QuestProgress>,
    #[serde(default)]
    pub play_seconds: f64,
    #[serde(default)]
    pub steps: u64,
    #[serde(default)]
    pub battles_won: u32,
    /// 主角以外的隊員（v2）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub party: Vec<Member>,
    /// 正在坐的載具 ID（v0.8.8）；坐著時載具跟著主角。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub riding: Option<String>,
    /// 倒數中的計時器（issue #65）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timer: Option<TimerState>,
    /// tint 指令設的色調（issue #48）；沒有時用地圖自己的 tint。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tint: Option<String>,
    /// weather 指令設的天氣與當時的地圖；換地圖就失效。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weather: Option<(String, rpg_schema::model::WeatherKind)>,
    /// 畫面上的圖片與標題卡（issue #49），鍵是圖片欄位 id。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pictures: BTreeMap<String, Picture>,
}

/// 一張顯示中的圖片（或標題卡）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Picture {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    pub x: f32,
    pub y: f32,
    pub scale: f32,
    pub opacity: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fit: Option<rpg_schema::model::PictureFit>,
}

/// 計時器：剩下幾秒、時間到要執行的指令。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TimerState {
    pub left: f32,
    pub total: f32,
    pub on_end: Vec<rpg_schema::model::Step>,
}

impl SaveState {
    /// 2：加入 MP 與隊伍（舊的 1 版存檔照樣能讀）。
    pub const VERSION: u32 = 2;

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn from_json(text: &str) -> Result<SaveState, String> {
        serde_json::from_str(text).map_err(|e| format!("存檔格式錯誤：{e}"))
    }
}
