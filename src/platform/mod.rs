//! 平台接口（trait）。其他模块只依赖这里，不直接碰 AppKit。

mod macos;

use std::time::Instant;

use futures::channel::mpsc::UnboundedSender;
use gpui::{DisplayId, Window};

/// 平台层发给应用的事件。
#[derive(Clone, Copy, Debug)]
pub enum PlatformEvent {
    TogglePanel { at: Instant },
    Quit,
}

pub type EventSender = UnboundedSender<PlatformEvent>;

/// 全局快捷键（以后加顶端滚动）。存活期间有效。
pub trait Trigger: Sized {
    fn start(events: EventSender) -> anyhow::Result<Self>;
}

/// 菜单栏图标和菜单。存活期间有效。
pub trait StatusItem: Sized {
    fn install(events: EventSender) -> anyhow::Result<Self>;
}

/// GPUI 做不到的窗口调整。
pub trait PanelWindow {
    /// 鼠标所在的屏幕。面板没打开时 GPUI 拿不到鼠标位置，只能问系统。
    fn display_under_pointer() -> Option<DisplayId>;
    /// 去掉系统给窗口加的圆角、阴影和出现动画，这些由面板内容自己画。
    fn strip_chrome(window: &Window) -> anyhow::Result<()>;
}

pub use macos::{MacPanelWindow, MacStatusItem, MacTrigger};
