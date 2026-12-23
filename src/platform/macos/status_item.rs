use std::{sync::Arc, time::Instant};

use anyhow::Context as _;
use gpui::Keystroke;
use tray_icon::{
    Icon, TrayIcon, TrayIconBuilder,
    menu::{IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, accelerator::Accelerator},
};

use super::hotkey;
use crate::{
    platform::{EventSender, PlatformEvent, StatusItem},
    text::tr,
};

const TOGGLE: &str = "toggle";
const CLEAR: &str = "clear";
const SETTINGS: &str = "settings";
const UPDATE: &str = "update";
const QUIT: &str = "quit";

pub struct MacStatusItem {
    /// 释放它图标就会消失。
    _tray: TrayIcon,
    toggle: MenuItem,
    items: Vec<MenuItem>,
}

fn label(id: &str) -> &'static str {
    match id {
        TOGGLE => tr("显示/隐藏", "Show/Hide"),
        CLEAR => tr("清空剪贴板历史", "Clear Clipboard History"),
        SETTINGS => tr("设置…", "Settings…"),
        UPDATE => tr("检查更新…", "Check for Updates…"),
        QUIT => tr("退出", "Quit"),
        _ => "",
    }
}

impl StatusItem for MacStatusItem {
    fn install(
        events: EventSender,
        shortcut: &Keystroke,
        can_update: bool,
    ) -> anyhow::Result<Self> {
        let toggle = MenuItem::with_id(TOGGLE, label(TOGGLE), true, accelerator(shortcut));
        let clear = MenuItem::with_id(CLEAR, label(CLEAR), true, None);
        let separator = PredefinedMenuItem::separator();
        let settings = MenuItem::with_id(SETTINGS, label(SETTINGS), true, None);
        let update = MenuItem::with_id(UPDATE, label(UPDATE), true, None);
        let quit = MenuItem::with_id(QUIT, label(QUIT), true, None);
        let mut items: Vec<&dyn IsMenuItem> = vec![&toggle, &clear, &separator, &settings];
        if can_update {
            items.push(&update);
        }
        items.push(&quit);
        let menu = Menu::with_items(&items).context("创建菜单失败")?;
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
                UPDATE => PlatformEvent::CheckForUpdates,
                QUIT => PlatformEvent::Quit,
                _ => return,
            };
            events.unbounded_send(event).ok();
        })));
        Ok(Self {
            _tray: tray,
            items: vec![toggle.clone(), clear, settings, update, quit],
            toggle,
        })
    }

    fn update_language(&self) {
        for item in &self.items {
            item.set_text(label(item.id().as_ref()));
        }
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
