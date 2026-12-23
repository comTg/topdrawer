//! GPUI 视图：面板和三栏。只读写 `app/` 里的状态。

mod drag;
mod header;
mod icon;
mod panel;
mod panes;
mod settings;
#[cfg(test)]
mod tests;
mod theme;
mod time;

use gpui::{App, Entity};

pub use settings::open as open_settings;

use crate::{
    app::{AppState, LanguageChanged},
    platform::{MacPanelWindow, PanelWindow},
    text::tr,
};

pub fn init(state: &Entity<AppState>, cx: &mut App) {
    gpui_component::init(cx);
    use_language();
    cx.subscribe(state, |_, _: &LanguageChanged, _| use_language())
        .detach();
    // 要在组件库之后绑定，才能盖过它的 Tab。
    panel::bind_keys(cx);
    settings::bind_keys(cx);
    panel::init(state, cx);
    cx.on_window_closed(|cx, _| return_focus(cx)).detach();
}

/// 组件库自带的文字，比如输入框的右键菜单。
fn use_language() {
    gpui_component::set_locale(tr("zh-CN", "en"));
}

/// 窗口都关掉了，把焦点还给原来的应用。
///
/// 还焦点靠隐藏整个应用，设置窗口还开着时不能还，会把它一起藏掉。
pub fn return_focus(cx: &App) {
    if cx.windows().is_empty() {
        MacPanelWindow::return_focus();
    }
}
