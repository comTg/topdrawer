//! 设置窗口。

use gpui::{
    App, Context, Div, Entity, FocusHandle, KeyBinding, Keystroke, Modifiers,
    ModifiersChangedEvent, Render, SharedString, Subscription, TitlebarOptions, Window,
    WindowAppearance, WindowBounds, WindowHandle, WindowOptions, actions, div, prelude::*, px,
    size,
};
use gpui_component::{Sizable as _, kbd::Kbd, switch::Switch, tab::TabBar};

use super::theme::Theme;
use crate::{
    app::{AppState, HISTORY_LIMITS},
    platform::{MacPanelWindow, PanelWindow},
    text::{Language, tr},
};

pub(super) const WIDTH: f32 = 380.;
pub(super) const HEIGHT: f32 = 212.;

/// 开关上从左到右的顺序，`None` 是跟随系统。
const LANGUAGES: [Option<Language>; 3] = [None, Some(Language::Chinese), Some(Language::English)];

actions!(settings, [CloseSettings]);

pub(super) fn bind_keys(cx: &mut App) {
    let context = Some("Settings");
    cx.bind_keys([
        KeyBinding::new("escape", CloseSettings, context),
        KeyBinding::new("cmd-w", CloseSettings, context),
    ]);
}

/// 打开设置窗口，已经开着就调到最前面。
pub fn open(state: &Entity<AppState>, cx: &mut App) {
    MacPanelWindow::unhide();
    cx.activate(true);
    let opened = cx
        .windows()
        .into_iter()
        .find_map(|window| window.downcast::<SettingsView>());
    if let Some(window) = opened {
        window
            .update(cx, |_, window, _| window.activate_window())
            .ok();
        return;
    }

    let display = MacPanelWindow::display_under_pointer();
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::centered(
            display,
            size(px(WIDTH), px(HEIGHT)),
            cx,
        )),
        titlebar: Some(TitlebarOptions {
            title: Some(title().into()),
            ..Default::default()
        }),
        is_resizable: false,
        is_minimizable: false,
        display_id: display,
        ..Default::default()
    };
    let state = state.clone();
    let window = cx.open_window(options, move |window, cx| {
        cx.new(|cx| SettingsView::new(state, window, cx))
    });
    cx.spawn(async move |_| {
        let window: anyhow::Result<WindowHandle<SettingsView>> = window.await;
        if let Err(error) = window {
            log::error!("设置窗口打不开：{error:#}");
        }
    })
    .detach();
}

fn title() -> &'static str {
    tr("设置", "Settings")
}

pub struct SettingsView {
    state: Entity<AppState>,
    theme: Theme,
    focus: FocusHandle,
    recording: Option<Recording>,
    /// 问系统要跨进程，不能每帧都问。
    launch_at_login: Option<bool>,
}

struct Recording {
    /// 已经按住的修饰键，边按边显示。
    held: Modifiers,
    /// 存活期间所有按键都先到这里，不会触发别的操作。
    _keys: Subscription,
}

