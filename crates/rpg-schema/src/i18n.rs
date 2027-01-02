//! 多語系。
//!
//! 原文（專案資料與引擎介面都是用專案的語言寫的，內建是繁體中文）在畫面顯示前才翻譯：
//! - 整句完全相同就直接換成譯文；
//! - 含 `{}`、`{名稱}` 的句子是樣板：例如「獲得了【{}】」可以比對「獲得了【鐵劍】」，
//!   比對出來的「鐵劍」再翻譯一次，填進譯文樣板「Got [{}].」。
//!
//! 引擎介面的英文內建在這裡；專案內容的翻譯放在 `locales/{語言}.json`（原文 → 譯文）。
//! 這樣引擎和 AI 都只要照原本的方式寫中文，翻譯是另一張表，漏翻也能被驗證抓出來。

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use crate::project::Project;

/// 原文語言（沒有翻譯表）。
pub const SOURCE_LANG: &str = "zh-tw";

/// 遊戲中可以切換的語言：（代碼，顯示名稱）。
pub const LANGUAGES: &[(&str, &str)] = &[("zh-tw", "繁體中文"), ("en", "English")];

/// 語言代碼格式：小寫英文字母與連字號，例如 en、ja、zh-tw。
pub fn valid_lang(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 10
        && s.chars().all(|c| c.is_ascii_lowercase() || c == '-')
        && !s.starts_with('-')
}

