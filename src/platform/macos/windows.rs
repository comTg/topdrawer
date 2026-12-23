use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::{NSApplication, NSWindow, NSWindowStyleMask};

/// 正显示着的、不是 GPUI 开的窗口，也就是 Sparkle 的更新窗口。
pub fn from_others(main_thread: MainThreadMarker) -> Vec<Retained<NSWindow>> {
    NSApplication::sharedApplication(main_thread)
        .windows()
        .into_iter()
        .filter(|window| {
            // 菜单栏图标也是一个窗口，它没有标题栏。
            window.isVisible()
                && window.styleMask().contains(NSWindowStyleMask::Titled)
                && !window.class().name().to_bytes().starts_with(b"GPUI")
        })
        .collect()
}
