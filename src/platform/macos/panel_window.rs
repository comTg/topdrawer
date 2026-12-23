use gpui::DisplayId;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSEvent, NSScreen};
use objc2_foundation::{NSNumber, NSPointInRect, ns_string};

use crate::platform::PanelWindow;

pub struct MacPanelWindow;

impl PanelWindow for MacPanelWindow {
    fn display_under_pointer(&self) -> Option<DisplayId> {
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
}
