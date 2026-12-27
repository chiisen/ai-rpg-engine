//! 手把（issue #62）：Xbox／PlayStation 手把的方向、確認、取消、選單與衝刺。
//!
//! Windows 與 macOS 版用 gilrs；網頁版用瀏覽器的 Gamepad API（web/index.html 的
//! `rpg_gamepad` 外掛）。Linux 目前沒有手把（gilrs 在 Linux 要 libudev）。
//! 按鍵位置：A／✕ 確認、B／○ 取消、Start／Options 系統選單、X／□ 或 RB／R1 按住衝刺，
//! 十字鍵或左類比移動。

/// 方向（上下左右）、確認、取消，順序和 PAD_INPUTS 一樣。
pub const UP: u32 = 1;
pub const MENU: u32 = 1 << 6;
pub const DASH: u32 = 1 << 7;
pub const CONNECTED: u32 = 1 << 31;

#[cfg(target_arch = "wasm32")]
extern "C" {
    /// 第一個接上的手把的按鍵（位元同上），沒有手把回傳 0。
    fn rpg_gamepad_state() -> u32;
}

#[derive(Default)]
pub struct Gamepad {
    #[cfg(any(windows, target_os = "macos"))]
    gilrs: Option<gilrs::Gilrs>,
    now: u32,
    prev: u32,
}

impl Gamepad {
    pub fn new() -> Self {
        Gamepad {
            #[cfg(any(windows, target_os = "macos"))]
            gilrs: gilrs::Gilrs::new().ok(),
            ..Default::default()
        }
    }

    /// 每幀呼叫一次。
    pub fn poll(&mut self) {
        self.prev = self.now;
        self.now = self.read();
        if self.now & CONNECTED != 0 && self.prev & CONNECTED == 0 {
            crate::log::line("手把已連接");
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn read(&mut self) -> u32 {
        // 安全：JS 只回傳一個數字。
        unsafe { rpg_gamepad_state() }
    }

    #[cfg(any(windows, target_os = "macos"))]
    fn read(&mut self) -> u32 {
        use gilrs::{Axis, Button};
        let Some(g) = &mut self.gilrs else {
            return 0;
        };
        while g.next_event().is_some() {}
        let Some((_, pad)) = g.gamepads().find(|(_, p)| p.is_connected()) else {
            return 0;
        };
        let x = pad.value(Axis::LeftStickX);
        let y = pad.value(Axis::LeftStickY);
        let mut bits = CONNECTED;
        let mut set = |b: u32, on: bool| {
            if on {
                bits |= b;
            }
        };
        set(1, pad.is_pressed(Button::DPadUp) || y > 0.5);
        set(1 << 1, pad.is_pressed(Button::DPadDown) || y < -0.5);
        set(1 << 2, pad.is_pressed(Button::DPadLeft) || x < -0.5);
        set(1 << 3, pad.is_pressed(Button::DPadRight) || x > 0.5);
        set(1 << 4, pad.is_pressed(Button::South));
        set(1 << 5, pad.is_pressed(Button::East));
        set(MENU, pad.is_pressed(Button::Start));
        set(
            DASH,
            pad.is_pressed(Button::West) || pad.is_pressed(Button::RightTrigger),
        );
        bits
    }

    #[cfg(not(any(windows, target_os = "macos", target_arch = "wasm32")))]
    fn read(&mut self) -> u32 {
        0
    }

    /// 第 i 個按鍵（0～5：上下左右、確認、取消）按著。
    pub fn held(&self, i: usize) -> bool {
        self.now & (UP << i) != 0
    }

    /// 第 i 個按鍵這一幀剛按下。
    pub fn pressed(&self, i: usize) -> bool {
        self.now & (UP << i) != 0 && self.prev & (UP << i) == 0
    }

    pub fn menu_pressed(&self) -> bool {
        self.now & MENU != 0 && self.prev & MENU == 0
    }

    pub fn dash(&self) -> bool {
        self.now & DASH != 0
    }

    pub fn connected(&self) -> bool {
        self.now & CONNECTED != 0
    }
}