/// 引擎介面的英文（播放器的選單、提示，以及 rpg-core 產生的系統訊息與戰鬥訊息）。
pub const ENGINE_EN: &[(&str, &str)] = &[
    // 標題與共通
    ("新遊戲", "New Game"),
    ("繼續遊戲", "Continue"),
    ("語言：{}", "Language: {}"),
    ("方向鍵選擇　Enter／Space 確定", "Arrows: select   Enter/Space: confirm"),
    ("AI 優先 RPG 引擎　v{}", "AI-first RPG engine  v{}"),
    ("▶ {}", "▶ {}"),
    ("{}  Lv {}", "{}  Lv {}"),
    ("{}（{}）　{}", "{} ({})  {}"),
    ("{}　×{}", "{}  ×{}"),
    // 探索畫面
    ("金 {}", "Gold {}"),
    ("目標完成，回去回報！", "Objective done. Go back and report!"),
    ("A 調查／對話　B 選單", "A: talk/examine   B: menu"),
    (
        "方向鍵／滑鼠 移動　Space 調查　Esc 選單　Tab 設定（存檔、音效）",
        "Arrows/mouse: move   Space: examine   Esc: menu   Tab: settings (save, sound)",
    ),
    ("打倒{} {}/{}", "Defeat {} {}/{}"),
    ("收集{} {}/{}", "Collect {} {}/{}"),
    ("和{}交談 {}/{}", "Talk to {} {}/{}"),
    // 選單
    ("等級　{}", "Level  {}"),
    ("攻擊　{}", "Attack  {}"),
    ("防禦　{}", "Defense  {}"),
    ("經驗　{}/{}", "EXP  {}/{}"),
    ("金錢　{}", "Gold  {}"),
    ("武器　{}", "Weapon  {}"),
    ("防具　{}", "Armor  {}"),
    ("（無）", "(none)"),
    ("道具", "Items"),
    ("（空）", "(empty)"),
    ("【裝備中】", "[equipped]"),
    ("【{}裝備中】", "[equipped: {}]"),
    ("任務", "Quests"),
    ("目前沒有任務。和村裡的人說說話吧。", "No quests yet. Try talking to people."),
    ("↑↓ 選擇　Enter 使用／裝備　Esc 關閉", "↑↓: select   Enter: use/equip   Esc: close"),
    (
        "↑↓ 選擇　←→ 切換隊員　Enter 使用／裝備　Esc 關閉",
        "↑↓: select   ←→: member   Enter: use/equip   Esc: close",
    ),
    ("MP　　{}/{}", "MP  {}/{}"),
    ("技能：", "Skills: "),
    ("{}（MP {}）", "{} (MP {})"),
    ("{} HP {}/{}", "{} HP {}/{}"),
    ("進行中", "In progress"),
    ("可回報", "Ready to report"),
    ("完成", "Done"),
    // 商店
    ("買", "Buy"),
    ("賣", "Sell"),
    ("{} 金", "{} G"),
    ("持有 {}", "Owned {}"),
    ("回復 {} HP", "Restores {} HP"),
    ("攻擊 +{}", "Attack +{}"),
    ("防禦 +{}", "Defense +{}"),
    ("沒有可以賣的東西。", "Nothing to sell."),
    ("今天沒有東西可賣。", "Nothing for sale today."),
    (
        "↑↓ 選擇　←→ 切換買／賣　Enter 確定　Esc 離開",
        "↑↓: select   ←→: buy/sell   Enter: confirm   Esc: leave",
    ),
    ("↑↓ 選擇　Enter 購買　Esc 離開", "↑↓: select   Enter: buy   Esc: leave"),
    // 戰鬥
    ("攻擊", "Attack"),
    ("技能", "Skills"),
    ("逃跑", "Run"),
    ("{}要怎麼做？（{}）", "What will {} do? ({})"),
    ("道具（Esc 返回）", "Items (Esc: back)"),
    ("{}的技能　MP {}（Esc 返回）", "{}'s skills  MP {} (Esc: back)"),
    ("{}出現了！", "{} appeared!"),
    ("沒有可以用的道具。", "No usable items."),
    ("{}還不會任何技能。", "{} doesn't know any skills yet."),
    ("{}攻擊！對{}造成 {} 點傷害。", "{} attacks! {1} takes {2} damage."),
    ("{}使出了{}！對{}造成 {} 點傷害。", "{} used {1}! {2} takes {3} damage."),
    ("{}的 MP 不夠。", "{} doesn't have enough MP."),
    ("大家的 HP 都是滿的。", "Everyone's HP is already full."),
    ("{}使出了{}！回復了 {} HP。", "{} used {1}! Recovered {2} HP."),
    ("{}使出了{}！", "{} used {1}!"),
    ("{}回復了 {} HP。", "{} recovered {} HP."),
    ("{}的攻擊！", "{} attacks!"),
    // 狀態異常、防禦與出招預告（v0.8.8，issue #37）
    ("防禦", "Guard"),
    ("{}擺出防禦架勢。", "{} takes a defensive stance."),
    ("{}醒過來了。", "{} woke up."),
    ("{}沒有中招。", "{} was not affected."),
    ("沒有人中招。", "No one was affected."),
    ("{}中毒了！", "{} was poisoned!"),
    ("{}麻痺了！", "{} was paralyzed!"),
    ("{}睡著了！", "{} fell asleep!"),
    ("{}睡著了，動不了。", "{} is asleep and can't move."),
    ("{}身體麻痺，動不了！", "{} is paralyzed and can't move!"),
    ("{}受到毒的傷害 {} 點。", "{} takes {} poison damage."),
    ("{0}的{1}好了。", "{0} recovered from {1}."),
    ("中毒", "poison"),
    ("麻痺", "paralysis"),
    ("睡眠", "sleep"),
    ("毒", "P"),
    ("麻", "Z"),
    ("眠", "S"),
    ("防", "G"),
    ("下一招：{}", "Next: {}"),
    // 職業與裝備欄位（v0.10.0，issue #55）
    ("要讓{}裝備【{}】嗎？（攻擊 {} → {}、防禦 {} → {}）", "Equip {1} on {}? (ATK {2} → {3}, DEF {4} → {5})"),
    ("要讓{}卸下【{}】嗎？（攻擊 {} → {}、防禦 {} → {}）", "Unequip {1} from {}? (ATK {2} → {3}, DEF {4} → {5})"),
    ("{}不能裝備{}。", "{} can't equip {1}."),
    ("職業　{}", "Class  {}"),
    ("盾　{}", "Shield  {}"),
    ("頭　{}", "Head  {}"),
    ("飾品　{}", "Accessory  {}"),
    // 屬性、會心、閃避、能力增減（v0.10.0，issue #54）
    ("{}攻擊！{}閃開了！", "{} attacks! {1} dodged!"),
    ("{}閃開了！", "{} dodged!"),
    ("會心一擊！", "Critical hit!"),
    ("痛恨一擊！", "A crushing blow!"),
    ("對{}沒有效果。", "It has no effect on {}."),
    ("打中弱點，效果拔群！", "A weak spot! It's super effective!"),
    ("效果不太好……", "It's not very effective..."),
    ("{}的攻擊力提升了！", "{}'s attack rose!"),
    ("{}的攻擊力下降了！", "{}'s attack fell!"),
    ("{}的防禦力提升了！", "{}'s defense rose!"),
    ("{}的防禦力下降了！", "{}'s defense fell!"),
    ("{}的能力變回原樣了。", "{}'s stats returned to normal."),
    ("弱點：{}", "Weak: {}"),
    ("攻↑", "ATK↑"),
    ("攻↓", "ATK↓"),
    ("防↑", "DEF↑"),
    ("防↓", "DEF↓"),
    ("火", "Fire"),
    ("冰", "Ice"),
    ("雷", "Thunder"),
    ("風", "Wind"),
    ("土", "Earth"),
    ("光", "Light"),
    ("暗", "Dark"),
    ("全體", "All"),
    ("回復", "Heal"),
    ("{}沒有需要治療的狀態。", "{} has nothing to cure."),
    ("{}使用了{}，{}解除了。", "{} used {}. Cured {}."),
    ("{}使用了{}，回復 {}，{}解除了。", "{} used {}. Restored {}, cured {}."),
    ("{}使用了{}。", "{} used {}."),
    ("橫拿手機畫面會更大", "Turn your phone sideways for a bigger view"),
    ("行動順序：{}", "Turn order: {}"),
    ("點選項，或用方向鍵和 A 鍵確定", "Tap an option, or use the arrows and A"),
    ("方向鍵選擇　Enter／Space 確定（也可以用滑鼠點）", "Arrow keys to choose, Enter/Space to confirm (or click)"),
    // 點選操作、存檔與下載的提示（issue #103）
    ("選單", "Menu"),
    ("取消", "Cancel"),
    ("防具", "Armor"),
    ("點一下選項", "Tap an option"),
    ("點地面走路　點人物對話　右上角 選單／設定", "Tap the ground to walk, people to talk. Menu/settings: top right"),
    ("↑↓ 選擇　Enter 使用／裝備　←→ 換隊員（也可以用點的）", "↑↓: select   Enter: use/equip   ←→: member   (or click)"),
    ("↑↓ 選擇　Enter 使用／裝備（也可以用點的）", "↑↓: select   Enter: use/equip   (or click)"),
    ("↑↓／點一下 選擇　Enter／再點一下 確定　←→ 買／賣", "↑↓/click: select   Enter/click again: OK   ←→: buy/sell"),
    ("↑↓／點一下 選擇　Enter／再點一下 購買", "↑↓/click: select   Enter/click again: buy"),
    ("↑↓／點數字上下半 改數字　←→ 換位", "↑↓/click top or bottom half: change digit   ←→: move"),
    ("滑鼠或手機點一下：走過去、調查、選選項；點地圖邊走到下一區", "Click/tap: walk, examine, choose; map edge: next area"),
    ("Esc／X／右鍵或右上角「選單」：選單、取消", "Esc / X / right-click or Menu (top right): menu, cancel"),
    ("圖片下載中 {}/{}", "Loading images {}/{}"),
    ("已存檔（存在這個瀏覽器，F9 讀檔）", "Saved in this browser (F9 to load)"),
    ("找不到存檔", "No save found"),
    ("最新存檔壞了，已讀取備份", "The latest save was damaged. Loaded the backup"),
    ("已讀取存檔（自動修正了一些地方）", "Save loaded (some problems were fixed)"),
    ("遊戲狀態異常，為了保護存檔沒有寫入（可按 F12 回報）", "the game state is broken, so the old save was kept (F12 to report)"),
    ("瀏覽器不讓網頁存資料（可能是無痕模式或空間不足）", "the browser blocked saving (private mode or no space?)"),
    // 輸入名字與數字（v0.10.0，issue #59）
    ("請輸入名字", "Enter a name"),
    ("最多 {} 個字　鍵盤可以直接打字，Backspace 刪字", "Up to {} characters. Type on the keyboard; Backspace deletes."),
    ("刪除", "Delete"),
    ("確定", "OK"),
    ("請輸入數字", "Enter a number"),
    ("↑↓ 改數字　←→ 換位　Enter 確定　Esc 取消", "Up/Down: change digit  Left/Right: move  Enter: OK  Esc: cancel"),
    // 變數與共用事件（v0.10.0，issue #45、#46）
    ("指令太多，可能有無限迴圈，已停止。", "Too many commands; this may be an endless loop, so it was stopped."),
    // 戰術格子戰鬥（v0.9.0，issue #43）
    ("旁邊沒有敵人，先移動到敵人旁邊。", "No enemy is next to you. Move beside one first."),
    ("距離內沒有敵人。", "No enemy is in range."),
    ("{}靠近了。", "{} moves closer."),
    ("輪到{}移動", "{}'s move"),
    ("方向鍵：選格子", "Arrows: pick a square"),
    ("Enter：走到這裡", "Enter: move here"),
    ("Esc：回原位", "Esc: go back"),
    ("滑鼠：點格子走過去，右鍵返回", "Mouse: click a square, right-click to go back"),
    ("樹林：減傷　藍格：走得到", "Woods cut damage. Blue: reachable"),
    ("{}要走到哪裡？（最多 {} 步）", "Where should {} go? (up to {} steps)"),
    ("{}要怎麼做？（Esc 重新移動）", "What will {} do? (Esc to move again)"),
    // 載具（v0.9.0，issue #42）
    ("{}不能離開這張地圖。", "The {} can't leave this map."),
    ("離開了{}。", "Got off the {}."),
    ("現在還不能使用{}。", "You can't use the {} yet."),
    ("坐上了{}。", "Got on the {}."),
    // 一次對多隻怪（v0.8.8，issue #38）
    ("{}要怎麼做？", "What will {} do?"),
    ("要打哪一隻？　{}", "Which target?  {}"),
    ("←→ 選擇　Enter 確定　Esc 返回", "←→ choose   Enter: confirm   Esc: back"),

    ("{}受到 {} 點傷害。", "{} takes {} damage."),
    ("隊伍全滅了……", "The whole party has fallen..."),
    ("{}學會了【{}】！", "{} learned [{}]!"),
    ("這場戰鬥無法逃跑！", "You can't run from this battle!"),
    ("順利逃走了。", "Got away safely."),
    ("逃跑失敗！", "Couldn't escape!"),
    ("{}倒下了……", "{} collapsed..."),
    ("打倒了{}！", "Defeated {}!"),
    ("獲得 {} 經驗值、{} 金幣。", "Gained {} EXP and {} gold."),
    ("{}掉下了【{}】。", "{} dropped [{}]."),
    ("{}升到了 {} 級！", "{} reached level {}!"),
    // 系統訊息（rpg-core）
    ("前面過不去。", "You can't go that way."),
    ("門鎖住了。需要【{}】。", "The door is locked. You need [{}]."),
    ("用掉了【{}】，門打開了。", "Used [{}]. The door opened."),
    ("寶箱是空的。", "The chest is empty."),
    ("獲得了【{}】", "Got [{}]"),
    ("獲得了【{}】和 {} 金幣", "Got [{}] and {} gold"),
    ("獲得了【{}】×{}", "Got [{}] ×{}"),
    ("商人", "Merchant"),
    ("旅館老闆", "Innkeeper"),
    (
        "歡迎光臨！住一晚 {} 金幣，HP 和 MP 會全部恢復。要休息嗎？（你有 {} 金幣）",
        "Welcome! A night costs {} gold and fully restores HP and MP. Will you stay? (You have {} gold)",
    ),
    ("住一晚", "Stay the night"),
    ("不用了", "No thanks"),
    (
        "藍色的水晶發出溫暖的光。要記錄冒險嗎？（HP 也會恢復）",
        "The blue crystal glows warmly. Save your adventure? (HP is restored too)",
    ),
    (
        "藍色的水晶發出溫暖的光。要記錄冒險嗎？",
        "The blue crystal glows warmly. Save your adventure?",
    ),
    ("記錄冒險", "Save"),
    ("離開", "Leave"),
    ("任務進行中：{}", "Quest in progress: {}"),
    ("{}看著你。", "{} looks at you."),
    ("接下任務：{}", "Quest accepted: {}"),
    ("任務完成：{}", "Quest complete: {}"),
    ("獲得 {} 金幣", "Got {} gold"),
    ("任務目標完成：{}（回去找委託人）", "Objective complete: {} (go back to the quest giver)"),
    ("金幣不夠。", "Not enough gold."),
    ("要用 {} 金幣買【{}】嗎？（持有 {}）", "Buy [{1}] for {0} gold? (owned: {2})"),
    ("要以 {} 金幣賣掉【{}】嗎？（持有 {}）", "Sell [{1}] for {0} gold? (owned: {2})"),
    ("要讓{}裝備【{}】嗎？", "Equip [{1}] on {0}?"),
    ("要讓{}卸下【{}】嗎？", "Unequip [{1}] from {0}?"),
    ("要對{}使用【{}】嗎？", "Use [{1}] on {0}?"),
    ("要用 {} 金幣住一晚嗎？（你有 {} 金幣）", "Stay the night for {} gold? (You have {} gold)"),
    ("確定要記錄冒險嗎？之前的紀錄會被取代。", "Record your adventure? The previous record will be replaced."),
    ("要存檔嗎？之前的存檔會被取代。", "Save the game? The previous save will be replaced."),
    ("要讀取存檔嗎？還沒存檔的進度會不見。", "Load the save? Unsaved progress will be lost."),
    ("是", "Yes"),
    ("否", "No"),
    ("好好睡了一覺，HP 和 MP 全部恢復了！", "You slept well. HP and MP fully restored!"),
    ("{}加入了隊伍！", "{} joined the party!"),
    ("{}離開了隊伍。", "{} left the party."),
    ("買了【{}】。（持有 {}）", "Bought [{}]. (owned: {})"),
    ("裝備中的東西不能賣。", "You can't sell equipped items."),
    ("賣掉了【{}】，得到 {} 金幣。（持有 {}）", "Sold [{}] for {} gold. (owned: {})"),
    ("{}的 HP 已經是滿的。", "{}'s HP is already full."),
    ("{}的 MP 已經是滿的。", "{}'s MP is already full."),
    ("{}倒下了，用不了。", "{} is down and can't use it."),
    ("{}使用了{}，回復 {}。", "{} used {}. Restored {}."),
    ("{}由{}裝備中。", "{} is equipped by {}."),
    ("{}卸下了{}。", "{} unequipped {}."),
    ("{}裝備了{}！", "{} equipped {}!"),
    ("回復 {} MP", "Restores {} MP"),
    ("戰鬥中不能換裝備。", "You can't change equipment in battle."),
    ("{}現在用不到。", "{} can't be used now."),
    ("你被救回了村子，金錢少了一半……", "You were carried back to the village and lost half your gold..."),
    // 播放器提示
    ("已套用變更", "Changes applied"),
    ("現在不能存檔", "You can't save right now"),
    ("已存檔（F9 讀檔）", "Saved (F9 to load)"),
    ("存檔失敗：{}", "Save failed: {}"),
    ("已存除錯快照：{}", "Debug snapshot saved: {}"),
    ("除錯快照寫入失敗", "Couldn't write the debug snapshot"),
    ("最新存檔壞了，已讀取備份 {}", "The latest save was damaged; loaded backup {}"),
    ("已讀取存檔（自動修正 {} 處，見記錄檔）", "Save loaded ({} fixes applied, see the log)"),
    ("已讀取存檔", "Save loaded"),
    ("圖片：平滑放大", "Graphics: smooth"),
    ("圖片：原始像素", "Graphics: pixel"),
    ("已靜音（M 恢復）", "Muted (M to unmute)"),
    ("設定", "Settings"),
    ("系統", "System"),
    ("存檔", "Save"),
    ("讀檔", "Load"),
    ("音效", "Sound effects"),
    ("背景音樂", "Music"),
    ("畫面", "Graphics"),
    ("平滑", "Smooth"),
    ("像素", "Pixel"),
    ("效能面板", "Performance panel"),
    ("存除錯快照", "Save debug snapshot"),
    ("按鍵說明", "Controls"),
    ("關閉", "Close"),
    ("開", "On"),
    ("關", "Off"),
    ("↑↓ 選擇　Enter／點一下 切換　Esc 關閉", "Up/Down: select   Enter/click: toggle   Esc: close"),
    ("按任意鍵關閉", "Press any key to close"),
    ("任務完成！", "Quest Complete!"),
    ("按任意鍵繼續", "Press any key to continue"),
    ("經驗值 +{}", "EXP +{}"),
    ("金幣 +{}", "Gold +{}"),
    ("【{}】×{}", "[{}] x{}"),
    ("方向鍵／WASD：移動", "Arrows/WASD: move"),
    ("滑鼠點擊：走過去、調查、對話下一句", "Mouse click: walk, examine, next line"),
    ("Space／Enter／Z：調查、確定", "Space/Enter/Z: examine, confirm"),
    ("Esc／X：選單、取消", "Esc/X: menu, cancel"),
    ("Tab 或右上角「設定」：系統選單（存檔、音效）", "Tab or Settings (top right): system menu (save, sound)"),
    ("F5／F9：存檔、讀檔（Windows 版）", "F5/F9: save, load (Windows)"),
    ("M：靜音", "M: mute"),
    ("Shift+F2：平滑畫面　Shift+F3：效能面板", "Shift+F2: smooth graphics   Shift+F3: performance panel"),
    ("Shift+F12：存除錯快照", "Shift+F12: save debug snapshot"),
    ("已開啟聲音", "Sound on"),
    ("冒險已記錄（下次可從標題畫面繼續）", "Adventure saved (continue from the title screen)"),
    ("選擇要存檔的欄位", "Choose a slot to save to"),
    ("選擇要讀取的存檔", "Choose a save to load"),
    ("自動存檔", "Autosave"),
    ("存檔 {}", "Save {}"),
    ("（空）", "(empty)"),
    ("這一格沒有存檔", "This slot is empty"),
    ("要覆蓋存檔 {} 嗎？", "Overwrite save {}?"),
    ("已存到存檔 {}", "Saved to slot {}"),
    ("遊戲結束", "Game Over"),
    ("光影效果", "Lighting"),
    ("方向鍵／WASD：移動（按住 Shift 衝刺）", "Arrows/WASD: move (hold Shift to dash)"),
    ("手把：十字鍵／左類比移動，A／✕ 確定，B／○ 取消", "Gamepad: D-pad/left stick to move, A/✕ confirm, B/○ cancel"),
    ("手把：Start／Options 系統選單，按住 X／□ 或 RT／R2 衝刺", "Gamepad: Start/Options: system menu, hold X/□ or RT/R2: dash"),
    ("十字鍵 移動　A 調查　B 選單　Start 設定　按住 X 衝刺", "D-pad move   A examine   B menu   Start settings   hold X dash"),
    ("讀取存檔", "Load a save"),
    ("回到標題", "Back to title"),
    ("製作", "Credits"),
    ("素材", "Assets"),
    ("引擎", "Engine"),
    ("謝謝遊玩", "Thanks for playing"),
    ("Kenney（CC0）", "Kenney (CC0)"),
    ("ArMM1998「Zelda-like tilesets and sprites」（CC0）", "ArMM1998, Zelda-like tilesets and sprites (CC0)"),
    ("LPC Revised（OGA-BY 3.0，作者見素材作者檔）", "LPC Revised (OGA-BY 3.0; authors in the asset credits file)"),
    ("字型：Noto Sans TC（SIL OFL 1.1）", "Font: Noto Sans TC (SIL OFL 1.1)"),
    ("網頁版不能存檔，請用 Windows 版", "The web version can't save; use the Windows version"),
    (
        "遊戲狀態異常，為了保護存檔沒有寫入（見記錄檔，可按 F12 回報）",
        "The game state looks wrong, so the save was not written to protect it (see the log; press F12 to report)",
    ),
    ("專案有錯誤，畫面繼續使用上一版資料：", "The project has errors; still showing the previous version:"),
    ("等待專案修正……（存檔後會自動重新載入）", "Waiting for the project to be fixed... (reloads automatically on save)"),
];

