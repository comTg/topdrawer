//! 应用状态、面板开合。平台无关。

mod panel;
mod panes;

use std::time::Instant;

use gpui::{Context, EventEmitter, Task};

pub use panel::SLIDE;
use panel::{Effect, PanelState};
pub use panes::{ListPane, NotesPane, PaneKind, Panes};

/// 请求打开面板窗口。
pub struct OpenPanel {
    /// 用户触发的时刻，用来算唤出延迟。
    pub requested_at: Instant,
}

/// 应用的全部状态。窗口每次开合都会重建，所以状态放这里，不放视图里。
pub struct AppState {
    pub panes: Panes,
    panel: PanelState,
    closing: Option<Task<()>>,
}

impl EventEmitter<OpenPanel> for AppState {}

impl AppState {
    pub fn new() -> Self {
        Self {
            panes: Panes::sample(),
            panel: PanelState::new(),
            closing: None,
        }
    }

    pub fn panel(&self) -> &PanelState {
        &self.panel
    }

    pub fn toggle_panel(&mut self, requested_at: Instant, cx: &mut Context<Self>) {
        let effect = self.panel.toggle(Instant::now());
        log::debug!("切换面板 {effect:?}");
        match effect {
            Effect::OpenWindow => cx.emit(OpenPanel { requested_at }),
            effect => self.apply(effect, cx),
        }
    }

    pub fn dismiss_panel(&mut self, cx: &mut Context<Self>) {
        let effect = self.panel.dismiss(Instant::now());
        log::debug!("收起面板 {effect:?}");
        self.apply(effect, cx);
    }

    /// 面板窗口的第一帧已经上屏，开始滑入。
    pub fn panel_shown(&mut self, cx: &mut Context<Self>) {
        self.panel.window_shown(Instant::now());
        cx.notify();
    }

    fn apply(&mut self, effect: Effect, cx: &mut Context<Self>) {
        match effect {
            Effect::None | Effect::OpenWindow => return,
            Effect::StartClosing => {
                self.closing = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(SLIDE).await;
                    this.update(cx, |this, cx| {
                        this.panel.finish_closing();
                        cx.notify();
                    })
                    .ok();
                }));
            }
            Effect::CancelClosing => self.closing = None,
        }
        cx.notify();
    }
}
