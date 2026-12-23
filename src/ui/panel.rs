use std::{path::PathBuf, time::Instant};

use gpui::{
    Action, App, Bounds, Context, Entity, ExternalPaths, FocusHandle, Focusable, KeyBinding,
    Render, Subscription, Task, Window, WindowAppearance, WindowBackgroundAppearance, WindowBounds,
    WindowHandle, WindowKind, WindowOptions, actions, div, point, prelude::*, px, relative, size,
};

use gpui_component::input::{InputEvent, InputState, TextareaState};

use super::{drag::DraggedFiles, header::SEARCH_CONTEXT, panes, theme::Theme};
use crate::{
    app::{AppState, OpenPanel, PaneKind, Panes},
    platform::{MacPanelWindow, PanelWindow},
};

pub(super) const PANEL_HEIGHT: f32 = 280.;
const CORNER_RADIUS: f32 = 12.;
/// 拖着文件经过面板时，文件栏跟着亮起来。
pub(super) const DROP_GROUP: &str = "panel";

actions!(
    panel,
    [
        Close,
        FocusNext,
        FocusPrevious,
        SelectDown,
        SelectUp,
        SelectLeft,
        SelectRight,
        Activate,
        Delete,
        Reveal,
        TogglePinned,
        OpenSearch,
        CloseSearch,
        NewNote,
        NextNote,
        PreviousNote
    ]
);

/// 右键点的那份笔记。不用 [`Delete`]：它绑着 `⌫`，写笔记时不能碰。
#[derive(Clone, PartialEq, Action)]
#[action(namespace = panel, no_json)]
pub(super) struct DeleteNote {
    pub index: usize,
}

pub fn init(state: &Entity<AppState>, cx: &mut App) {
    cx.subscribe(state, |state, event: &OpenPanel, cx| {
        let window = open_window(state.clone(), event.requested_at, cx);
        cx.spawn(async move |cx| {
            if let Err(error) = window.await {
                log::error!("面板打不开：{error:#}");
                // 状态要跟着退回去，否则下一次按快捷键会没反应。
                state.update(cx, AppState::dismiss_panel);
            }
        })
        .detach();
    })
    .detach();
}

pub(super) fn bind_keys(cx: &mut App) {
    let context = Some("Panel");
    cx.bind_keys([
        KeyBinding::new("escape", Close, context),
        KeyBinding::new("tab", FocusNext, context),
        KeyBinding::new("shift-tab", FocusPrevious, context),
        KeyBinding::new("down", SelectDown, context),
        KeyBinding::new("up", SelectUp, context),
        KeyBinding::new("left", SelectLeft, context),
        KeyBinding::new("right", SelectRight, context),
        KeyBinding::new("enter", Activate, context),
        KeyBinding::new("backspace", Delete, context),
        KeyBinding::new("cmd-backspace", Delete, context),
        // 输入框自己把 Tab 绑成缩进，在这里改回切换栏，否则进了笔记就出不来。
        KeyBinding::new("tab", FocusNext, Some("Panel > Input")),
        KeyBinding::new("shift-tab", FocusPrevious, Some("Panel > Input")),
        KeyBinding::new("cmd-f", OpenSearch, context),
        KeyBinding::new("cmd-f", OpenSearch, Some("Panel > Input")),
        KeyBinding::new("cmd-n", NewNote, context),
        KeyBinding::new("ctrl-tab", NextNote, context),
        KeyBinding::new("ctrl-shift-tab", PreviousNote, context),
    ]);
    // 搜索框里只有打字归输入框，上下、回车和 `Esc` 都归列表。
    let search = format!("{SEARCH_CONTEXT} > Input");
    let search = Some(search.as_str());
    cx.bind_keys([
        KeyBinding::new("down", SelectDown, search),
        KeyBinding::new("up", SelectUp, search),
        KeyBinding::new("enter", Activate, search),
        KeyBinding::new("escape", CloseSearch, search),
    ]);
}