impl SettingsView {
    pub(super) fn new(
        state: Entity<AppState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe_in(&state, window, |_, _, window, cx| {
            // 可能刚换了语言。
            window.set_window_title(title());
            cx.notify();
        })
        .detach();
        cx.observe_window_appearance(window, |this, window, cx| {
            this.set_appearance(window.appearance(), cx);
        })
        .detach();
        cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() {
                this.stop_recording(cx);
            }
            // 用户可能刚在系统设置里改过登录项。
            this.read_launch_at_login(cx);
        })
        .detach();
        // 录到一半直接关窗口，也要把快捷键恢复。
        cx.on_release(|this, cx| {
            if this.recording.is_some() {
                this.state
                    .update(cx, |state, _| state.stop_recording_shortcut());
            }
        })
        .detach();

        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Self {
            launch_at_login: state.read(cx).preferences().launch_at_login(),
            state,
            theme: Theme::apply(window.appearance(), cx),
            focus,
            recording: None,
        }
    }

    fn read_launch_at_login(&mut self, cx: &mut Context<Self>) {
        self.launch_at_login = self.state.read(cx).preferences().launch_at_login();
        cx.notify();
    }

    pub(super) fn set_appearance(&mut self, appearance: WindowAppearance, cx: &mut Context<Self>) {
        self.theme = Theme::apply(appearance, cx);
        cx.notify();
    }

    fn start_recording(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // 修饰键的变化只发给有焦点的地方。
        window.focus(&self.focus, cx);
        self.state.update(cx, |state, _| state.record_shortcut());
        let this = cx.weak_entity();
        let keys = cx.intercept_keystrokes(move |event, _, cx| {
            cx.stop_propagation();
            this.update(cx, |this, cx| this.record(&event.keystroke, cx))
                .ok();
        });
        self.recording = Some(Recording {
            held: Modifiers::none(),
            _keys: keys,
        });
        cx.notify();
    }

    fn record(&mut self, pressed: &Keystroke, cx: &mut Context<Self>) {
        if pressed.key == "escape" && !pressed.modifiers.modified() {
            return self.stop_recording(cx);
        }
        let done = self
            .state
            .update(cx, |state, cx| state.set_shortcut(pressed, cx));
        if done {
            self.recording = None;
        }
        cx.notify();
    }

    /// 没录成，恢复原来的快捷键。
    fn stop_recording(&mut self, cx: &mut Context<Self>) {
        if self.recording.take().is_some() {
            self.state
                .update(cx, |state, _| state.stop_recording_shortcut());
            cx.notify();
        }
    }

    fn shortcut(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let theme = self.theme;
        let label = match &self.recording {
            None => Kbd::format(&self.state.read(cx).preferences().settings().shortcut),
            Some(recording) if recording.held.modified() => Kbd::format(&Keystroke {
                modifiers: recording.held,
                ..Default::default()
            }),
            Some(_) => tr("按下快捷键", "Press a shortcut").into(),
        };
        div()
            .id("shortcut")
            .debug_selector(|| "shortcut".into())
            .h(px(26.))
            .min_w(px(96.))
            .px_3()
            .flex()
            .items_center()
            .justify_center()
            .rounded_md()
            .border_1()
            .map(|button| {
                if self.recording.is_some() {
                    button
                        .border_color(theme.selection)
                        .on_mouse_down_out(cx.listener(|this, _, _, cx| this.stop_recording(cx)))
                } else {
                    button
                        .border_color(theme.divider)
                        .bg(theme.header)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.start_recording(window, cx);
                        }))
                }
            })
            .child(label)
    }

    fn history_limit(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let limit = self.state.read(cx).preferences().settings().history_limit;
        let selected = HISTORY_LIMITS.iter().position(|option| *option == limit);
        div().debug_selector(|| "history-limit".into()).child(
            TabBar::new("history-limit")
                .segmented()
                .small()
                .when_some(selected, TabBar::selected_index)
                .children(HISTORY_LIMITS.map(|limit| limit.to_string()))
                .on_click(cx.listener(|this, index: &usize, _, cx| {
                    let limit = HISTORY_LIMITS[*index];
                    this.state
                        .update(cx, |state, cx| state.set_history_limit(limit, cx));
                })),
        )
    }

    fn language(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let chosen = self.state.read(cx).preferences().language();
        let selected = LANGUAGES.iter().position(|language| *language == chosen);
        // 两种语言用各自的写法，看不懂现在的界面也找得到。
        let names = LANGUAGES.map(|language| match language {
            None => tr("跟随系统", "System"),
            Some(Language::Chinese) => "中文",
            Some(Language::English) => "English",
        });
        div().debug_selector(|| "language".into()).child(
            TabBar::new("language")
                .segmented()
                .small()
                .when_some(selected, TabBar::selected_index)
                .children(names)
                .on_click(cx.listener(|this, index: &usize, _, cx| {
                    let language = LANGUAGES[*index];
                    this.state
                        .update(cx, |state, cx| state.choose_language(language, cx));
                })),
        )
    }
}

impl Render for SettingsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let preferences = self.state.read(cx).preferences();
        let shortcut_error = preferences.shortcut_error();
        let login_item_error = preferences.login_item_error();
        let launch_at_login = self.launch_at_login.map(|enabled| {
            div().debug_selector(|| "launch-at-login".into()).child(
                Switch::new("launch-at-login")
                    .checked(enabled)
                    .color(theme.selection)
                    .accessibility_label(tr("开机启动", "Launch at login"))
                    .on_change(cx.listener(|this, enabled: &bool, _, cx| {
                        this.state
                            .update(cx, |state, cx| state.set_launch_at_login(*enabled, cx));
                        this.read_launch_at_login(cx);
                    })),
            )
        });

        div()
            .key_context("Settings")
            .track_focus(&self.focus)
            .on_action(cx.listener(|_, _: &CloseSettings, window, _| window.remove_window()))
            .on_modifiers_changed(cx.listener(|this, event: &ModifiersChangedEvent, _, cx| {
                if let Some(recording) = &mut this.recording {
                    recording.held = event.modifiers;
                    cx.notify();
                }
            }))
            .size_full()
            .px_6()
            .py_4()
            .flex()
            .flex_col()
            .gap_1()
            .bg(theme.background)
            .text_color(theme.text)
            .text_size(px(13.))
            .child(row(tr("快捷键", "Shortcut"), self.shortcut(cx)))
            .children(shortcut_error.map(|error| reason(error, theme)))
            .child(row(tr("历史条数", "History size"), self.history_limit(cx)))
            .child(row(tr("语言", "Language"), self.language(cx)))
            .children(launch_at_login.map(|switch| row(tr("开机启动", "Launch at login"), switch)))
            .children(login_item_error.map(|error| reason(error, theme)))
    }
}

fn row(label: &'static str, control: impl IntoElement) -> Div {
    div()
        .h(px(36.))
        .flex()
        .items_center()
        .justify_between()
        .child(label)
        .child(control)
}

/// 没设成的原因，紧跟在那一行下面。
fn reason(error: SharedString, theme: Theme) -> Div {
    div()
        .mt(px(-6.))
        .text_size(px(12.))
        .text_right()
        .text_color(theme.notice)
        .child(error)
}
