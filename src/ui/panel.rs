use gpui::{
    App, Bounds, Context, FocusHandle, KeyBinding, KeyDownEvent, OperatingSystem, Render,
    SharedString, Window, WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions,
    actions, div, point, prelude::*, px, rgb, size,
};

use crate::platform::{self, PanelWindow};

const PANEL_HEIGHT: f32 = 280.;

actions!(panel, [Close]);

pub fn init(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("escape", Close, Some("Panel"))]);
}

/// 在鼠标所在屏幕打开面板：整屏宽，上沿贴着菜单栏下沿。
pub fn open_panel(cx: &mut App) {
    let displays = cx.displays();
    let under_pointer = platform::panel_window().display_under_pointer();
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
    cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            kind: WindowKind::PopUp,
            is_movable: false,
            is_resizable: false,
            is_minimizable: false,
            display_id: Some(display.id()),
            window_background: WindowBackgroundAppearance::Transparent,
            ..Default::default()
        },
        |window, cx| cx.new(|cx| Panel::new(window, cx)),
    )
    .detach_and_log_err(cx);
}

struct Panel {
    focus_handle: FocusHandle,
    last_key: SharedString,
}

impl Panel {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        Self {
            focus_handle,
            last_key: "按任意键".into(),
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.last_key = event.keystroke.unparse(OperatingSystem::Mac).into();
        cx.notify();
    }
}

impl Render for Panel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .key_context("Panel")
            .track_focus(&self.focus_handle)
            .on_action(|_: &Close, window, _| window.remove_window())
            .on_key_down(cx.listener(Self::on_key_down))
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(0x1e1e1e))
            .text_xl()
            .text_color(rgb(0xffffff))
            .child(self.last_key.clone())
    }
}
