//! 每栏的标题栏。当前栏的标题更深，按键会作用在它上面。

use gpui::{Context, Div, Entity, FontWeight, MouseButton, div, prelude::*, px};
use gpui_component::{
    Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    input::{Input, InputState},
};

use super::{panel::PanelView, theme::Theme};
use crate::app::{AppState, PaneKind};

const HEIGHT: f32 = 34.;
const ICON_SIZE: f32 = 15.;
/// 搜索框里的按键另有一套，见 `panel::bind_keys`。
pub(super) const SEARCH_CONTEXT: &str = "Search";

macro_rules! icon {
    ($name:literal) => {
        Icon::default().data(include_bytes!(concat!(
            "../../assets/icons/",
            $name,
            ".svg"
        )))
    };
}

pub fn render(
    kind: PaneKind,
    focused: bool,
    search: Option<&Entity<InputState>>,
    theme: Theme,
    cx: &Context<PanelView>,
) -> Div {
    let header = div()
        .flex_none()
        .h(px(HEIGHT))
        .pl_4()
        .pr(px(6.))
        .flex()
        .items_center()
        .gap_2()
        .bg(theme.header)
        .border_b_1()
        .border_color(theme.divider)
        .text_color(if focused { theme.text } else { theme.dim });
    let button = |id, icon: Icon, name| {
        Button::new(id)
            .ghost()
            .small()
            .icon(icon.size(px(ICON_SIZE)))
            .text_color(theme.dim)
            .tooltip(name)
            .debug_selector(move || String::from(id))
    };

    if let (PaneKind::Clipboard, Some(search)) = (kind, search) {
        return header
            .key_context(SEARCH_CONTEXT)
            .child(icon!("search").size(px(ICON_SIZE)))
            .child(
                Input::new(search)
                    .appearance(false)
                    .aria_label("搜索剪贴板")
                    .px_0()
                    .flex_1()
                    .text_size(px(13.)),
            )
            .child(
                button("close-search", icon!("x"), "退出搜索")
                    .on_click(cx.listener(|this, _, _, cx| this.close_search(cx))),
            );
    }

    let (icon, title) = match kind {
        PaneKind::Clipboard => (icon!("clipboard"), "剪贴板"),
        PaneKind::Files => (icon!("inbox"), "文件"),
        PaneKind::Notes => (icon!("pencil-line"), "笔记"),
    };
    let button = match kind {
        PaneKind::Clipboard => button("search", icon!("search"), "搜索")
            .on_click(cx.listener(|this, _, window, cx| this.open_search(window, cx))),
        PaneKind::Files => button("open-shelf", icon!("folder-open"), "在访达中打开").on_click(
            cx.listener(|this, _, _, cx| this.state().update(cx, |state, cx| state.open_shelf(cx))),
        ),
        PaneKind::Notes => button("settings", icon!("settings"), "设置")
            // 齿轮只是放在这一栏，点它不该把焦点切过来。
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _, _, cx| {
                let state = this.state().clone();
                state.update(cx, AppState::dismiss_panel);
                cx.defer(move |cx| super::open_settings(&state, cx));
            })),
    };
    header
        .child(icon.size(px(ICON_SIZE)))
        .child(
            div()
                .flex_1()
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
        .child(button)
}
