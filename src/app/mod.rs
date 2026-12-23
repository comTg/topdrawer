//! 应用状态、面板开合。平台无关。

mod clipboard;
mod panel;
mod panes;

use std::time::Instant;

use gpui::{ClipboardItem, Context, EventEmitter, SharedString, Task};

pub use clipboard::{ClipEntry, watch as watch_clipboard};
pub use panel::SLIDE;
use panel::{Effect, PanelState};
pub use panes::{ListPane, PaneKind, Panes};

use crate::store::{Blobs, Store};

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
    store: Store,
}

impl EventEmitter<OpenPanel> for AppState {}

impl AppState {
    pub fn new(store: Store, cx: &mut Context<Self>) -> Self {
        cx.on_app_quit(|this, _| {
            this.store.flush();
            async {}
        })
        .detach();
        Self {
            panes: Panes::new(
                store.load_history(),
                store.load_notes(),
                store.load_focused(),
            ),
            panel: PanelState::new(),
            closing: None,
            store,
        }
    }

    pub fn blobs(&self) -> &Blobs {
        self.store.blobs()
    }

    pub fn update_panes(&mut self, cx: &mut Context<Self>, update: impl FnOnce(&mut Panes)) {
        let focused = self.panes.focused();
        update(&mut self.panes);
        if self.panes.focused() != focused {
            self.store.save_focused(self.panes.focused());
        }
        cx.notify();
    }

    pub fn set_notes(&mut self, text: SharedString) {
        self.store.save_notes(&text);
        self.panes.notes.text = text;
    }

    /// 记一条剪贴板历史，放到最前面。
    fn record(&mut self, entry: ClipEntry, cx: &mut Context<Self>) {
        if self.panes.clipboard.items().first() == Some(&entry) {
            return;
        }
        let removed = self.panes.clipboard.promote(entry, clipboard::LIMIT);
        self.store.save_history(self.panes.clipboard.items());
        for file in removed.iter().filter_map(ClipEntry::image_file) {
            self.store.blobs().remove(file);
        }
        cx.notify();
    }

    /// 把历史里的一条写回剪贴板，移到最前，并收起面板，回到原来的应用就能粘贴。
    pub fn copy_clip(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(entry) = self.panes.clipboard.items().get(index).cloned() else {
            return;
        };
        let item = match &entry {
            ClipEntry::Text { text } => ClipboardItem::new_string(text.to_string()),
            ClipEntry::Image { file } => match self.store.blobs().load(file) {
                Ok(image) => ClipboardItem::new_image(&image),
                Err(error) => {
                    log::error!("读不了图片 {file}：{error:#}");
                    return;
                }
            },
        };
        cx.write_to_clipboard(item);
        // 轮询随后会读到同一条内容，它已经在最前面，不会重复记。
        self.record(entry, cx);
        self.panes.clipboard.select(0);
        self.dismiss_panel(cx);
    }

    /// 回车：对当前栏里选中的条目执行默认操作。
    pub fn activate_selection(&mut self, cx: &mut Context<Self>) {
        if self.panes.focused() == PaneKind::Clipboard
            && let Some(index) = self.panes.clipboard.selected()
        {
            self.copy_clip(index, cx);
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
