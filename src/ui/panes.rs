//! 三栏的画法。

use gpui::{
    AnyElement, Background, ClickEvent, Context, Div, Entity, ExternalPaths, FocusHandle, Hsla,
    MouseButton, MouseDownEvent, Rgba, ScrollHandle, SharedString, Stateful, div, img,
    linear_color_stop, linear_gradient, prelude::*, px, relative,
};
use gpui_component::{
    button::Button,
    input::{InputState, Textarea, TextareaState},
    native_menu::NativeMenu,
};
use jiff::ZonedDateTime;

use super::{
    drag::{DragPreview, DraggedFiles},
    header,
    icon::{BUTTON_SIZE, ICON_SIZE, icon, icon_button},
    panel::{Activate, DROP_GROUP, Delete, DeleteNote, PanelView, Reveal, TogglePinned},
    theme::Theme,
    time,
};
use crate::{
    app::{APP_ICON, AppState, ClipContent, FILE_ICON, NotesPane, PaneKind},
    store::ShelfFile,
    text::tr,
};

const ROW_HEIGHT: f32 = 28.;
/// 鼠标移到一行上，行里的渐隐要跟着变色。
const ROW_GROUP: &str = "row";
const FADE_WIDTH: f32 = 32.;
const THUMB_HEIGHT: f32 = 40.;
const FILE_WIDTH: f32 = 104.;
const NOTE_LIST_WIDTH: f32 = 160.;
/// 一行最多看得到两三百字，长文本只排版开头这些。
const PREVIEW_CHARS: usize = 400;

pub fn render(
    state: &Entity<AppState>,
    handles: &[FocusHandle; 3],
    editor: &Entity<TextareaState>,
    search: Option<&Entity<InputState>>,
    hovered: Option<(PaneKind, usize)>,
    theme: Theme,
    cx: &Context<PanelView>,
) -> Vec<AnyElement> {
    let app = state.read(cx);
    PaneKind::ALL
        .into_iter()
        .zip(handles)
        .map(|(kind, handle)| {
            let focused = app.panes.focused() == kind;
            let hovered = hovered.and_then(|(pane, index)| (pane == kind).then_some(index));
            let content = match kind {
                PaneKind::Clipboard => clipboard(app, focused, hovered, theme, cx),
                PaneKind::Files => files(state, focused, theme, cx),
                PaneKind::Notes => notes(&app.panes.notes, editor, hovered, theme, cx),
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
                .flex()
                .flex_col()
                .when(kind != PaneKind::Clipboard, |column| column.border_l_1())
                .border_color(theme.divider)
                .when(kind == PaneKind::Files, |column| {
                    column.group_drag_over::<ExternalPaths>(DROP_GROUP, |style| {
                        style.bg(theme.inactive_selection)
                    })
                })
                .child(header::render(
                    kind,
                    focused,
                    search,
                    &app.panes.notes,
                    theme,
                    cx,
                ))
                .child(div().flex_1().min_h_0().child(content))
                .into_any_element()
        })
        .collect()
}

/// 一条一行：来源应用、内容、时间。鼠标移上去，时间换成按钮。
fn clipboard(
    state: &AppState,
    focused: bool,
    hovered: Option<usize>,
    theme: Theme,
    cx: &Context<PanelView>,
) -> AnyElement {
    let list = &state.panes.clipboard;
    let now = ZonedDateTime::now();
    let rows = list.visible().map(|(index, entry)| {
        let selected = list.is_selected(index);
        let colors = ItemColors::new(selected, focused, theme);
        let app = div()
            .flex_none()
            .size(px(APP_ICON))
            .children(state.app_icon(entry).map(|icon| img(icon).size_full()));
        let content = match &entry.content {
            ClipContent::Text { text } => single_line(preview(text), colors).into_any_element(),
            // 只给高度，宽度按比例算；给 `max_h` 的话宽度还是原图的，图会居中而不是靠左。
            ClipContent::Image { file } => img(state.blobs().thumbnail(file))
                .my_1()
                .h(px(THUMB_HEIGHT))
                .max_w_full()
                .rounded_sm()
                .into_any_element(),
        };
        let dim = if selected { colors.text } else { theme.dim };
        let trailing = if hovered == Some(index) {
            Some(clip_buttons(index, entry.pinned, dim, cx).into_any_element())
        } else if entry.pinned {
            // 和按钮里的图钉在同一个位置。
            let pin = icon!("pin").size(px(ICON_SIZE)).text_color(dim);
            Some(div().flex_none().child(pin).into_any_element())
        } else {
            let time = entry.copied_at.and_then(|at| time::label(at, &now));
            time.map(|time| {
                div()
                    .flex_none()
                    .text_size(px(11.))
                    .text_color(dim)
                    .child(time)
                    .into_any_element()
            })
        };
        let pinned = entry.pinned;
        row(PaneKind::Clipboard, index, colors, cx)
            .debug_selector(|| format!("clip-{index}"))
            .on_click(cx.listener(move |this, _, _, cx| this.copy_clip(index, cx)))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    this.update_panes(cx, |panes| {
                        panes.focus(PaneKind::Clipboard);
                        panes.clipboard.select(index);
                    });
                    NativeMenu::new()
                        .menu(tr("复制", "Copy"), Box::new(Activate))
                        .menu(pin_label(pinned), Box::new(TogglePinned))
                        .separator()
                        .menu(tr("删除", "Delete"), Box::new(Delete))
                        .show(event.position, window, cx);
                }),
            )
            .child(app)
            .child(div().flex_1().min_w_0().child(content))
            .children(trailing)
    });
    scrolling("clipboard", list.scroll())
        .children(rows)
        .into_any_element()
}

