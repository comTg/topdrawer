//! 平台接口的 macOS 实现。`objc2`、`unsafe`、AppKit 调用只出现在这个目录。

mod panel_window;

pub use panel_window::MacPanelWindow;
