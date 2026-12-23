//! 屏幕顶端的手势：向下滚打开，向上滚收起，拖着文件靠上来也打开。

use std::{cell::RefCell, ptr::NonNull, rc::Rc, time::Instant};

use anyhow::Context as _;
use block2::RcBlock;
use objc2::{MainThreadMarker, rc::Retained, runtime::AnyObject};
use objc2_app_kit::{
    NSEvent, NSEventMask, NSEventPhase, NSEventType, NSPasteboard, NSPasteboardNameDrag,
};
use objc2_foundation::{NSArray, NSString};

use super::screen;
use crate::platform::{EventSender, PlatformEvent};

/// 累计滚过这么多点才算数，滚轮是两格。
const THRESHOLD: f64 = 20.;
/// 滚轮一格算多少点，和系统的换算一致。
const LINE: f64 = 10.;
/// 停顿超过这么多秒就重新累计。
const PAUSE: f64 = 0.3;

/// 存活期间有效。
pub struct TopEdge {
    monitors: Vec<Retained<AnyObject>>,
}

impl TopEdge {
    pub fn watch(events: EventSender) -> anyhow::Result<Self> {
        let mask =
            NSEventMask::ScrollWheel | NSEventMask::LeftMouseDown | NSEventMask::LeftMouseDragged;
        let gestures = Rc::new(RefCell::new(Gestures::new(
            NSPasteboard::pasteboardWithName(drag_pasteboard()),
        )));
        let handle = move |event: &NSEvent| {
            if let Some(event) = gestures.borrow_mut().handle(event) {
                events.unbounded_send(event).ok();
            }
        };

        let elsewhere = {
            let handle = handle.clone();
            RcBlock::new(move |event: NonNull<NSEvent>| {
                // SAFETY: AppKit 保证回调期间事件对象有效。
                handle(unsafe { event.as_ref() });
            })
        };
        let ours = RcBlock::new(move |event: NonNull<NSEvent>| {
            // SAFETY: AppKit 保证回调期间事件对象有效。
            handle(unsafe { event.as_ref() });
            event.as_ptr()
        });
        // 全局监听收不到发给自己窗口的事件，而菜单栏图标和面板都是自己的窗口，所以两个都要。
        let mut this = Self {
            monitors: Vec::new(),
        };
        let monitor = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(mask, &elsewhere);
        this.monitors
            .push(monitor.context("监听不了其他应用的滚轮和鼠标")?);
        // SAFETY: 返回的就是传进来的事件，一定是有效指针。
        let monitor = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(mask, &ours) };
        this.monitors
            .push(monitor.context("监听不了自己窗口的滚轮和鼠标")?);
        Ok(this)
    }
}

impl Drop for TopEdge {
    fn drop(&mut self) {
        for monitor in &self.monitors {
            // SAFETY: 这些对象都是上面两个 `add…Monitor` 返回的，各自只移除一次。
            unsafe { NSEvent::removeMonitor(monitor) };
        }
    }
}

struct Gestures {
    scroll: Scroll,
    drag: FileDrag,
}

impl Gestures {
    fn new(drag_pasteboard: Retained<NSPasteboard>) -> Self {
        Self {
            scroll: Scroll::default(),
            drag: FileDrag::new(drag_pasteboard),
        }
    }

    fn handle(&mut self, event: &NSEvent) -> Option<PlatformEvent> {
        let at_top = || MainThreadMarker::new().is_some_and(screen::pointer_at_top);
        let open = || PlatformEvent::OpenPanel { at: Instant::now() };
        match event.r#type() {
            NSEventType::ScrollWheel => {
                let distance = pulled_down(event)?;
                if !at_top() {
                    return None;
                }
                self.scroll
                    .add(distance, event.timestamp())
                    .map(|direction| match direction {
                        Direction::Down => open(),
                        Direction::Up => PlatformEvent::ClosePanel,
                    })
            }
            NSEventType::LeftMouseDown => {
                self.drag.mouse_down();
                None
            }
            // 先看便宜的：平时拖窗口、选文字都停在第一个条件。
            NSEventType::LeftMouseDragged => {
                (self.drag.started() && at_top() && self.drag.take_files()).then(open)
            }
            _ => None,
        }
    }
}

