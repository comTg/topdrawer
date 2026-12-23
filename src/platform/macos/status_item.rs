use std::{sync::Arc, time::Instant};

use anyhow::Context as _;
use gpui::Keystroke;
use tray_icon::{
    Icon, TrayIcon, TrayIconBuilder,
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem, accelerator::Accelerator},
};

use super::hotkey;
use crate::platform::{EventSender, PlatformEvent, StatusItem};

const TOGGLE: &str = "toggle";
const CLEAR: &str = "clear";
const SETTINGS: &str = "settings";
const QUIT: &str = "quit";

pub struct MacStatusItem {
    /// 释放它图标就会消失。
    _tray: TrayIcon,
    toggle: MenuItem,
}

impl StatusItem for MacStatusItem {
    fn install(events: EventSender, shortcut: &Keystroke) -> anyhow::Result<Self> {
        let toggle = MenuItem::with_id(TOGGLE, "显示/隐藏", true, accelerator(shortcut));
        let menu = Menu::with_items(&[
            &toggle,
            &MenuItem::with_id(CLEAR, "清空剪贴板历史", true, None),
            &PredefinedMenuItem::separator(),
            &MenuItem::with_id(SETTINGS, "设置…", true, None),
            &MenuItem::with_id(QUIT, "退出", true, None),
        ])
        .context("创建菜单失败")?;
        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_icon_templated(icon()?)
            .build()
            .context("创建菜单栏图标失败")?;

        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            let event = match event.id().as_ref() {
                TOGGLE => PlatformEvent::TogglePanel { at: Instant::now() },
                CLEAR => PlatformEvent::ClearClipboardHistory,
                SETTINGS => PlatformEvent::OpenSettings,
                QUIT => PlatformEvent::Quit,
                _ => return,
            };
            events.unbounded_send(event).ok();
        })));
        Ok(Self {
            _tray: tray,
            toggle,
        })
    }

    fn show_shortcut(&self, shortcut: &Keystroke) {
        if let Err(error) = self.toggle.set_accelerator(accelerator(shortcut)) {
            log::error!("菜单里的快捷键没有更新：{error}");
        }
    }
}

fn accelerator(shortcut: &Keystroke) -> Option<Accelerator> {
    let (modifiers, key) = hotkey::physical(shortcut).ok()?;
    Some(Accelerator::new(modifiers, key))
}

/// 图标由 `scripts/draw-icons.swift` 画。
fn icon() -> anyhow::Result<Icon> {
    let png = include_bytes!("../../../assets/status-icon.png");
    let picture = image::load_from_memory(png)
        .context("菜单栏图标解码失败")?
        .into_rgba8();
    let (width, height) = picture.dimensions();
    Icon::from_rgba_with_scale(picture.into_raw(), width, height, 2.).context("菜单栏图标数据不对")
}
