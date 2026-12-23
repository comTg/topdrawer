mod app;
mod platform;
mod store;
mod ui;

use gpui::{QuitMode, WindowingRequest};

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("topdrawer=info"))
        .init();

    gpui_platform::application()
        // 在 macOS 上等于启动前就设为 Accessory，Dock 图标不会闪一下。
        .with_windowing(WindowingRequest::Headless)
        .with_quit_mode(QuitMode::Explicit)
        .run(|cx| {
            ui::init(cx);
            ui::open_panel(cx);
        });
}
