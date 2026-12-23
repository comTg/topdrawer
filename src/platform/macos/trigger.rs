use std::time::Instant;

use anyhow::{Context as _, anyhow};
use global_hotkey::{Error, GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState, hotkey::HotKey};
use gpui::Keystroke;

use super::{hotkey, top_edge::TopEdge};
use crate::platform::{EventSender, PlatformEvent, Trigger};

pub struct MacTrigger {
    /// 释放它就会注销快捷键。第一次设快捷键时才建。
    manager: Option<GlobalHotKeyManager>,
    current: Option<HotKey>,
    _top_edge: Option<TopEdge>,
}

impl MacTrigger {
    /// 顶端手势马上生效，快捷键等 [`Trigger::set_shortcut`]。
    pub fn start(events: EventSender) -> Self {
        // 顶端手势用不了，快捷键还能用。
        let top_edge = TopEdge::watch(events.clone())
            .inspect_err(|error| log::error!("{error:#}"))
            .ok();
        GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
            if event.state() == HotKeyState::Pressed {
                let at = Instant::now();
                events
                    .unbounded_send(PlatformEvent::TogglePanel { at })
                    .ok();
            }
        }));
        Self {
            manager: None,
            current: None,
            _top_edge: top_edge,
        }
    }
}

impl Trigger for MacTrigger {
    fn set_shortcut(&mut self, shortcut: Option<&Keystroke>) -> anyhow::Result<()> {
        if self.manager.is_none() {
            self.manager = Some(GlobalHotKeyManager::new().context("注册不了")?);
        }
        let manager = self.manager.as_ref().context("注册不了")?;
        if let Some(old) = self.current.take() {
            manager.unregister(old).context("旧的停不掉")?;
        }
        let Some(shortcut) = shortcut else {
            return Ok(());
        };
        let (modifiers, key) = hotkey::physical(shortcut)?;
        let hotkey = HotKey::new(Some(modifiers), key);
        manager.register(hotkey).map_err(|error| match error {
            Error::AlreadyRegistered(_) => anyhow!("已经被别的应用占用"),
            error => anyhow!("注册不了：{error}"),
        })?;
        self.current = Some(hotkey);
        Ok(())
    }
}
