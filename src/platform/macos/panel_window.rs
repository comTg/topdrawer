use anyhow::{Context as _, bail};
use gpui::{DisplayId, Window};
use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSApplication, NSEvent, NSScreen, NSView, NSWindowAnimationBehavior, NSWindowStyleMask,
};
use objc2_foundation::{NSNumber, NSPointInRect, ns_string};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::platform::PanelWindow;

pub struct MacPanelWindow;

impl PanelWindow for MacPanelWindow {
    fn display_under_pointer() -> Option<DisplayId> {
        let main_thread = MainThreadMarker::new()?;
        let pointer = NSEvent::mouseLocation();
        let screen = NSScreen::screens(main_thread)
            .into_iter()
            .find(|screen| NSPointInRect(pointer, screen.frame()))?;
        // GPUI 的 DisplayId 就是 CGDirectDisplayID，也就是这个键里的数字。
        let id = screen
            .deviceDescription()
            .objectForKey(ns_string!("NSScreenNumber"))?
            .downcast::<NSNumber>()
            .ok()?
            .unsignedIntValue();
        Some(DisplayId::new(id.into()))
    }

    fn strip_chrome(window: &Window) -> anyhow::Result<()> {
        let handle = HasWindowHandle::window_handle(window)
            .map_err(|error| anyhow::anyhow!("拿不到窗口句柄：{error}"))?;
        let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
            bail!("不是 AppKit 窗口");
        };
        // SAFETY: GPUI 保证句柄指向它自己的 NSView，`window` 借用期间不会释放；GPUI 的窗口只在主线程上用。
        let view: &NSView = unsafe { handle.ns_view.cast().as_ref() };
        let window = view.window().context("视图还没放进窗口")?;

        window.setStyleMask(NSWindowStyleMask::NonactivatingPanel);
        window.setHasShadow(false);
        window.setAnimationBehavior(NSWindowAnimationBehavior::None);
        // 改 styleMask 会清掉第一响应者，不恢复就收不到按键。
        window.makeFirstResponder(Some(view));
        Ok(())
    }
    fn unhide() {
        if let Some(main_thread) = MainThreadMarker::new() {
            let app = NSApplication::sharedApplication(main_thread);
            if app.isHidden() {
                app.unhideWithoutActivation();
            }
        }
    }

    fn return_focus() {
        let Some(main_thread) = MainThreadMarker::new() else {
            return;
        };
        let app = NSApplication::sharedApplication(main_thread);
        if app.isActive() {
            // 隐藏自己，系统就会激活上一个应用。
            app.hide(None);
        }
    }
}