/// 只画在鼠标所在的那一条上。
fn clip_buttons(index: usize, pinned: bool, color: Rgba, cx: &Context<PanelView>) -> Div {
    let button =
        |id, icon, name, act| row_button(icon_button(id, icon, name, color), index, act, cx);
    let pin = if pinned {
        icon!("pin-off")
    } else {
        icon!("pin")
    };
    row_buttons()
        .child(button(
            "copy-clip",
            icon!("copy"),
            tr("复制", "Copy"),
            |this, index, cx| this.copy_clip(index, cx),
        ))
        .child(button(
            "delete-clip",
            icon!("trash"),
            tr("删除", "Delete"),
            |this, index, cx| this.delete_clip(index, cx),
        ))
        .child(button(
            "pin-clip",
            pin,
            pin_label(pinned),
            |this, index, cx| this.toggle_clip_pinned(index, cx),
        ))
}

/// 一行里最右边的一组按钮。
fn row_buttons() -> Div {
    div()
        .flex_none()
        .flex()
        // 按钮比图标大一圈，让图标的右边和文字对齐。
        .mr(px(-(BUTTON_SIZE - ICON_SIZE) / 2.))
}

/// 按钮在行里面，点它不能再算点了这一行。
fn row_button(
    button: Button,
    index: usize,
    act: fn(&mut PanelView, usize, &mut Context<PanelView>),
    cx: &Context<PanelView>,
) -> Button {
    button.on_click(cx.listener(move |this, _, _, cx| {
        cx.stop_propagation();
        act(this, index, cx);
    }))
}

/// 剪贴板和笔记列表里的一行。
fn row(kind: PaneKind, index: usize, colors: ItemColors, cx: &Context<PanelView>) -> Stateful<Div> {
    div()
        .id(index)
        .group(ROW_GROUP)
        .min_h(px(ROW_HEIGHT))
        .px_2()
        .flex()
        .items_center()
        .gap_2()
        .rounded_md()
        .bg(colors.background)
        .text_color(colors.text)
        // 点一下就生效，点之前要看得出会点中哪条。
        .hover(|style| style.bg(colors.hover))
        .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
            this.hover(kind, index, *hovered, cx);
        }))
}

fn pin_label(pinned: bool) -> &'static str {
    if pinned {
        tr("取消置顶", "Unpin")
    } else {
        tr("置顶", "Pin")
    }
}