/// 在鼠标所在屏幕打开面板窗口：整屏宽，上沿贴着菜单栏下沿。
fn open_window(
    state: Entity<AppState>,
    requested_at: Instant,
    cx: &mut App,
) -> Task<anyhow::Result<WindowHandle<PanelView>>> {
    MacPanelWindow::unhide();
    let displays = cx.displays();
    let under_pointer = MacPanelWindow::display_under_pointer();
    let Some(display) = displays
        .iter()
        .find(|display| Some(display.id()) == under_pointer)
        .cloned()
        .or_else(|| cx.primary_display())
    else {
        return Task::ready(Err(anyhow::anyhow!("没有可用的屏幕")));
    };

    let bounds = Bounds::new(
        point(px(0.), display.visible_bounds().top()),
        size(display.bounds().size.width, px(PANEL_HEIGHT)),
    );
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        display_id: Some(display.id()),
        window_background: WindowBackgroundAppearance::Transparent,
        ..Default::default()
    };
    cx.open_window(options, move |window, cx| {
        if let Err(error) = MacPanelWindow::strip_chrome(window) {
            log::error!("去掉窗口外观失败：{error:#}");
        }
        cx.new(|cx| PanelView::new(state, requested_at, window, cx))
    })
}

pub struct PanelView {
    state: Entity<AppState>,
    pub(super) theme: Theme,
    /// 顺序和 [`PaneKind::ALL`] 一致。
    pane_focus: [FocusHandle; 3],
    editor: NoteEditor,
    /// 正在搜索历史时的输入框。
    search: Option<Entity<InputState>>,
    /// 鼠标在哪一栏的第几条上，那一条显示按钮。
    hovered: Option<(PaneKind, usize)>,
    /// 窗口刚建好时还不是激活状态，不能当成失焦。
    was_active: bool,
    has_shadow: bool,
}

impl PanelView {
    pub(super) fn new(
        state: Entity<AppState>,
        requested_at: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe_in(&state, window, |this, state, window, cx| {
            if state.read(cx).panel().is_closed() {
                this.keep_note_position(cx);
                window.remove_window();
            } else {
                this.sync_editor(window, cx);
                this.sync_focus(window, cx);
                cx.notify();
            }
        })
        .detach();
        cx.observe_window_appearance(window, |this, window, cx| {
            this.set_appearance(window.appearance(), cx);
        })
        .detach();
        cx.observe_window_activation(window, Self::on_activation)
            .detach();

        // 回调在一帧开始时触发，所以第二次触发才说明第一帧已经上屏。
        cx.on_next_frame(window, move |_, window, cx| {
            cx.on_next_frame(window, move |this, _, cx| {
                log::info!("唤出到第一帧上屏 {:?}", requested_at.elapsed());
                this.state.update(cx, AppState::panel_shown);
            });
        });

        let editor = NoteEditor::open(&state, window, cx);
        let pane_focus = PaneKind::ALL.map(|kind| match kind {
            PaneKind::Clipboard | PaneKind::Files => cx.focus_handle(),
            PaneKind::Notes => editor.input.focus_handle(cx),
        });
        let this = Self {
            state,
            theme: Theme::apply(window.appearance(), cx),
            pane_focus,
            editor,
            search: None,
            hovered: None,
            was_active: false,
            has_shadow: false,
        };
        this.sync_focus(window, cx);
        this
    }

    pub(super) fn set_appearance(&mut self, appearance: WindowAppearance, cx: &mut Context<Self>) {
        self.theme = Theme::apply(appearance, cx);
        cx.notify();
    }

    /// 输入框要没了，记下光标和滚动位置，下次打开这份笔记时恢复。
    fn keep_note_position(&self, cx: &mut Context<Self>) {
        let input = self.editor.input.read(cx);
        let (selection, scroll) = (input.selected_range(), input.scroll_offset());
        self.state.update(cx, |state, _| {
            if let Some(note) = state.panes.notes.find_mut(&self.editor.id) {
                note.selection = selection;
                note.scroll = scroll;
            }
        });
    }

