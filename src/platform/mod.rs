//! 平台接口（trait）。其他模块只依赖这里，不直接碰 AppKit。

mod macos;

use std::{
    path::{Path, PathBuf},
    time::Instant,
};

use futures::channel::mpsc::UnboundedSender;
use gpui::{DisplayId, Image, Keystroke, Window};

use crate::text::Language;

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
    OpenSettings,
    CheckForUpdates,
    /// 检查更新的窗口都关了。
    UpdateWindowsClosed,
    Quit,
}

pub type EventSender = UnboundedSender<PlatformEvent>;

/// 全局快捷键、顶端滚动、拖着文件到顶端。存活期间有效。
pub trait Trigger {
    /// 换成这个快捷键，`None` 是停用。换不成时旧的也停了，要接着用就再设一次。
    fn set_shortcut(&mut self, shortcut: Option<&Keystroke>) -> anyhow::Result<()>;
}

/// 开机启动。状态归系统管，用户在系统设置里也能改，所以每次都现查。
pub trait LoginItem {
    /// 没打包成 `.app` 时不支持，返回 `None`。
    fn is_enabled(&self) -> Option<bool>;
    fn set_enabled(&self, enabled: bool) -> anyhow::Result<()>;
}

/// 菜单栏图标和菜单。存活期间有效。
pub trait StatusItem: Sized {
    /// `can_update` 为假时，菜单里没有「检查更新」。
    fn install(events: EventSender, shortcut: &Keystroke, can_update: bool)
    -> anyhow::Result<Self>;
    /// 菜单里显示的快捷键。
    fn show_shortcut(&self, shortcut: &Keystroke);
    /// 换了语言，菜单里的文字跟着换。
    fn update_language(&self);
}

/// 剪贴板没有变更通知，只能隔一会儿问一次。读写内容用 GPUI 的接口。
pub trait ClipboardWatcher {
    /// 自上次调用以来有没有变过。启动前就在剪贴板里的不算：用户可能刚把它从历史里删掉。
    fn changed(&mut self) -> bool;
    /// 来源声明了「别保存这份内容」，密码管理器会这样做。
    fn is_private(&self) -> bool;
    /// 刚才是在哪个应用里复制的，`.app` 的路径。系统不记这个，取的是现在最前面的应用。
    fn source(&self) -> Option<PathBuf>;
}

/// 系统的文件操作。会在后台线程上调用。
pub trait FileOps: Send + Sync {
    /// 复制文件或整个文件夹，`to` 不能已经存在。
    fn copy(&self, from: &Path, to: &Path) -> anyhow::Result<()>;
    /// 移到废纸篓。
    fn trash(&self, path: &Path) -> anyhow::Result<()>;
    /// 访达里显示的那个图标，文件和应用都行。`points` 是在界面上的边长。
    fn icon(&self, path: &Path, points: f32) -> Option<Image>;
}

/// 自动更新。存活期间定时检查，发现新版会自己弹窗口。
pub trait Updater {
    /// 马上检查一次，有没有新版都告诉用户。
    fn check(&self);
}

/// 界面语言。用户在系统设置里也能给单个应用指定，是同一个值，所以每次都现查。
pub trait LanguageSetting {
    /// 给本应用指定的，`None` 是跟随系统。
    fn chosen(&self) -> Option<Language>;
    /// 现在该用哪种。
    fn preferred(&self) -> Language;
    fn choose(&self, language: Option<Language>);
}

/// GPUI 做不到的窗口调整。
pub trait PanelWindow {
    /// 鼠标所在的屏幕。面板没打开时 GPUI 拿不到鼠标位置，只能问系统。
    fn display_under_pointer() -> Option<DisplayId>;
    /// 去掉系统给窗口加的圆角、阴影和出现动画。
    fn strip_chrome(window: &Window) -> anyhow::Result<()>;
    /// 开关系统阴影。它按窗口现在的内容算形状，内容变了要再开一次。
    fn set_shadow(window: &Window, visible: bool) -> anyhow::Result<()>;
    /// 打开面板窗口之前调用，撤销上次 [`PanelWindow::return_focus`] 的隐藏。
    fn unhide();
    /// 窗口都关掉以后，把焦点还给原来的应用。
    ///
    /// 面板平时不激活本应用，用不着还；但拖文件进来时 GPUI 会强行激活。
    /// 更新窗口还开着就不还，那是系统开的，GPUI 不知道。
    fn return_focus();
}

pub use macos::{
    MacClipboardWatcher, MacFileOps, MacLanguage, MacLoginItem, MacPanelWindow, MacStatusItem,
    MacTrigger, MacUpdater,
};