/// 一個樣板：原文切成「文字、空位、文字……」。
struct Template {
    /// 文字片段，數量是空位數 + 1。
    lits: Vec<String>,
    /// 每個空位的名稱（`{}` 依序給 0、1、2…）。
    names: Vec<String>,
    target: String,
}

fn parse_template(src: &str) -> Option<(Vec<String>, Vec<String>)> {
    let mut lits = vec![String::new()];
    let mut names = Vec::new();
    let mut chars = src.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '{' {
            let mut name = String::new();
            let mut closed = false;
            for d in chars.by_ref() {
                if d == '}' {
                    closed = true;
                    break;
                }
                name.push(d);
            }
            if !closed || name.contains(char::is_whitespace) {
                return None;
            }
            // 文字控制碼（{color:red}、{/color}、{icon:…}…）是原文的一部分，不是空位
            let is_code =
                name.starts_with('/') || (name.contains(':') && !name.starts_with("var:"));
            if is_code {
                if let Some(l) = lits.last_mut() {
                    l.push('{');
                    l.push_str(&name);
                    l.push('}');
                }
                continue;
            }
            if name.is_empty() {
                name = names.len().to_string();
            }
            names.push(name);
            lits.push(String::new());
        } else if let Some(l) = lits.last_mut() {
            l.push(c);
        }
    }
    (!names.is_empty()).then_some((lits, names))
}

