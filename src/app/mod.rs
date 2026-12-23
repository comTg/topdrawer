//! 应用状态、面板开合。平台无关。

mod clipboard;
mod files;
mod icons;
mod panel;
mod panes;
mod settings;

use std::{sync::Arc, time::Instant};

use gpui::{ClipboardItem, Context, EventEmitter, Image, SharedString, Task};

pub use clipboard::{ClipContent, ClipEntry, watch as watch_clipboard};
pub use files::{FILE_ICON, Files};
use icons::Icons;
pub use panel::SLIDE;
use panel::{Effect, PanelState};
pub use panes::{ListPane, PaneKind, Panes};
pub use settings::{HISTORY_LIMITS, Preferences, Settings, ShortcutChanged};

use crate::{
    platform::{FileOps, LoginItem, Trigger},
    store::{Blobs, Store},
};

/// 来源应用的图标在界面上的边长。
pub const APP_ICON: f32 = 16.;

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
    files: Files,
    app_icons: Icons,
    preferences: Preferences,
    store: Store,
}

impl EventEmitter<OpenPanel> for AppState {}

impl AppState {
    pub fn new(
        store: Store,
        ops: Arc<dyn FileOps>,
        trigger: Box<dyn Trigger>,
        login_item: Box<dyn LoginItem>,
        cx: &mut Context<Self>,
    ) -> Self {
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
            app_icons: Icons::new(ops.clone(), APP_ICON),
            files: Files::new(ops),
            preferences: Preferences::new(store.load_settings(), trigger, login_item),
            store,
        }
    }

    pub fn files(&self) -> &Files {
        &self.files
    }

    /// 来源应用的图标。没记来源，或者应用已经删了，就没有。
    pub fn app_icon(&self, entry: &ClipEntry) -> Option<Arc<Image>> {
        self.app_icons.get(entry.app.as_deref()?)
    }

    fn load_app_icons(&mut self, cx: &mut Context<Self>) {
        let entries = self.panes.clipboard.items().iter();
        let mut apps: Vec<_> = entries.filter_map(|entry| entry.app.clone()).collect();
        apps.sort();
        apps.dedup();
        self.load_icons(|this| &mut this.app_icons, apps, cx);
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
        let limit = self.preferences.settings().history_limit;
        let removed = self.panes.clipboard.promote(entry, limit);
        self.forget_clips(&removed, cx);
        self.load_app_icons(cx);
    }

    /// 条目已经从列表里去掉了，把盘上的也清掉。
    fn forget_clips(&mut self, removed: &[ClipEntry], cx: &mut Context<Self>) {
        self.store.save_history(self.panes.clipboard.items());
        for file in removed.iter().filter_map(ClipEntry::image_file) {
            self.store.blobs().remove(file);
        }
        cx.notify();
    }

    pub fn clear_history(&mut self, cx: &mut Context<Self>) {
        let removed = self.panes.clipboard.items().to_vec();
        self.panes.clipboard.set_items(Vec::new());
        self.forget_clips(&removed, cx);
    }

    /// `⌫`：剪贴板历史直接删掉，文件移到废纸篓。
    pub fn delete_selection(&mut self, cx: &mut Context<Self>) {
        match self.panes.focused() {
            PaneKind::Clipboard => {
                let removed = self.panes.clipboard.remove_selected();
                self.forget_clips(&removed, cx);
            }
            PaneKind::Files => self.trash_selected_files(cx),
            PaneKind::Notes => {}
        }
    }

    /// 把历史里的一条写回剪贴板，移到最前，并收起面板，回到原来的应用就能粘贴。
    pub fn copy_clip(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(mut entry) = self.panes.clipboard.items().get(index).cloned() else {
            return;
        };
        let item = match &entry.content {
            ClipContent::Text { text } => ClipboardItem::new_string(text.to_string()),
            ClipContent::Image { file } => match self.store.blobs().load(file) {
                Ok(image) => ClipboardItem::new_image(&image),
                Err(error) => {
                    log::error!("读不了图片 {file}：{error:#}");
                    return;
                }
            },
        };
        cx.write_to_clipboard(item);
        // 列表按时间排，移到最前面的就该是最新的时间。来源还是原来那个。
        entry.copied_at = Some(clipboard::now());
        // 轮询随后会读到同一条内容，它已经在最前面，不会重复记。
        self.record(entry, cx);
        self.panes.clipboard.select(0);
        self.dismiss_panel(cx);
    }

    /// 回车：对当前栏里选中的条目执行默认操作。
    pub fn activate_selection(&mut self, cx: &mut Context<Self>) {
        match self.panes.focused() {
            PaneKind::Clipboard => {
                if let Some(index) = self.panes.clipboard.cursor() {
                    self.copy_clip(index, cx);
                }
            }
            PaneKind::Files => self.open_selected_files(cx),
            PaneKind::Notes => {}
        }
    }

    pub fn panel(&self) -> &PanelState {
        &self.panel
    }

    pub fn toggle_panel(&mut self, requested_at: Instant, cx: &mut Context<Self>) {
        let effect = self.panel.toggle(Instant::now());
        log::debug!("切换面板 {effect:?}");
        self.show(effect, requested_at, cx);
    }

    pub fn open_panel(&mut self, requested_at: Instant, cx: &mut Context<Self>) {
        let effect = self.panel.open(Instant::now());
        log::debug!("打开面板 {effect:?}");
        self.show(effect, requested_at, cx);
    }

    fn show(&mut self, effect: Effect, requested_at: Instant, cx: &mut Context<Self>) {
        if effect == Effect::OpenWindow {
            // 上次的搜索不带到这次来。
            self.panes.search_clipboard("");
            self.refresh_files(cx);
            self.trim_history(cx);
            self.load_app_icons(cx);
            cx.emit(OpenPanel { requested_at });
        }
        self.apply(effect, cx);
    }

    pub fn dismiss_panel(&mut self, cx: &mut Context<Self>) {
        let effect = self.panel.dismiss(Instant::now());
        log::debug!("收起面板 {effect:?}");
        self.apply(effect, cx);
    }

    pub fn panel_blurred(&mut self, cx: &mut Context<Self>) {
        let effect = self.panel.blur(Instant::now());
        self.apply(effect, cx);
    }

    /// 从面板往外拖。开始后一定要跟着一次 [`Self::drag_ended`]。
    pub fn drag_started(&mut self) {
        self.panel.drag_started();
    }

    pub fn drag_left_panel(&mut self) {
        self.panel.drag_left_panel();
    }

    pub fn drag_returned(&mut self) {
        self.panel.drag_returned();
    }

    pub fn drag_ended(&mut self, cx: &mut Context<Self>) {
        let effect = self.panel.drag_ended(Instant::now());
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
