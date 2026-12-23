mod app;
mod platform;
mod store;
mod text;
mod ui;

use std::{rc::Rc, sync::Arc};

use futures::{StreamExt, channel::mpsc};
use gpui::{App, AppContext, QuitMode, WindowingRequest};

use app::{AppState, LanguageChanged, ShortcutChanged};
use platform::{
    MacClipboardWatcher, MacFileOps, MacLanguage, MacLoginItem, MacStatusItem, MacTrigger,
    MacUpdater, PlatformEvent, StatusItem, Updater,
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
    let (sender, mut events) = mpsc::unbounded();
    let trigger = MacTrigger::start(sender.clone());
    let state = cx.new(|cx| {
        AppState::new(
            store,
            Arc::new(MacFileOps),
            Box::new(trigger),
            Box::new(MacLoginItem),
            Box::new(MacLanguage::new()),
            cx,
        )
    });
    ui::init(&state, cx);
    app::watch_clipboard(&state, MacClipboardWatcher::general(), cx);

    let shortcut = state.read(cx).preferences().settings().shortcut.clone();
    let updater = MacUpdater::start(sender.clone());
    match MacStatusItem::install(sender, &shortcut, updater.is_some()) {
        // 图标跟着订阅一起活着，释放就会消失。
        Ok(status_item) => {
            let status_item = Rc::new(status_item);
            let same_item = status_item.clone();
            cx.subscribe(&state, move |_, _: &LanguageChanged, _| {
                same_item.update_language();
            })
            .detach();
            cx.subscribe(&state, move |state, _: &ShortcutChanged, cx| {
                let shortcut = &state.read(cx).preferences().settings().shortcut;
                status_item.show_shortcut(shortcut);
            })
            .detach();
        }
        // 没有图标，快捷键和顶端滚动还能用，不退出。
        Err(error) => log::error!("{error:#}"),
    }

    cx.spawn(async move |cx| {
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
                PlatformEvent::OpenSettings => ui::open_settings(&state, cx),
                PlatformEvent::CheckForUpdates => {
                    if let Some(updater) = &updater {
                        updater.check();
                    }
                }
                PlatformEvent::UpdateWindowsClosed => ui::return_focus(cx),
                PlatformEvent::Quit => cx.quit(),
            });
        }
    })
    .detach();
}