impl Template {
    /// 比對原文，成功就回傳每個空位抓到的字。
    fn capture<'a>(&self, s: &'a str) -> Option<Vec<&'a str>> {
        let mut rest = s.strip_prefix(self.lits[0].as_str())?;
        let mut out = Vec::with_capacity(self.names.len());
        for (i, lit) in self.lits.iter().enumerate().skip(1) {
            let last = i == self.lits.len() - 1;
            if last {
                let cap = rest.strip_suffix(lit.as_str())?;
                out.push(cap);
                rest = "";
            } else {
                if lit.is_empty() {
                    return None; // 兩個空位相連無法判斷界線
                }
                let at = rest.find(lit.as_str())?;
                out.push(&rest[..at]);
                rest = &rest[at + lit.len()..];
            }
        }
        if !rest.is_empty() || out.iter().any(|c| c.is_empty()) {
            return None;
        }
        Some(out)
    }

    fn fill(&self, caps: &[String]) -> String {
        let mut out = String::new();
        let mut seq = 0usize;
        let mut chars = self.target.chars().peekable();
        while let Some(c) = chars.next() {
            if c != '{' {
                out.push(c);
                continue;
            }
            let mut name = String::new();
            let mut closed = false;
            for d in chars.by_ref() {
                if d == '}' {
                    closed = true;
                    break;
                }
                name.push(d);
            }
            if !closed {
                out.push('{');
                out.push_str(&name);
                continue;
            }
            let idx = if name.is_empty() {
                seq += 1;
                Some(seq - 1)
            } else if let Ok(n) = name.parse::<usize>() {
                seq = n + 1;
                Some(n)
            } else {
                self.names.iter().position(|x| *x == name)
            };
            match idx.and_then(|i| caps.get(i)) {
                Some(v) => out.push_str(v),
                None => {
                    out.push('{');
                    out.push_str(&name);
                    out.push('}');
                }
            }
        }
        out
    }
}

