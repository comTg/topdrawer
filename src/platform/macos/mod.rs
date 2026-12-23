//! 平台接口的 macOS 实现。`objc2`、`unsafe`、AppKit 调用只出现在这个目录。

mod clipboard;
mod file_ops;
mod hotkey;
mod language;
mod login_item;
mod panel_window;
mod screen;
mod status_item;
mod top_edge;
mod trigger;
mod updater;
mod windows;

pub use clipboard::MacClipboardWatcher;
pub use file_ops::MacFileOps;
pub use language::MacLanguage;
pub use login_item::MacLoginItem;
pub use panel_window::MacPanelWindow;
pub use status_item::MacStatusItem;
pub use trigger::MacTrigger;
pub use updater::MacUpdater;
