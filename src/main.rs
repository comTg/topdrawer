mod app;
mod platform;
mod store;
mod ui;

use std::sync::Arc;

use futures::{StreamExt, channel::mpsc};
use gpui::{App, AppContext, QuitMode, WindowingRequest};

use app::AppState;
use platform::{
    MacClipboardWatcher, MacFileOps, MacStatusItem, MacTrigger, PlatformEvent, StatusItem, Trigger,
};
use store::Store;

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("topdrawer=info"))
        .init();

    gpui_platform::application()
        // 在 macOS 上等于启动前就设为 Accessory，Dock 图标不会闪一下。
        .with_windowing(WindowingRequest::Headless)
        .with_quit_mode(QuitMode::Explicit)
        .run(start);
}

fn start(cx: &mut App) {
    let store = Store::default_dir().and_then(|dir| Store::open(&dir, cx.background_executor()));
    let store = match store {
        Ok(store) => store,
        Err(error) => {
            // 存不了东西还继续跑，用户写的笔记会丢。
            log::error!("启动不了：{error:#}");
            return cx.quit();
        }
    };
    let state = cx.new(|cx| AppState::new(store, Arc::new(MacFileOps), cx));
    ui::init(&state, cx);
    app::watch_clipboard(&state, MacClipboardWatcher::general(), cx);

    let (sender, mut events) = mpsc::unbounded();
    let trigger = keep_or_log(MacTrigger::start(sender.clone()));
    let status_item = keep_or_log(MacStatusItem::install(sender));

    cx.spawn(async move |cx| {
        // 这两个对象释放后快捷键和图标就失效，跟着事件循环一起活着。
        let _alive = (trigger, status_item);
        while let Some(event) = events.next().await {
            cx.update(|cx| match event {
                PlatformEvent::TogglePanel { at } => {
                    state.update(cx, |state, cx| state.toggle_panel(at, cx));
                }
                PlatformEvent::OpenPanel { at } => {
                    state.update(cx, |state, cx| state.open_panel(at, cx));
                }
                PlatformEvent::ClosePanel => state.update(cx, AppState::dismiss_panel),
                PlatformEvent::ClearClipboardHistory => {
                    state.update(cx, AppState::clear_history);
                }
                PlatformEvent::Quit => cx.quit(),
            });
        }
    })
    .detach();
}

/// 快捷键和菜单栏图标坏了一个，另一个还能用，所以只记日志，不退出。
fn keep_or_log<T>(result: anyhow::Result<T>) -> Option<T> {
    result.inspect_err(|error| log::error!("{error:#}")).ok()
}
