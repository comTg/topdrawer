//! 三栏的画法。

use gpui::{
    AnyElement, ClickEvent, Context, Div, Entity, ExternalPaths, FocusHandle, Hsla, MouseButton,
    MouseDownEvent, Rgba, SharedString, Stateful, div, img, linear_color_stop, linear_gradient,
    prelude::*, px, relative,
};

use gpui_component::input::{Textarea, TextareaState};

use gpui_component::native_menu::NativeMenu;

use super::{
    drag::{DragPreview, DraggedFiles},
    panel::{Activate, DROP_GROUP, Delete, PanelView, Reveal},
    theme::Theme,
};
use crate::{
    app::{AppState, ClipEntry, ListPane, PaneKind},
    store::ShelfFile,
};

const ROW_HEIGHT: f32 = 28.;
const FADE_WIDTH: f32 = 32.;
const THUMB_HEIGHT: f32 = 48.;
pub const ICON_SIZE: f32 = 18.;
/// 一行最多看得到两三百字，长文本只排版开头这些。
const PREVIEW_CHARS: usize = 400;

pub fn render(
    state: &Entity<AppState>,
    handles: &[FocusHandle; 3],
    notes: &Entity<TextareaState>,
    theme: Theme,
    cx: &Context<PanelView>,
) -> Vec<AnyElement> {
    let app = state.read(cx);
    let panes = &app.panes;
    PaneKind::ALL
        .into_iter()
        .zip(handles)
        .map(|(kind, handle)| {
            let focused = panes.focused() == kind;
            let content = match kind {
                PaneKind::Clipboard => clipboard(app, focused, theme, cx),
                PaneKind::Files => files(state, focused, theme, cx),
                PaneKind::Notes => notes_editor(notes, theme),
            };
            div()
                .debug_selector(|| format!("{kind:?}"))
                // 笔记的焦点归输入框管，这里再登记一次会抢走它。
                .when(kind != PaneKind::Notes, |column| column.track_focus(handle))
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
                .when(kind == PaneKind::Files, |column| {
                    column.group_drag_over::<ExternalPaths>(DROP_GROUP, |style| {
                        style.bg(theme.inactive_selection)
                    })
                })
                .child(content)
                .into_any_element()
        })
        .collect()
}

fn clipboard(state: &AppState, focused: bool, theme: Theme, cx: &Context<PanelView>) -> AnyElement {
    let list = &state.panes.clipboard;
    let rows = list.items().iter().enumerate().map(|(index, entry)| {
        let colors = RowColors::new(list.is_selected(index), focused, theme);
        let content = match entry {
            ClipEntry::Text { text } => {
                single_line(preview(text), colors.background).into_any_element()
            }
            // 只给高度，宽度按比例算；给 `max_h` 的话宽度还是原图的，图会居中而不是靠左。
            ClipEntry::Image { file } => img(state.blobs().thumbnail(file))
                .my_1()
                .h(px(THUMB_HEIGHT))
                .max_w_full()
                .rounded_sm()
                .into_any_element(),
        };
        row(index, colors)
            .on_click(cx.listener(move |this, _, _, cx| this.copy_clip(index, cx)))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    this.update_panes(cx, |panes| {
                        panes.focus(PaneKind::Clipboard);
                        panes.clipboard.select(index);
                    });
                    NativeMenu::new()
                        .menu("复制", Box::new(Activate))
                        .menu("删除", Box::new(Delete))
                        .show(event.position, window, cx);
                }),
            )
            .child(content)
    });
    column("clipboard", list).children(rows).into_any_element()
}