struct Inner {
    lang: String,
    exact: HashMap<String, String>,
    templates: Vec<Template>,
}

/// 翻譯器：便宜複製（共用同一份表），查過的結果會快取。
#[derive(Clone)]
pub struct Translator {
    inner: Rc<Inner>,
    cache: Rc<RefCell<HashMap<String, String>>>,
}

impl Default for Translator {
    fn default() -> Self {
        Translator::from_pairs(SOURCE_LANG, std::iter::empty())
    }
}

impl Translator {
    /// 依語言建立：引擎內建表（目前有英文）加上專案的 locales/{lang}.json。
    pub fn new(project: Option<&Project>, lang: &str) -> Self {
        let mut pairs: Vec<(String, String)> = Vec::new();
        if lang == "en" {
            pairs.extend(
                ENGINE_EN
                    .iter()
                    .map(|(a, b)| (a.to_string(), b.to_string())),
            );
        }
        if let Some(m) = project.and_then(|p| p.locales.get(lang)) {
            pairs.extend(m.iter().map(|(a, b)| (a.clone(), b.clone())));
        }
        Translator::from_pairs(lang, pairs.into_iter())
    }

    fn from_pairs(lang: &str, pairs: impl Iterator<Item = (String, String)>) -> Self {
        let mut exact = HashMap::new();
        let mut templates = Vec::new();
        for (src, target) in pairs {
            if let Some((lits, names)) = parse_template(&src) {
                templates.retain(|t: &Template| t.lits != lits);
                templates.push(Template {
                    lits,
                    names,
                    target,
                });
            } else {
                exact.insert(src, target);
            }
        }
        // 文字越多的樣板越具體，先比對
        templates.sort_by_key(|t| std::cmp::Reverse(t.lits.iter().map(|l| l.len()).sum::<usize>()));
        Translator {
            inner: Rc::new(Inner {
                lang: lang.to_string(),
                exact,
                templates,
            }),
            cache: Rc::default(),
        }
    }

