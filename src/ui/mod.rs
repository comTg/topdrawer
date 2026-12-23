//! GPUI 视图：面板和三栏。只读写 `app/` 里的状态。

mod drag;
mod panel;
mod panes;
#[cfg(test)]
mod tests;
mod theme;

use gpui::{App, Entity};

use crate::app::AppState;

pub fn init(state: &Entity<AppState>, cx: &mut App) {
    gpui_component::init(cx);
    gpui_component::set_locale("zh-CN");
    // 要在组件库之后绑定，才能盖过它的 Tab。
    panel::bind_keys(cx);
    panel::init(state, cx);
}