/// 图标网格。
fn files(
    state: &Entity<AppState>,
    focused: bool,
    theme: Theme,
    cx: &Context<PanelView>,
) -> AnyElement {
    let app = state.read(cx);
    let list = &app.panes.files;
    let dragged_together = dragged(app, list.selected_items());
    let cells = list.visible().map(|(index, file)| {
        let selected = list.is_selected(index);
        let colors = ItemColors::new(selected, focused, theme);
        // 拖的是选中的一批里的某一个，就整批一起走。
        let dragged = if selected {
            dragged_together.clone()
        } else {
            dragged(app, std::iter::once(file))
        };
        let icon = div()
            .p_1()
            .rounded_md()
            .when(selected, |icon| icon.bg(theme.inactive_selection))
            .child(
                div()
                    .size(px(FILE_ICON))
                    .children(app.files().icon(file).map(|icon| img(icon).size_full())),
            );
        let name = div()
            .max_w_full()
            .px_1()
            .rounded_sm()
            .text_size(px(12.))
            .line_height(px(15.))
            .text_center()
            .line_clamp(2)
            .bg(colors.background)
            .text_color(colors.text)
            .child(shorten(&file.name));
        let drag_state = state.clone();
        let left_state = state.clone();
        div()
            .id(index)
            .debug_selector(|| format!("file-{index}"))
            .w(px(FILE_WIDTH))
            .p_1()
            .flex()
            .flex_col()
            .items_center()
            .gap_1()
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
                        .menu(tr("打开", "Open"), Box::new(Activate))
                        .menu(tr("在访达中显示", "Show in Finder"), Box::new(Reveal))
                        .separator()
                        .menu(tr("移到废纸篓", "Move to Trash"), Box::new(Delete))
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
            .child(name)
    });
    div()
        .size_full()
        .flex()
        .flex_col()
        .child(
            scrolling("files", list.scroll())
                .min_h_0()
                .flex()
                .flex_wrap()
                .content_start()
                .items_start()
                .gap_1()
                .children(cells),
        )
        .children(app.files().notice().map(|text| notice(text, theme)))
        .into_any_element()
}

/// 栏底部的提示。
fn notice(text: SharedString, theme: Theme) -> Div {
    div()
        .flex_none()
        .px_4()
        .py_2()
        .text_color(theme.notice)
        .child(text)
}

fn dragged<'a>(app: &AppState, files: impl Iterator<Item = &'a ShelfFile>) -> DraggedFiles {
    let files: Vec<_> = files.collect();
    let label = match files.as_slice() {
        [file] => file.name.clone(),
        files => format!("{}{}", files.len(), tr(" 个项目", " items")).into(),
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

fn notes(
    notes: &NotesPane,
    editor: &Entity<TextareaState>,
    hovered: Option<usize>,
    theme: Theme,
    cx: &Context<PanelView>,
) -> AnyElement {
    let list = notes
        .shows_list()
        .then(|| note_list(notes, hovered, theme, cx));
    div()
        .size_full()
        .flex()
        .flex_col()
        .child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .children(list)
                .child(div().flex_1().min_w_0().child(note_editor(editor, theme))),
        )
        .children(notes.error().map(|text| notice(text, theme)))
        .into_any_element()
}

fn note_list(
    notes: &NotesPane,
    hovered: Option<usize>,
    theme: Theme,
    cx: &Context<PanelView>,
) -> Stateful<Div> {
    let rows = notes.all().iter().enumerate().map(|(index, note)| {
        // 打字的地方在右边，这里不用有焦点的颜色。
        let colors = ItemColors::new(index == notes.current_index(), false, theme);
        let title = match note.title() {
            Some(title) => single_line(preview(title), colors),
            None => single_line(tr("新笔记", "New note").into(), colors).text_color(theme.dim),
        };
        let delete = (hovered == Some(index)).then(|| {
            let button = icon_button(
                "delete-note",
                icon!("trash"),
                tr("移到废纸篓", "Move to Trash"),
                theme.dim,
            );
            row_buttons().child(row_button(
                button,
                index,
                |this, index, cx| {
                    this.state()
                        .update(cx, |state, cx| state.delete_note(index, cx));
                },
                cx,
            ))
        });
        row(PaneKind::Notes, index, colors, cx)
            .debug_selector(|| format!("note-{index}"))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.state()
                    .update(cx, |state, cx| state.open_note(index, cx));
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |_, event: &MouseDownEvent, window, cx| {
                    NativeMenu::new()
                        .menu(
                            tr("移到废纸篓", "Move to Trash"),
                            Box::new(DeleteNote { index }),
                        )
                        .show(event.position, window, cx);
                }),
            )
            .child(div().flex_1().min_w_0().child(title))
            .children(delete)
    });
    scrolling("note-list", notes.list_scroll())
        .debug_selector(|| "note-list".into())
        .flex_none()
        .w(px(NOTE_LIST_WIDTH))
        .border_r_1()
        .border_color(theme.divider)
        .children(rows)
}