    pub fn lang(&self) -> &str {
        &self.inner.lang
    }

    /// 沒有任何翻譯（原文語言）。
    pub fn is_identity(&self) -> bool {
        self.inner.exact.is_empty() && self.inner.templates.is_empty()
    }

    /// 翻譯一段要顯示的文字；查不到就原樣回傳。
    pub fn t(&self, s: &str) -> String {
        if self.is_identity() || s.is_ascii() {
            return s.to_string();
        }
        if let Some(v) = self.cache.borrow().get(s) {
            return v.clone();
        }
        let v = self.lookup(s, 0).unwrap_or_else(|| s.to_string());
        let mut c = self.cache.borrow_mut();
        if c.len() > 4096 {
            c.clear();
        }
        c.insert(s.to_string(), v.clone());
        v
    }

    /// 查得到翻譯嗎（驗證漏翻用）。
    pub fn has(&self, s: &str) -> bool {
        s.is_ascii() || self.lookup(s, 0).is_some()
    }

    fn lookup(&self, s: &str, depth: u8) -> Option<String> {
        if let Some(v) = self.inner.exact.get(s) {
            return Some(v.clone());
        }
        if depth > 3 {
            return None;
        }
        for t in &self.inner.templates {
            if let Some(caps) = t.capture(s) {
                let caps: Vec<String> = caps
                    .iter()
                    .map(|c| {
                        if c.is_ascii() {
                            c.to_string()
                        } else {
                            self.lookup(c, depth + 1).unwrap_or_else(|| c.to_string())
                        }
                    })
                    .collect();
                return Some(t.fill(&caps));
            }
        }
        // 同名怪物的編號（史萊姆A、史萊姆B）：翻譯名字後加上字母
        if let Some(last) = s.chars().last().filter(|c| c.is_ascii_uppercase()) {
            let base = &s[..s.len() - 1];
            if !base.is_ascii() {
                if let Some(t) = self.lookup(base, depth + 1) {
                    return Some(format!("{t} {last}"));
                }
            }
        }
        // 用「、」串起來的清單（例如任務的多個目標）：逐項翻譯
        if s.contains('、') {
            let parts: Vec<&str> = s.split('、').collect();
            let tr: Vec<Option<String>> = parts.iter().map(|p| self.lookup(p, depth + 1)).collect();
            if tr.iter().any(Option::is_some) {
                let joined: Vec<String> = parts
                    .iter()
                    .zip(tr)
                    .map(|(p, t)| t.unwrap_or_else(|| p.to_string()))
                    .collect();
                return Some(joined.join(", "));
            }
        }
        None
    }
}

