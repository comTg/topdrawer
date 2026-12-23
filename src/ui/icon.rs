//! 图标和只有图标的按钮。

use gpui::{Rgba, SharedString, prelude::*, px};
use gpui_component::{
    Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
};

pub(super) const ICON_SIZE: f32 = 15.;
/// 按钮的边长，就是组件库的 `small`。
pub(super) const BUTTON_SIZE: f32 = 24.;

/// `assets/icons/` 里的一个图标。
macro_rules! icon {
    ($name:literal) => {
        gpui_component::Icon::default().data(include_bytes!(concat!(
            "../../assets/icons/",
            $name,
            ".svg"
        )))
    };
}
pub(super) use icon;

/// `id` 同时是测试里找它用的名字，同一时刻只能画一个。
pub(super) fn icon_button(
    id: &'static str,
    icon: Icon,
    name: impl Into<SharedString>,
    color: Rgba,
) -> Button {
    Button::new(id)
        .ghost()
        .small()
        .icon(icon.size(px(ICON_SIZE)))
        .text_color(color)
        .tooltip(name)
        .debug_selector(move || String::from(id))
}
