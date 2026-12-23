//! 每栏的标题栏。当前栏的标题更深，按键会作用在它上面。

use gpui::{Context, Div, Entity, FontWeight, MouseButton, div, prelude::*, px};
use gpui_component::{
    Icon,
    input::{Input, InputState},
};

use super::{
    icon::{ICON_SIZE, icon, icon_button},
    panel::PanelView,
    theme::Theme,
};
use crate::{
    app::{AppState, NotesPane, PaneKind},
    text::tr,
};

const HEIGHT: f32 = 34.;
/// 搜索框里的按键另有一套，见 `panel::bind_keys`。
pub(super) const SEARCH_CONTEXT: &str = "Search";

pub fn render(
    kind: PaneKind,
    focused: bool,
    search: Option<&Entity<InputState>>,
    notes: &NotesPane,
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
    let button = |id, icon: Icon, name: &'static str| icon_button(id, icon, name, theme.dim);

    if let (PaneKind::Clipboard, Some(search)) = (kind, search) {
        return header
            .key_context(SEARCH_CONTEXT)
            .child(icon!("search").size(px(ICON_SIZE)))
            .child(
                Input::new(search)
                    .appearance(false)
                    .aria_label(tr("搜索剪贴板", "Search the clipboard"))
                    .px_0()
                    .flex_1()
                    .text_size(px(13.)),
            )
            .child(
                button("close-search", icon!("x"), tr("退出搜索", "Close search"))
                    .on_click(cx.listener(|this, _, _, cx| this.close_search(cx))),
            );
    }

    let (icon, title) = match kind {
        PaneKind::Clipboard => (icon!("clipboard"), tr("剪贴板", "Clipboard")),
        PaneKind::Files => (icon!("inbox"), tr("文件", "Files")),
        PaneKind::Notes => (icon!("pencil-line"), tr("笔记", "Notes")),
    };
    let buttons = div().flex();
    let buttons = match kind {
        PaneKind::Clipboard => buttons.child(
            button("search", icon!("search"), tr("搜索", "Search"))
                .on_click(cx.listener(|this, _, window, cx| this.open_search(window, cx))),
        ),
        PaneKind::Files => buttons.child(
            button(
                "open-shelf",
                icon!("folder-open"),
                tr("在访达中打开", "Open in Finder"),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.state().update(cx, |state, cx| state.open_shelf(cx))
            })),
        ),
        PaneKind::Notes => buttons
            .when(notes.has_list(), |buttons| {
                let name = if notes.list_hidden() {
                    tr("显示列表", "Show list")
                } else {
                    tr("隐藏列表", "Hide list")
                };
                buttons.child(button("toggle-list", icon!("panel-left"), name).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.state().update(cx, AppState::toggle_note_list);
                    }),
                ))
            })
            .child(
                button("new-note", icon!("plus"), tr("新建笔记", "New note")).on_click(
                    cx.listener(|this, _, _, cx| this.state().update(cx, AppState::new_note)),
                ),
            )
            .child(
                button("settings", icon!("settings"), tr("设置", "Settings"))
                    // 齿轮只是放在这一栏，点它不该把焦点切过来。
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|this, _, _, cx| {
                        let state = this.state().clone();
                        state.update(cx, AppState::dismiss_panel);
                        cx.defer(move |cx| super::open_settings(&state, cx));
                    })),
            ),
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
        .child(buttons)
}
