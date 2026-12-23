//! 平台接口（trait）。其他模块只依赖这里，不直接碰 AppKit。

mod macos;

use std::{path::Path, time::Instant};

use futures::channel::mpsc::UnboundedSender;
use gpui::{DisplayId, Image, Window};

/// 平台层发给应用的事件。
#[derive(Clone, Copy, Debug)]
pub enum PlatformEvent {
    TogglePanel {
        at: Instant,
    },
    /// 已经打开时什么都不用做。
    OpenPanel {
        at: Instant,
    },
    ClosePanel,
    ClearClipboardHistory,
    Quit,
}

pub type EventSender = UnboundedSender<PlatformEvent>;

/// 全局快捷键、顶端滚动、拖着文件到顶端。存活期间有效。
pub trait Trigger: Sized {
    fn start(events: EventSender) -> anyhow::Result<Self>;
}

/// 菜单栏图标和菜单。存活期间有效。
pub trait StatusItem: Sized {
    fn install(events: EventSender) -> anyhow::Result<Self>;
}

/// 剪贴板没有变更通知，只能隔一会儿问一次。读写内容用 GPUI 的接口。
pub trait ClipboardWatcher {
    /// 自上次调用以来有没有变过。启动前就在剪贴板里的不算：用户可能刚把它从历史里删掉。
    fn changed(&mut self) -> bool;
    /// 来源声明了「别保存这份内容」，密码管理器会这样做。
    fn is_private(&self) -> bool;
}

/// 系统的文件操作。会在后台线程上调用。
pub trait FileOps: Send + Sync {
    /// 复制文件或整个文件夹，`to` 不能已经存在。
    fn copy(&self, from: &Path, to: &Path) -> anyhow::Result<()>;
    /// 移到废纸篓。
    fn trash(&self, path: &Path) -> anyhow::Result<()>;
    /// 访达里显示的那个图标。
    fn icon(&self, path: &Path) -> Option<Image>;
}

/// GPUI 做不到的窗口调整。
pub trait PanelWindow {
    /// 鼠标所在的屏幕。面板没打开时 GPUI 拿不到鼠标位置，只能问系统。
    fn display_under_pointer() -> Option<DisplayId>;
    /// 去掉系统给窗口加的圆角、阴影和出现动画，这些由面板内容自己画。
    fn strip_chrome(window: &Window) -> anyhow::Result<()>;
    /// 打开面板窗口之前调用，撤销上次 [`PanelWindow::return_focus`] 的隐藏。
    fn unhide();
    /// 面板关掉以后，把焦点还给原来的应用。
    ///
    /// 面板平时不激活本应用，用不着还；但拖文件进来时 GPUI 会强行激活。
    fn return_focus();
}

pub use macos::{MacClipboardWatcher, MacFileOps, MacPanelWindow, MacStatusItem, MacTrigger};
