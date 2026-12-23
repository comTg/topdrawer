//! GPUI 视图：面板和三栏。只读写 `app/` 里的状态。

mod drag;
mod panel;
mod panes;
mod settings;
#[cfg(test)]
mod tests;
mod theme;

use gpui::{App, Entity};

pub use settings::open as open_settings;

use crate::{
    app::AppState,
    platform::{MacPanelWindow, PanelWindow},
};

pub fn init(state: &Entity<AppState>, cx: &mut App) {
    gpui_component::init(cx);
    gpui_component::set_locale("zh-CN");
    // 要在组件库之后绑定，才能盖过它的 Tab。
    panel::bind_keys(cx);
    settings::bind_keys(cx);
    panel::init(state, cx);
    // 设置窗口开着时不能还：还焦点靠隐藏整个应用，会把它一起藏掉。
    cx.on_window_closed(|cx, _| {
        if cx.windows().is_empty() {
            MacPanelWindow::return_focus();
        }
    })
    .detach();
}