/// 專案裡會顯示給玩家看的文字（需要翻譯的原文）。
pub fn display_strings(p: &Project) -> BTreeSet<String> {
    use serde_json::Value;
    const KEYS: &[&str] = &[
        "title",
        "name",
        "speaker",
        "text",
        "sign",
        "blocked_text",
        "description",
        "label",
    ];
    fn walk(v: &Value, key: Option<&str>, in_lines: bool, out: &mut BTreeSet<String>) {
        match v {
            Value::String(s) => {
                let wanted = in_lines || key.is_some_and(|k| KEYS.contains(&k));
                if wanted && !s.is_ascii() {
                    out.insert(s.clone());
                }
            }
            Value::Array(a) => {
                let lines = key == Some("lines");
                for x in a {
                    walk(x, key, lines, out);
                }
            }
            Value::Object(o) => {
                for (k, x) in o {
                    walk(x, Some(k), false, out);
                }
            }
            _ => {}
        }
    }
    let mut out = BTreeSet::new();
    let tree = serde_json::json!({
        "project": p.config, "maps": p.maps, "dialogues": p.dialogues, "quests": p.quests,
        "items": p.items, "enemies": p.enemies, "skills": p.skills, "encounters": p.encounters,
    });
    walk(&tree, None, false, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tr(pairs: &[(&str, &str)]) -> Translator {
        Translator::from_pairs(
            "en",
            pairs.iter().map(|(a, b)| (a.to_string(), b.to_string())),
        )
    }

    #[test]
    fn exact_and_templates() {
        let t = tr(&[
            ("鐵劍", "Iron Sword"),
            ("獲得了【{}】", "Got [{}]"),
            (
                "{}攻擊！對{}造成 {} 點傷害。",
                "{} attacks! {1} takes {2} damage.",
            ),
            ("勇者", "Hero"),
            ("綠史萊姆", "Green Slime"),
            ("{player}，你來得正好！", "{player}, perfect timing!"),
        ]);
        assert_eq!(t.t("鐵劍"), "Iron Sword");
        assert_eq!(t.t("獲得了【鐵劍】"), "Got [Iron Sword]");
        assert_eq!(
            t.t("勇者攻擊！對綠史萊姆造成 12 點傷害。"),
            "Hero attacks! Green Slime takes 12 damage."
        );
        assert_eq!(t.t("勇者，你來得正好！"), "Hero, perfect timing!");
        assert_eq!(t.t("沒翻到的句子"), "沒翻到的句子");
        assert_eq!(t.t("abc"), "abc");
        assert!(!t.has("沒翻到的句子"));
    }

    #[test]
    fn engine_table_is_well_formed() {
        for (src, dst) in ENGINE_EN {
            let a = parse_template(src).map(|x| x.1.len()).unwrap_or(0);
            let b = dst.matches('{').count();
            assert!(a == 0 || b > 0, "{src} → {dst}");
            assert!(a >= b.min(a), "{src}");
        }
        let t = Translator::new(None, "en");
        assert_eq!(t.t("新遊戲"), "New Game");
        assert_eq!(
            t.t("獲得 30 經驗值、50 金幣。"),
            "Gained 30 EXP and 50 gold."
        );
    }

    #[test]
    fn sample_project_is_fully_translated() {
        let p = crate::template_project(None);
        let t = Translator::new(Some(&p), "en");
        let missing: Vec<_> = display_strings(&p)
            .into_iter()
            .filter(|s| !t.has(s))
            .collect();
        assert!(missing.is_empty(), "範例專案漏翻：{missing:#?}");
    }
}
