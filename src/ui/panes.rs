//! 三栏的画法。

use gpui::{
    AnyElement, Context, Div, FocusHandle, Hsla, MouseButton, Rgba, SharedString, div,
    linear_color_stop, linear_gradient, prelude::*, px, relative,
};

use super::{panel::PanelView, theme::Theme};
use crate::app::{ListPane, NotesPane, PaneKind, Panes};

const ROW_HEIGHT: f32 = 28.;
const FADE_WIDTH: f32 = 32.;

pub fn render(
    panes: &Panes,
    handles: &[FocusHandle; 3],
    theme: Theme,
    cx: &Context<PanelView>,
) -> Vec<AnyElement> {
    PaneKind::ALL
        .into_iter()
        .zip(handles)
        .map(|(kind, handle)| {
            let focused = panes.focused() == kind;
            let content = match kind {
                PaneKind::Clipboard => list(kind, &panes.clipboard, focused, theme, cx),
                PaneKind::Files => list(kind, &panes.files, focused, theme, cx),
                PaneKind::Notes => notes(&panes.notes),
            };
            div()
                .debug_selector(|| format!("{kind:?}"))
                .track_focus(handle)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.update_panes(cx, |panes| panes.focus(kind));
                    }),
                )
                .flex_1()
                .min_w_0()
                .h_full()
                .when(kind != PaneKind::Clipboard, |column| column.border_l_1())
                .border_color(theme.divider)
                .when(focused, |column| column.bg(theme.focused_background))
                .child(content)
                .into_any_element()
        })
        .collect()
}

fn list(
    kind: PaneKind,
    list: &ListPane,
    focused: bool,
    theme: Theme,
    cx: &Context<PanelView>,
) -> AnyElement {
    let rows = list.items().iter().enumerate().map(|(index, text)| {
        let selected = list.selected() == Some(index);
        let (background, color) = match (selected, focused) {
            (true, true) => (theme.selection, theme.selection_text),
            (true, false) => (theme.inactive_selection, theme.text),
            (false, true) => (theme.focused_background, theme.text),
            (false, false) => (theme.background, theme.text),
        };
        div()
            .id(index)
            .h(px(ROW_HEIGHT))
            .px_2()
            .flex()
            .items_center()
            .rounded_md()
            .bg(background)
            .text_color(color)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    this.update_panes(cx, |panes| match kind {
                        PaneKind::Clipboard => panes.clipboard.select(index),
                        PaneKind::Files => panes.files.select(index),
                        PaneKind::Notes => {}
                    });
                }),
            )
            .child(single_line(text.clone(), background))
    });
    div()
        .id(SharedString::from(format!("{kind:?}")))
        .size_full()
        .p_2()
        .overflow_y_scroll()
        .track_scroll(list.scroll())
        .children(rows)
        .into_any_element()
}

/// 单行文字，超长的部分在右侧渐隐。
///
/// 不用 `truncate()` 的省略号：GPUI 0.3.0 逐字量宽度再相加，中文标点单独量只有半宽，
/// 总宽偏小，省略号会落在可见范围外面。
fn single_line(text: SharedString, background: Rgba) -> Div {
    let background = Hsla::from(background);
    div()
        .relative()
        .w_full()
        .overflow_hidden()
        .whitespace_nowrap()
        .child(text)
        .child(
            div()
                .absolute()
                .top_0()
                .right_0()
                .h_full()
                .w(px(FADE_WIDTH))
                .bg(linear_gradient(
                    90.,
                    linear_color_stop(background.opacity(0.), 0.),
                    linear_color_stop(background, 1.),
                )),
        )
}

fn notes(notes: &NotesPane) -> AnyElement {
    div()
        .id("Notes")
        .size_full()
        // 首行和左边两栏的首行对齐。
        .px_4()
        .py_3()
        .line_height(relative(1.5))
        .overflow_y_scroll()
        .track_scroll(notes.scroll())
        .child(notes.text().clone())
        .into_any_element()
}