/// 手指或滚轮往下走了多少点，往上是负数。惯性滚动和横向滚动不算。
fn pulled_down(event: &NSEvent) -> Option<f64> {
    if event.momentumPhase() != NSEventPhase::None {
        return None;
    }
    let vertical = event.scrollingDeltaY();
    if vertical == 0. || vertical.abs() <= event.scrollingDeltaX().abs() {
        return None;
    }
    let points = if event.hasPreciseScrollingDeltas() {
        vertical
    } else {
        // 滚轮有加速，慢慢滚一格只报 0.1 行，至少按一格算。
        vertical.signum() * vertical.abs().max(1.) * LINE
    };
    // 正数是内容往下走。开着「自然滚动」时内容跟着手指走，关掉时反过来。
    Some(if event.isDirectionInvertedFromDevice() {
        points
    } else {
        -points
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Direction {
    Down,
    Up,
}

#[derive(Default)]
struct Scroll {
    distance: f64,
    last: f64,
}

impl Scroll {
    /// `at` 是事件的时间戳，单位秒。
    fn add(&mut self, distance: f64, at: f64) -> Option<Direction> {
        if at - self.last > PAUSE || distance * self.distance < 0. {
            self.distance = 0.;
        }
        self.last = at;
        self.distance += distance;
        if self.distance.abs() < THRESHOLD {
            return None;
        }
        let distance = std::mem::take(&mut self.distance);
        Some(if distance > 0. {
            Direction::Down
        } else {
            Direction::Up
        })
    }
}

/// 有没有在拖文件。
///
/// 系统不会通知别的应用开始了拖拽，但拖拽的内容都写在一个公用的剪贴板上：
/// 按下鼠标之后它变过，说明这次按下开始了一次拖拽。拖完以后内容还留在上面，所以只看内容不够。
struct FileDrag {
    pasteboard: Retained<NSPasteboard>,
    seen: isize,
}

impl FileDrag {
    fn new(pasteboard: Retained<NSPasteboard>) -> Self {
        let seen = pasteboard.changeCount();
        Self { pasteboard, seen }
    }

    fn mouse_down(&mut self) {
        self.seen = self.pasteboard.changeCount();
    }

    fn started(&self) -> bool {
        self.pasteboard.changeCount() != self.seen
    }

    /// 拖的是不是文件。问过之后 [`Self::started`] 就变回 `false`，每次拖拽只报一次。
    fn take_files(&mut self) -> bool {
        self.seen = self.pasteboard.changeCount();
        let files = NSArray::from_slice(&[file_names_type()]);
        self.pasteboard.availableTypeFromArray(&files).is_some()
    }
}

fn drag_pasteboard() -> &'static NSString {
    // SAFETY: 这是 AppKit 导出的字符串常量，进程运行期间一直有效。
    unsafe { NSPasteboardNameDrag }
}

/// GPUI 只接这一种，拖的东西给不出它，面板打开了也接不住。
#[expect(deprecated, reason = "GPUI 0.3.0 用的就是它")]
fn file_names_type() -> &'static NSString {
    // SAFETY: 这是 AppKit 导出的字符串常量，进程运行期间一直有效。
    unsafe { objc2_app_kit::NSFilenamesPboardType }
}

#[cfg(test)]
mod tests {
    use objc2::runtime::ProtocolObject;
    use objc2_core_graphics::{CGEvent, CGEventField, CGScrollEventUnit};
    use objc2_foundation::{NSURL, ns_string};

    use super::*;

    /// 「自然滚动」标记，头文件里没有公开。
    const INVERTED: CGEventField = CGEventField(137);

    /// 造一个滚动事件，只用来解析，不发给系统。
    fn scroll(
        unit: CGScrollEventUnit,
        delta: i32,
        natural: bool,
    ) -> objc2_core_foundation::CFRetained<CGEvent> {
        let event = CGEvent::new_scroll_wheel_event2(None, unit, 2, delta, 0, 0).unwrap();
        CGEvent::set_integer_value_field(Some(&event), INVERTED, natural.into());
        event
    }

    fn parse(event: &CGEvent) -> Option<f64> {
        pulled_down(&NSEvent::eventWithCGEvent(event).unwrap())
    }

    #[test]
    fn direction_follows_the_hand_not_the_content() {
        for unit in [CGScrollEventUnit::Pixel, CGScrollEventUnit::Line] {
            // 手往下：自然滚动时内容往下（正），传统方向时内容往上（负）。
            assert!(parse(&scroll(unit, 3, true)).unwrap() > 0.);
            assert!(parse(&scroll(unit, -3, false)).unwrap() > 0.);
            assert!(parse(&scroll(unit, -3, true)).unwrap() < 0.);
            assert!(parse(&scroll(unit, 3, false)).unwrap() < 0.);
        }
    }

    #[test]
    fn a_slow_wheel_notch_counts_as_a_whole_line() {
        let event = scroll(CGScrollEventUnit::Line, 1, true);
        CGEvent::set_double_value_field(
            Some(&event),
            CGEventField::ScrollWheelEventFixedPtDeltaAxis1,
            0.1,
        );
        assert_eq!(parse(&event), Some(LINE));
    }

    #[test]
    fn momentum_and_sideways_scrolling_are_ignored() {
        let event = scroll(CGScrollEventUnit::Pixel, 30, true);
        assert!(parse(&event).is_some());
        CGEvent::set_integer_value_field(
            Some(&event),
            CGEventField::ScrollWheelEventMomentumPhase,
            2,
        );
        assert_eq!(parse(&event), None);

        let sideways =
            CGEvent::new_scroll_wheel_event2(None, CGScrollEventUnit::Pixel, 2, 5, 30, 0).unwrap();
        assert_eq!(parse(&sideways), None);
    }

    #[test]
    fn scrolling_adds_up_to_the_threshold() {
        let mut scroll = Scroll::default();
        assert_eq!(scroll.add(12., 1.0), None);
        assert_eq!(scroll.add(12., 1.1), Some(Direction::Down));
        // 触发后从头累计。
        assert_eq!(scroll.add(12., 1.2), None);
        // 换方向，前面的不算。
        assert_eq!(scroll.add(-12., 1.3), None);
        assert_eq!(scroll.add(-12., 1.4), Some(Direction::Up));
        // 停顿以后，前面的不算。
        assert_eq!(scroll.add(12., 2.0), None);
        assert_eq!(scroll.add(12., 2.5), None);
    }

    #[test]
    fn only_a_new_file_drag_counts() {
        let pasteboard = NSPasteboard::pasteboardWithUniqueName();
        let write_file = || {
            let url = NSURL::fileURLWithPath(ns_string!("/tmp/a.txt"));
            pasteboard.clearContents();
            let objects = NSArray::from_slice(&[ProtocolObject::from_ref(&*url)]);
            assert!(pasteboard.writeObjects(&objects));
        };
        write_file();
        let mut drag = FileDrag::new(pasteboard.clone());
        drag.mouse_down();
        assert!(!drag.started(), "上一次拖拽留下的文件不算");

        write_file();
        assert!(drag.started() && drag.take_files());
        assert!(!drag.started(), "同一次拖拽只报一次");

        drag.mouse_down();
        pasteboard.clearContents();
        // SAFETY: 这是 AppKit 导出的字符串常量，进程运行期间一直有效。
        let plain = unsafe { objc2_app_kit::NSPasteboardTypeString };
        pasteboard.setString_forType(ns_string!("选中的文字"), plain);
        assert!(drag.started() && !drag.take_files(), "拖的是文字");
    }

    /// 滚动和拖动时每个事件都会走一遍，不能慢。默认不跑：
    /// `cargo test top_edge_cost -- --ignored --nocapture`
    #[test]
    #[ignore = "只用来测速度"]
    fn top_edge_cost() {
        // SAFETY: 只读屏幕信息，不碰界面；测试进程里没有别的线程在用 AppKit。
        let main_thread = unsafe { MainThreadMarker::new_unchecked() };
        // 第一次要初始化 AppKit，不算在内。
        screen::pointer_at_top(main_thread);
        let started = Instant::now();
        for _ in 0..1000 {
            std::hint::black_box(screen::pointer_at_top(main_thread));
        }
        println!("判断指针在不在顶端：每次 {:?}", started.elapsed() / 1000);
    }
}