    /// 换了一份笔记，输入框跟着换。
    fn sync_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.read(cx).panes.notes.current().id == self.editor.id {
            return;
        }
        self.keep_note_position(cx);
        self.editor = NoteEditor::open(&self.state, window, cx);
        self.pane_focus[PaneKind::Notes as usize] = self.editor.input.focus_handle(cx);
    }

    /// 焦点以状态为准，窗口跟着它走。
    fn sync_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        let focused = self.state.read(cx).panes.focused();
        let handle = match &self.search {
            Some(search) if focused == PaneKind::Clipboard => search.focus_handle(cx),
            _ => self.pane_focus[focused as usize].clone(),
        };
        if !handle.is_focused(window) {
            window.focus(&handle, cx);
        }
    }

    pub(super) fn state(&self) -> &Entity<AppState> {
        &self.state
    }

    /// 已经在搜就只把焦点移过去。
    pub(super) fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.search.is_none() {
            let search = cx.new(|cx| InputState::new(window, cx));
            cx.subscribe(&search, |this, search, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let query = search.read(cx).value();
                    this.update_panes(cx, |panes| panes.search_clipboard(&query));
                }
            })
            .detach();
            self.search = Some(search);
        }
        self.update_panes(cx, |panes| panes.focus(PaneKind::Clipboard));
    }

    #[cfg(test)]
    pub(super) fn search_for(&mut self, query: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.open_search(window, cx);
        let search = self.search.clone().unwrap();
        search.update(cx, |search, cx| {
            search.set_value(query.to_owned(), window, cx)
        });
        self.update_panes(cx, |panes| panes.search_clipboard(query));
    }

    pub(super) fn close_search(&mut self, cx: &mut Context<Self>) {
        self.search = None;
        self.update_panes(cx, |panes| panes.search_clipboard(""));
    }

    /// 系统只在开阴影的那一刻算一次形状，所以滑动时不开，停稳了再开。
    fn update_shadow(&mut self, settled: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.has_shadow == settled {
            return;
        }
        self.has_shadow = settled;
        // 等这一帧上屏，系统看到的才是新的内容。
        cx.on_next_frame(window, |this, window, _| {
            if let Err(error) = MacPanelWindow::set_shadow(window, this.has_shadow) {
                log::error!("改不了面板的阴影：{error:#}");
            }
        });
    }

    pub fn update_panes(&self, cx: &mut Context<Self>, update: impl FnOnce(&mut Panes)) {
        self.state
            .update(cx, |state, cx| state.update_panes(cx, update));
    }

    pub fn activate_selection(&self, cx: &mut Context<Self>) {
        self.state.update(cx, AppState::activate_selection);
    }

    pub fn copy_clip(&self, index: usize, cx: &mut Context<Self>) {
        self.state
            .update(cx, |state, cx| state.copy_clip(index, cx));
    }

    pub fn delete_clip(&self, index: usize, cx: &mut Context<Self>) {
        self.state
            .update(cx, |state, cx| state.delete_clip(index, cx));
    }

    pub fn toggle_clip_pinned(&self, index: usize, cx: &mut Context<Self>) {
        self.state
            .update(cx, |state, cx| state.toggle_clip_pinned(index, cx));
    }

    /// 从一条移到另一条时，「离开」可能比「进入」晚到，不能把新的清掉。
    pub(super) fn hover(
        &mut self,
        kind: PaneKind,
        index: usize,
        hovered: bool,
        cx: &mut Context<Self>,
    ) {
        if hovered {
            self.hovered = Some((kind, index));
        } else if self.hovered == Some((kind, index)) {
            self.hovered = None;
        }
        cx.notify();
    }

    /// 鼠标下面的那条被删掉或筛掉时，不会再收到「离开」。
    fn forget_missing_hover(&mut self, cx: &Context<Self>) {
        let panes = &self.state.read(cx).panes;
        self.hovered.take_if(|(kind, hovered)| match kind {
            PaneKind::Clipboard => !panes
                .clipboard
                .visible()
                .any(|(index, _)| index == *hovered),
            PaneKind::Notes => !panes.notes.shows_list() || *hovered >= panes.notes.all().len(),
            PaneKind::Files => true,
        });
    }

    fn on_activation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.is_window_active() {
            self.was_active = true;
        } else if self.was_active {
            log::debug!("面板失焦");
            self.state.update(cx, AppState::panel_blurred);
        }
    }
}

/// 正在编辑的那份笔记。每份用新的输入框，撤销才不会串到别的笔记上。
struct NoteEditor {
    id: PathBuf,
    input: Entity<TextareaState>,
    _changes: Subscription,
}