fn files(
    state: &Entity<AppState>,
    focused: bool,
    theme: Theme,
    cx: &Context<PanelView>,
) -> AnyElement {
    let app = state.read(cx);
    let list = &app.panes.files;
    let selected = dragged(app, list.selected_items());
    let rows = list.items().iter().enumerate().map(|(index, file)| {
        let colors = RowColors::new(list.is_selected(index), focused, theme);
        // 拖的是选中的一批里的某一个，就整批一起走。
        let dragged = if list.is_selected(index) {
            selected.clone()
        } else {
            dragged(app, std::iter::once(file))
        };
        let icon = div()
            .flex_none()
            .size(px(ICON_SIZE))
            .children(app.files().icon(file).map(|icon| img(icon).size_full()));
        let drag_state = state.clone();
        let left_state = state.clone();
        row(index, colors)
            .gap_2()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    let modifiers = event.modifiers;
                    this.update_panes(cx, |panes| {
                        if modifiers.platform {
                            panes.files.toggle(index);
                        } else if modifiers.shift {
                            panes.files.extend_to(index);
                        } else if !panes.files.is_selected(index) {
                            // 已经选中的先不动：可能是要拖走整批，松手时再收成一个。
                            panes.files.select(index);
                        }
                    });
                }),
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                let modifiers = event.modifiers();
                if modifiers.platform || modifiers.shift {
                    return;
                }
                this.update_panes(cx, |panes| panes.files.select(index));
                if event.click_count() == 2 {
                    this.activate_selection(cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    this.update_panes(cx, |panes| {
                        panes.focus(PaneKind::Files);
                        if !panes.files.is_selected(index) {
                            panes.files.select(index);
                        }
                    });
                    NativeMenu::new()
                        .menu("打开", Box::new(Activate))
                        .menu("在访达中显示", Box::new(Reveal))
                        .separator()
                        .menu("移到废纸篓", Box::new(Delete))
                        .show(event.position, window, cx);
                }),
            )
            .on_drag(dragged, move |files, offset, _, cx| {
                DragPreview::start(files, offset, theme, &drag_state, cx)
            })
            .external_drag_payload(move |files: &DraggedFiles, _, cx| {
                left_state.update(cx, |state, _| state.drag_left_panel());
                Some(files.payload())
            })
            .child(icon)
            .child(single_line(file.name.clone(), colors.background))
    });
    let notice = app.files().notice().map(|notice| {
        div()
            .flex_none()
            .px_4()
            .py_2()
            .text_color(theme.notice)
            .child(notice)
    });
    div()
        .size_full()
        .flex()
        .flex_col()
        .child(column("files", list).min_h_0().children(rows))
        .children(notice)
        .into_any_element()
}

fn dragged<'a>(app: &AppState, files: impl Iterator<Item = &'a ShelfFile>) -> DraggedFiles {
    let files: Vec<_> = files.collect();
    let label = match files.as_slice() {
        [file] => file.name.clone(),
        files => format!("{} 个项目", files.len()).into(),
    };
    DraggedFiles {
        icon: files.first().and_then(|file| app.files().icon(file)),
        paths: files
            .iter()
            .map(|file| (file.path.clone(), file.is_dir))
            .collect(),
        label,
    }
}

fn notes_editor(notes: &Entity<TextareaState>, theme: Theme) -> AnyElement {
    div()
        .size_full()
        .p_1()
        .child(
            Textarea::new(notes)
                .appearance(false)
                .h(relative(1.))
                .text_size(px(13.))
                .line_height(relative(1.5))
                .text_color(theme.text),
        )
        .into_any_element()
}

fn column<T: Clone + PartialEq>(id: &'static str, list: &ListPane<T>) -> Stateful<Div> {
    div()
        .id(id)
        .size_full()
        .p_2()
        .overflow_y_scroll()
        .track_scroll(list.scroll())
}

#[derive(Clone, Copy)]
struct RowColors {
    background: Rgba,
    text: Rgba,
}

impl RowColors {
    fn new(selected: bool, focused: bool, theme: Theme) -> Self {
        let (background, text) = match (selected, focused) {
            (true, true) => (theme.selection, theme.selection_text),
            (true, false) => (theme.inactive_selection, theme.text),
            (false, true) => (theme.focused_background, theme.text),
            (false, false) => (theme.background, theme.text),
        };
        Self { background, text }
    }
}

fn row(index: usize, colors: RowColors) -> Stateful<Div> {
    div()
        .id(index)
        .min_h(px(ROW_HEIGHT))
        .px_2()
        .flex()
        .items_center()
        .rounded_md()
        .bg(colors.background)
        .text_color(colors.text)
}

/// 压成一行：连续的空白和换行合成一个空格。
fn preview(text: &str) -> SharedString {
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() {
            line.push(' ');
        }
        line.extend(word.chars().take(PREVIEW_CHARS));
        if line.len() >= PREVIEW_CHARS {
            break;
        }
    }
    line.into()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_is_one_short_line() {
        assert_eq!(preview("  fn main() {\n\t    ok\n}\n"), "fn main() { ok }");
        assert_eq!(preview("字").as_ref(), "字");
        let long = "长".repeat(100_000);
        assert_eq!(preview(&long).chars().count(), PREVIEW_CHARS);
        assert!(preview(&"ab ".repeat(100_000)).len() < 2 * PREVIEW_CHARS);
    }
}
