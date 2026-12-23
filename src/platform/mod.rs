//! 平台接口（trait）。其他模块只依赖这里，不直接碰 AppKit。

mod macos;

use gpui::DisplayId;

/// GPUI 做不到的窗口调整。
pub trait PanelWindow {
    /// 鼠标所在的屏幕。面板没打开时 GPUI 拿不到鼠标位置，只能问系统。
    fn display_under_pointer(&self) -> Option<DisplayId>;
}

pub fn panel_window() -> impl PanelWindow {
    macos::MacPanelWindow
}