impl NoteEditor {
    fn open(state: &Entity<AppState>, window: &mut Window, cx: &mut Context<PanelView>) -> Self {
        let note = state.read(cx).panes.notes.current();
        let id = note.id.clone();
        let (text, selection, scroll) = (note.text.clone(), note.selection.clone(), note.scroll);
        let input = cx.new(|cx| {
            let mut input = TextareaState::new(window, cx).default_value(text);
            input.set_selected_range(selection, cx);
            input.set_scroll_offset(scroll, cx);
            input
        });
        let changed = id.clone();
        let changes = cx.subscribe(&input, move |this, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let text = input.read(cx).value();
                this.state
                    .update(cx, |state, cx| state.set_note(&changed, text, cx));
            }
        });
        Self {
            id,
            input,
            _changes: changes,
        }
    }
}

impl Render for PanelView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.forget_missing_hover(cx);
        let now = Instant::now();
        let theme = self.theme;
        let state = self.state.read(cx);
        let hidden_fraction = 1. - state.panel().visible_fraction(now);
        if state.panel().is_sliding(now) {
            window.request_animation_frame();
        }
        let settled = state.panel().is_settled(now);
        let columns = panes::render(
            &self.state,
            &self.pane_focus,
            &self.editor.input,
            self.search.as_ref(),
            self.hovered,
            theme,
            cx,
        );
        self.update_shadow(settled, window, cx);

        div()
            .key_context("Panel")
            .on_action(cx.listener(|this, _: &Close, _, cx| {
                this.state.update(cx, AppState::dismiss_panel);
            }))
            .on_action(cx.listener(|this, _: &FocusNext, _, cx| {
                this.update_panes(cx, Panes::focus_next);
            }))
            .on_action(cx.listener(|this, _: &FocusPrevious, _, cx| {
                this.update_panes(cx, Panes::focus_previous);
            }))
            .on_action(cx.listener(|this, _: &SelectDown, _, cx| {
                this.update_panes(cx, Panes::select_down);
            }))
            .on_action(cx.listener(|this, _: &SelectUp, _, cx| {
                this.update_panes(cx, Panes::select_up);
            }))
            .on_action(cx.listener(|this, _: &SelectLeft, _, cx| {
                this.update_panes(cx, Panes::select_left);
            }))
            .on_action(cx.listener(|this, _: &SelectRight, _, cx| {
                this.update_panes(cx, Panes::select_right);
            }))
            .on_action(cx.listener(|this, _: &OpenSearch, window, cx| {
                this.open_search(window, cx);
            }))
            .on_action(cx.listener(|this, _: &CloseSearch, _, cx| this.close_search(cx)))
            .on_action(cx.listener(|this, _: &Activate, _, cx| {
                this.state.update(cx, AppState::activate_selection);
            }))
            .on_action(cx.listener(|this, _: &Delete, _, cx| {
                this.state.update(cx, AppState::delete_selection);
            }))
            .on_action(cx.listener(|this, _: &TogglePinned, _, cx| {
                let selected = this.state.read(cx).panes.clipboard.cursor();
                if let Some(index) = selected {
                    this.toggle_clip_pinned(index, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &NewNote, _, cx| {
                this.state.update(cx, AppState::new_note);
            }))
            .on_action(cx.listener(|this, _: &NextNote, _, cx| {
                this.state.update(cx, AppState::open_next_note);
            }))
            .on_action(cx.listener(|this, _: &PreviousNote, _, cx| {
                this.state.update(cx, AppState::open_previous_note);
            }))
            .on_action(cx.listener(|this, action: &DeleteNote, _, cx| {
                this.state
                    .update(cx, |state, cx| state.delete_note(action.index, cx));
            }))
            .on_action(cx.listener(|this, _: &Reveal, _, cx| {
                this.state
                    .update(cx, |state, cx| state.reveal_selected_file(cx));
            }))
            // 整个面板都能接文件，不用对准文件栏。
            .group(DROP_GROUP)
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                let paths = paths.paths().to_vec();
                this.state
                    .update(cx, |state, cx| state.import_files(paths, cx));
            }))
            .on_drop(cx.listener(|this, _: &DraggedFiles, _, cx| {
                this.state.update(cx, |state, _| state.drag_returned());
            }))
            .size_full()
            .overflow_hidden()
            .child(
                div()
                    .absolute()
                    .top(relative(-hidden_fraction))
                    .size_full()
                    .flex()
                    .bg(theme.background)
                    .rounded_b(px(CORNER_RADIUS))
                    .border_b_1()
                    .border_color(theme.divider)
                    .text_color(theme.text)
                    .text_size(px(13.))
                    .children(columns),
            )
    }
}
