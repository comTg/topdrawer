//! Sparkle 的加载和调用。
//!
//! 运行时才加载，编译期不链接：没打包时找不到它，应用照样能跑，只是不能更新。

use anyhow::{Context as _, anyhow};
use block2::RcBlock;
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::{Allocated, Retained},
    runtime::{AnyClass, AnyObject},
};
use objc2_foundation::{NSBundle, NSObject, NSRunLoop, NSString};

use super::windows;
use crate::platform::{EventSender, PanelWindow, PlatformEvent, Updater, macos::MacPanelWindow};

pub struct MacUpdater {
    controller: Retained<AnyObject>,
    /// Sparkle 只弱引用它，要自己留着。
    _presenter: Retained<Presenter>,
}

impl MacUpdater {
    /// 开始定时检查。没打包时返回 `None`。
    pub fn start(events: EventSender) -> Option<Self> {
        let frameworks = NSBundle::mainBundle().privateFrameworksPath()?;
        let framework = NSBundle::bundleWithPath(&NSString::from_str(&format!(
            "{frameworks}/Sparkle.framework"
        )))?;
        Self::load(&framework, events)
            .inspect_err(|error| log::error!("用不了自动更新：{error:#}"))
            .ok()
    }

    fn load(framework: &NSBundle, events: EventSender) -> anyhow::Result<Self> {
        let main_thread = MainThreadMarker::new().context("不在主线程上")?;
        let controller = controller_class(framework)?;
        let presenter = Presenter::new(events, main_thread);
        // SAFETY: 参数类型和 SPUStandardUpdaterController.h 里声明的一致；在主线程上调用。
        let controller = unsafe {
            let controller: Allocated<AnyObject> = msg_send![controller, alloc];
            msg_send![
                controller,
                initWithStartingUpdater: true,
                updaterDelegate: None::<&AnyObject>,
                userDriverDelegate: &*presenter,
            ]
        };
        Ok(Self {
            controller,
            _presenter: presenter,
        })
    }
}

impl Updater for MacUpdater {
    fn check(&self) {
        // 收起面板时可能把应用藏起来了，不放出来就看不到更新窗口。
        MacPanelWindow::unhide();
        // SAFETY: 参数类型和头文件里声明的一致；`self` 只能在主线程上建，也就只在主线程上用。
        unsafe {
            let _: () = msg_send![&self.controller, checkForUpdates: None::<&AnyObject>];
        }
    }
}

fn controller_class(framework: &NSBundle) -> anyhow::Result<&'static AnyClass> {
    // SAFETY: 框架在应用包里，和应用一起签名，加载时执行的是我们自己放进去的代码。
    unsafe { framework.loadAndReturnError() }
        .map_err(|error| anyhow!("加载不了 Sparkle：{}", error.localizedDescription()))?;
    AnyClass::get(c"SPUStandardUpdaterController").context("Sparkle 里没有要用的类")
}

define_class!(
    /// 决定更新窗口怎么出现。方法来自 `SPUStandardUserDriverDelegate`，Sparkle 按名字调用。
    // SAFETY: NSObject 没有子类化的要求；没有实现 `Drop`。
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = EventSender]
    struct Presenter;

    impl Presenter {
        /// 不声明的话，Sparkle 会往日志里写警告。
        #[unsafe(method(supportsGentleScheduledUpdateReminders))]
        fn supports_gentle_reminders(&self) -> bool {
            true
        }

        #[unsafe(method(standardUserDriverWillHandleShowingUpdate:forUpdate:state:))]
        fn will_show(&self, _by_sparkle: bool, _update: &AnyObject, _state: &AnyObject) {
            MacPanelWindow::unhide();
            // 这时窗口还没出来。
            next_turn(|main_thread| {
                for window in windows::from_others(main_thread) {
                    // 只调到最前面，不激活应用，用户正在打的字不会被打断。
                    window.orderFrontRegardless();
                }
            });
        }

        #[unsafe(method(standardUserDriverWillFinishUpdateSession))]
        fn will_finish(&self) {
            self.ivars()
                .unbounded_send(PlatformEvent::UpdateWindowsClosed)
                .ok();
        }
    }
);

impl Presenter {
    fn new(events: EventSender, main_thread: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(main_thread).set_ivars(events);
        // SAFETY: NSObject 的 `init` 没有前提条件。
        unsafe { msg_send![super(this), init] }
    }
}

/// 等当前这轮事件处理完再执行。
fn next_turn(action: impl Fn(MainThreadMarker) + 'static) {
    let block = RcBlock::new(move || {
        if let Some(main_thread) = MainThreadMarker::new() {
            action(main_thread);
        }
    });
    // SAFETY: 只在主线程上调用，块也在主线程上执行，不会跨线程。
    unsafe { NSRunLoop::mainRunLoop().performBlock(&block) };
}

#[cfg(test)]
mod tests {
    use std::ffi::CStr;

    use objc2::{ClassType, ffi, runtime::AnyProtocol, sel};

    use super::*;

    /// Sparkle 换版本后，确认要调用的方法都还在。要先跑过 `scripts/bundle.sh`：
    /// `cargo test sparkle -- --ignored`
    #[test]
    #[ignore = "要先跑 scripts/bundle.sh"]
    fn sparkle_still_has_what_we_call() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/target/bundle/topdrawer.app/Contents/Frameworks/Sparkle.framework"
        );
        let framework = NSBundle::bundleWithPath(&NSString::from_str(path)).expect("还没打包");
        let controller = controller_class(&framework).unwrap();
        for method in [
            sel!(initWithStartingUpdater:updaterDelegate:userDriverDelegate:),
            sel!(checkForUpdates:),
        ] {
            assert!(controller.instance_method(method).is_some(), "{method}");
        }

        // 我们实现的几个方法，名字、参数和返回值要和它声明的协议对得上。
        let protocol = AnyProtocol::get(c"SPUStandardUserDriverDelegate").unwrap();
        for method in [
            sel!(standardUserDriverWillHandleShowingUpdate:forUpdate:state:),
            sel!(standardUserDriverWillFinishUpdateSession),
            sel!(supportsGentleScheduledUpdateReminders),
        ] {
            // SAFETY: 协议和类都是运行时里登记过的，查不到时返回空指针，下面会检查。
            let (declared, ours) = unsafe {
                let declared =
                    ffi::protocol_getMethodDescription(protocol, method, false.into(), true.into());
                assert!(!declared.types.is_null(), "协议里没有 {method}");
                let ours = Presenter::class().instance_method(method).unwrap();
                (
                    CStr::from_ptr(declared.types),
                    CStr::from_ptr(ffi::method_getTypeEncoding(ours)),
                )
            };
            assert_eq!(types(declared), types(ours), "{method}");
        }
    }

    /// 类型编码里的数字是参数在栈上的位置，不用比。
    fn types(encoding: &CStr) -> String {
        let encoding = encoding.to_str().unwrap();
        encoding.chars().filter(|c| !c.is_ascii_digit()).collect()
    }
}
