use std::time::Instant;

use gpui::{
    App, Bounds, Context, Entity, FocusHandle, KeyBinding, Render, Task, Window,
    WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions, actions,
    div, point, prelude::*, px, relative, size,
};

use super::{panes, theme::Theme};
use crate::{
    app::{AppState, OpenPanel, PaneKind, Panes},
    platform::{MacPanelWindow, PanelWindow},
};

pub(super) const PANEL_HEIGHT: f32 = 280.;

actions!(
    panel,
    [Close, FocusNext, FocusPrevious, SelectNext, SelectPrevious]
);

pub fn init(state: &Entity<AppState>, cx: &mut App) {
    bind_keys(cx);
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
        KeyBinding::new("down", SelectNext, context),
        KeyBinding::new("up", SelectPrevious, context),
    ]);
}

/// 在鼠标所在屏幕打开面板窗口：整屏宽，上沿贴着菜单栏下沿。
fn open_window(
    state: Entity<AppState>,
    requested_at: Instant,
    cx: &mut App,
) -> Task<anyhow::Result<WindowHandle<PanelView>>> {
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
    /// 窗口刚建好时还不是激活状态，不能当成失焦。
    was_active: bool,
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
                window.remove_window();
            } else {
                this.sync_focus(window, cx);
                cx.notify();
            }
        })
        .detach();
        cx.observe_window_appearance(window, |this, window, cx| {
            this.theme = Theme::for_appearance(window.appearance());
            cx.notify();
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

        let this = Self {
            state,
            theme: Theme::for_appearance(window.appearance()),
            pane_focus: PaneKind::ALL.map(|_| cx.focus_handle()),
            was_active: false,
        };
        this.sync_focus(window, cx);
        this
    }

    /// 焦点以状态为准，窗口跟着它走。
    fn sync_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        let focused = self.state.read(cx).panes.focused();
        let handle = &self.pane_focus[focused as usize];
        if !handle.is_focused(window) {
            window.focus(handle, cx);
        }
    }

    pub fn update_panes(&self, cx: &mut Context<Self>, update: impl FnOnce(&mut Panes)) {
        self.state.update(cx, |state, cx| {
            update(&mut state.panes);
            cx.notify();
        });
    }

    fn on_activation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.is_window_active() {
            self.was_active = true;
        } else if self.was_active {
            log::debug!("面板失焦");
            self.state.update(cx, AppState::dismiss_panel);
        }
    }
}

impl Render for PanelView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        let theme = self.theme;
        let state = self.state.clone();
        let state = state.read(cx);
        let hidden_fraction = 1. - state.panel().visible_fraction(now);
        if state.panel().is_sliding(now) {
            window.request_animation_frame();
        }
        let columns = panes::render(&state.panes, &self.pane_focus, theme, cx);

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
            .on_action(cx.listener(|this, _: &SelectNext, _, cx| {
                this.update_panes(cx, Panes::select_next);
            }))
            .on_action(cx.listener(|this, _: &SelectPrevious, _, cx| {
                this.update_panes(cx, Panes::select_previous);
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
                    .border_b_1()
                    .border_color(theme.divider)
                    .text_color(theme.text)
                    .text_size(px(13.))
                    .children(columns),
            )
    }
}
