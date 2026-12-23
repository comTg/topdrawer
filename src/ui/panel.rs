use std::time::Instant;

use gpui::{
    App, Bounds, Context, Entity, FocusHandle, KeyBinding, Render, Window,
    WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions, actions, div, point,
    prelude::*, px, relative, rgb, size,
};

use crate::{
    app::{AppState, OpenPanel},
    platform::{MacPanelWindow, PanelWindow},
};

const PANEL_HEIGHT: f32 = 280.;

actions!(panel, [Close]);

pub fn init(state: &Entity<AppState>, cx: &mut App) {
    cx.bind_keys([KeyBinding::new("escape", Close, Some("Panel"))]);
    cx.subscribe(state, |state, event: &OpenPanel, cx| {
        open_window(state, event.requested_at, cx);
    })
    .detach();
}

/// 在鼠标所在屏幕打开面板窗口：整屏宽，上沿贴着菜单栏下沿。
fn open_window(state: Entity<AppState>, requested_at: Instant, cx: &mut App) {
    let displays = cx.displays();
    let under_pointer = MacPanelWindow::display_under_pointer();
    let Some(display) = displays
        .iter()
        .find(|display| Some(display.id()) == under_pointer)
        .cloned()
        .or_else(|| cx.primary_display())
    else {
        log::error!("没有可用的屏幕，面板打不开");
        return;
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
    .detach_and_log_err(cx);
}

struct PanelView {
    state: Entity<AppState>,
    focus_handle: FocusHandle,
    /// 窗口刚建好时还不是激活状态，不能当成失焦。
    was_active: bool,
}

impl PanelView {
    fn new(
        state: Entity<AppState>,
        requested_at: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe_in(&state, window, |_, state, window, cx| {
            if state.read(cx).panel().is_closed() {
                window.remove_window();
            } else {
                cx.notify();
            }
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

        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        Self {
            state,
            focus_handle,
            was_active: false,
        }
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
        let panel = self.state.read(cx).panel();
        let hidden_fraction = 1. - panel.visible_fraction(now);
        if panel.is_sliding(now) {
            window.request_animation_frame();
        }

        div()
            .key_context("Panel")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(|this, _: &Close, _, cx| {
                this.state.update(cx, AppState::dismiss_panel);
            }))
            .size_full()
            .overflow_hidden()
            .child(
                div()
                    .absolute()
                    .top(relative(-hidden_fraction))
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(rgb(0x1e1e1e))
                    .text_color(rgb(0xffffff))
                    .child("topdrawer"),
            )
    }
}