fn note_editor(editor: &Entity<TextareaState>, theme: Theme) -> AnyElement {
    div()
        .size_full()
        .py_1()
        // 输入框自己还有边距，合起来和标题的图标对齐。
        .px(px(6.))
        .child(
            Textarea::new(editor)
                .appearance(false)
                .h(relative(1.))
                .text_size(px(13.))
                .line_height(relative(1.5))
                .text_color(theme.text),
        )
        .into_any_element()
}

/// 会滚动的列表。直接放在里面的每个子元素对应一条。
fn scrolling(id: &'static str, scroll: &ScrollHandle) -> Stateful<Div> {
    div()
        .id(id)
        .size_full()
        .p_2()
        .overflow_y_scroll()
        .track_scroll(scroll)
}

/// 一条的颜色，两种列表通用。
#[derive(Clone, Copy)]
struct ItemColors {
    background: Rgba,
    /// 鼠标移上去的底色，选中的不变。
    hover: Rgba,
    text: Rgba,
}

impl ItemColors {
    fn new(selected: bool, focused: bool, theme: Theme) -> Self {
        let (background, text) = match (selected, focused) {
            (true, true) => (theme.selection, theme.selection_text),
            (true, false) => (theme.inactive_selection, theme.text),
            (false, _) => (theme.background, theme.text),
        };
        Self {
            background,
            hover: if selected { background } else { theme.hover },
            text,
        }
    }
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

/// 文件名太长就省掉中间，两行放得下。截图、分卷这类文件，差别都在末尾。
///
/// 不用 `text_ellipsis_middle()`：GPUI 0.3.0 里它只排一行，放得下的也会截。
fn shorten(name: &SharedString) -> SharedString {
    const LIMIT: usize = 26;
    const HEAD: usize = 13;
    const TAIL: usize = 11;
    // 汉字这类宽字符算两格。
    let width = |c: char| if c.is_ascii() { 1 } else { 2 };
    if name.chars().map(width).sum::<usize>() <= LIMIT {
        return name.clone();
    }
    let within = |limit: usize| {
        let mut used = 0;
        move |c: &char| {
            used += width(*c);
            used <= limit
        }
    };
    let head: String = name.chars().take_while(within(HEAD)).collect();
    let tail: Vec<char> = name.chars().rev().take_while(within(TAIL)).collect();
    let tail: String = tail.into_iter().rev().collect();
    format!("{}…{}", head.trim_end(), tail.trim_start()).into()
}

/// 单行文字，超长的部分在右侧渐隐。`colors` 是所在那一行的。
///
/// 不用 `truncate()` 的省略号：GPUI 0.3.0 逐字量宽度再相加，中文标点单独量只有半宽，
/// 总宽偏小，省略号会落在可见范围外面。
fn single_line(text: SharedString, colors: ItemColors) -> Div {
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
                .bg(fade_to(colors.background))
                .group_hover(ROW_GROUP, |style| style.bg(fade_to(colors.hover))),
        )
}

fn fade_to(color: Rgba) -> Background {
    let color = Hsla::from(color);
    linear_gradient(
        90.,
        linear_color_stop(color.opacity(0.), 0.),
        linear_color_stop(color, 1.),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_file_names_lose_the_middle() {
        for (name, expected) in [
            ("notes.txt", "notes.txt"),
            ("关于明年的产品路线图.docx", "关于明年的产品路线图.docx"),
            (
                "Screenshot 2026-12-22 at 10.15.32.png",
                "Screenshot 20…0.15.32.png",
            ),
            (
                "关于明年第一季度产品路线图讨论稿.docx",
                "关于明年第一…讨论稿.docx",
            ),
        ] {
            assert_eq!(shorten(&name.into()), expected);
        }
    }

    #[test]
    fn preview_is_one_short_line() {
        assert_eq!(preview("  fn main() {\n\t    ok\n}\n"), "fn main() { ok }");
        assert_eq!(preview("字").as_ref(), "字");
        let long = "长".repeat(100_000);
        assert_eq!(preview(&long).chars().count(), PREVIEW_CHARS);
        assert!(preview(&"ab ".repeat(100_000)).len() < 2 * PREVIEW_CHARS);
    }
}
