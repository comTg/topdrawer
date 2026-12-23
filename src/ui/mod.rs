//! GPUI 视图：面板和三栏。只读写 `app/` 里的状态。

mod panel;

use gpui::{App, Entity};

use crate::app::AppState;

pub fn init(state: &Entity<AppState>, cx: &mut App) {
    panel::init(state, cx);
}
