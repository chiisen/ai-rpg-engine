//! 網頁版的存檔位置：瀏覽器的 localStorage（同一台電腦、同一個瀏覽器、同一個網址才讀得到）。
//!
//! JS 那一半在 web/index.html 的 `rpg_storage` 外掛：wasm 用指標與長度把字串傳過去，
//! 讀的時候先問長度，再請 JS 把內容複製進 wasm 的記憶體。

#[cfg(target_arch = "wasm32")]
extern "C" {
    fn rpg_storage_set(key: *const u8, key_len: u32, val: *const u8, val_len: u32);
    /// 沒有這個鍵回傳 -1。
    fn rpg_storage_len(key: *const u8, key_len: u32) -> i32;
    fn rpg_storage_get(key: *const u8, key_len: u32, buf: *mut u8, buf_len: u32);
}

/// 讀出鍵的內容。
#[cfg(target_arch = "wasm32")]
pub fn get(key: &str) -> Option<String> {
    // 安全：指標與長度都來自同一個 &str／Vec，呼叫期間有效；JS 只在這段範圍內讀寫。
    let n = unsafe { rpg_storage_len(key.as_ptr(), key.len() as u32) };
    if n < 0 {
        return None;
    }
    let mut buf = vec![0u8; n as usize];
    unsafe { rpg_storage_get(key.as_ptr(), key.len() as u32, buf.as_mut_ptr(), n as u32) };
    String::from_utf8(buf).ok()
}

/// 寫入鍵的內容。
#[cfg(target_arch = "wasm32")]
pub fn set(key: &str, value: &str) {
    // 安全：同上。
    unsafe {
        rpg_storage_set(
            key.as_ptr(),
            key.len() as u32,
            value.as_ptr(),
            value.len() as u32,
        )
    };
}
