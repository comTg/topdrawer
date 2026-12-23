use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::{NSEvent, NSScreen};
use objc2_foundation::{NSMouseInRect, NSPoint, NSRect};

/// 菜单栏自动隐藏时没有高度可用，只认屏幕最上沿这么多点。
const MIN_BAND: f64 = 2.;

/// 指针所在的屏幕。
pub fn under_pointer(main_thread: MainThreadMarker) -> Option<Retained<NSScreen>> {
    let pointer = NSEvent::mouseLocation();
    NSScreen::screens(main_thread)
        .into_iter()
        .find(|screen| contains(screen.frame(), pointer))
}

/// 指针在不在某块屏幕的菜单栏高度内。
pub fn pointer_at_top(main_thread: MainThreadMarker) -> bool {
    under_pointer(main_thread).is_some_and(|screen| {
        in_top_band(
            screen.frame(),
            screen.visibleFrame(),
            NSEvent::mouseLocation(),
        )
    })
}

/// 指针顶到最上沿时 `y` 等于屏幕上边界。`NSPointInRect` 把它算在外面，`NSMouseInRect` 算在里面。
fn contains(frame: NSRect, pointer: NSPoint) -> bool {
    NSMouseInRect(pointer, frame, false)
}

/// 坐标原点在左下角，`y` 朝上。
fn in_top_band(frame: NSRect, visible: NSRect, pointer: NSPoint) -> bool {
    let menu_bar = frame.max().y - visible.max().y;
    contains(frame, pointer) && frame.max().y - pointer.y <= menu_bar.max(MIN_BAND)
}

#[cfg(test)]
mod tests {
    use objc2_foundation::NSSize;

    use super::*;

    fn rect(x: f64, y: f64, width: f64, height: f64) -> NSRect {
        NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
    }

    #[test]
    fn top_band_is_the_menu_bar() {
        let frame = rect(0., 0., 2048., 1152.);
        let visible = rect(0., 60., 2048., 1067.);
        let at = |y| in_top_band(frame, visible, NSPoint::new(500., y));
        assert!(at(1152.), "顶到最上沿");
        assert!(at(1127.), "菜单栏下沿");
        assert!(!at(1126.));
        assert!(!at(0.));
    }

    #[test]
    fn hidden_menu_bar_leaves_only_the_edge() {
        let frame = rect(0., 0., 2048., 1152.);
        let at = |y| in_top_band(frame, frame, NSPoint::new(500., y));
        assert!(at(1152.) && at(1150.));
        assert!(!at(1149.));
    }

    /// 两块屏幕上下叠着时，下面那块的上沿归下面那块。
    #[test]
    fn stacked_screens_do_not_share_an_edge() {
        let lower = rect(0., 0., 1512., 982.);
        let upper = rect(-268., 982., 2048., 1152.);
        let edge = NSPoint::new(700., 982.);
        assert!(contains(lower, edge));
        assert!(!contains(upper, edge));
        assert!(contains(upper, NSPoint::new(700., 2134.)));
    }
}
