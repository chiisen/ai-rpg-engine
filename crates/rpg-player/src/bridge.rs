//! 網頁版和網頁上的工具互傳資料（issue #74、#75）。
//!
//! JS 那一半在 web/index.html 的 `rpg_bridge` 外掛：網頁遊樂場（playground.html）或拖放檔案時，
//! 把 `{"mode": "edit" | "load", "files": {路徑: 內容}}` 放進 `window.rpgInbox`；
//! 遊戲每一幀看一次，有就取走。處理完用 `rpg_report` 回報結果（JSON，kind 是 result 或 files），
//! 網頁那邊用 `window.rpgOnReport`（或父頁面的 `rpgOnReport`）接收。

/// 網頁送來的一份專案。
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
#[derive(serde::Deserialize)]
pub struct Inbox {
    /// edit：改目前的專案，保留目前位置；load：換成另一個專案，回到標題畫面；
    /// dump：不改東西，回報目前專案的所有檔案（遊樂場開啟時用）；
    /// tool：在目前的專案上跑一個 rpg-mcp 工具（MCP 工具台），改了專案就換上並回報新的檔案。
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub files: rpg_schema::project::Files,
    /// mode 是 tool 時：要跑的 rpg-mcp 工具和參數（issue #77）。
    #[serde(default)]
    pub tool: String,
    #[serde(default)]
    pub args: serde_json::Value,
}

#[cfg(target_arch = "wasm32")]
extern "C" {
    /// 沒有東西回傳 -1。
    fn rpg_inbox_len() -> i32;
    fn rpg_inbox_take(buf: *mut u8, buf_len: u32);
    fn rpg_report(ptr: *const u8, len: u32);
}

/// 取走網頁送來的資料（沒有就回傳 None）。
#[cfg(target_arch = "wasm32")]
pub fn take() -> Option<String> {
    // 安全：先問長度再配置剛好的緩衝區，JS 只寫這段範圍。
    let n = unsafe { rpg_inbox_len() };
    if n < 0 {
        return None;
    }
    let mut buf = vec![0u8; n as usize];
    unsafe { rpg_inbox_take(buf.as_mut_ptr(), n as u32) };
    String::from_utf8(buf).ok()
}

/// 回報處理結果給網頁。
#[cfg(target_arch = "wasm32")]
pub fn report(v: &serde_json::Value) {
    let text = v.to_string();
    // 安全：指標與長度來自同一個 String，呼叫期間有效。
    unsafe { rpg_report(text.as_ptr(), text.len() as u32) };
}
