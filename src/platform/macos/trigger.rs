use std::time::Instant;

use anyhow::Context as _;
use global_hotkey::{
    GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
    hotkey::{Code, HotKey, Modifiers},
};

use super::top_edge::TopEdge;
use crate::platform::{EventSender, PlatformEvent, Trigger};

pub struct MacTrigger {
    /// 释放它就会注销快捷键。
    _manager: GlobalHotKeyManager,
    _top_edge: Option<TopEdge>,
}

impl Trigger for MacTrigger {
    fn start(events: EventSender) -> anyhow::Result<Self> {
        // 顶端手势用不了，快捷键还能用。
        let top_edge = TopEdge::watch(events.clone())
            .inspect_err(|error| log::error!("{error:#}"))
            .ok();
        let manager = GlobalHotKeyManager::new().context("创建快捷键管理器失败")?;
        let hotkey = HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyD);
        manager
            .register(hotkey)
            .context("注册快捷键 ⌃⌥D 失败，可能被别的应用占用")?;
        GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
            if event.state() == HotKeyState::Pressed {
                let at = Instant::now();
                events
                    .unbounded_send(PlatformEvent::TogglePanel { at })
                    .ok();
            }
        }));
        Ok(Self {
            _manager: manager,
            _top_edge: top_edge,
        })
    }
}
