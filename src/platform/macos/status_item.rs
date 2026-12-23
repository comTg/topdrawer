use std::{sync::Arc, time::Instant};

use anyhow::Context as _;
use tray_icon::{
    Icon, TrayIcon, TrayIconBuilder,
    menu::{
        Menu, MenuEvent, MenuItem, PredefinedMenuItem,
        accelerator::{Accelerator, Code, Modifiers},
    },
};

use crate::platform::{EventSender, PlatformEvent, StatusItem};

const TOGGLE: &str = "toggle";
const CLEAR: &str = "clear";
const QUIT: &str = "quit";

pub struct MacStatusItem {
    /// 释放它图标就会消失。
    _tray: TrayIcon,
}

impl StatusItem for MacStatusItem {
    fn install(events: EventSender) -> anyhow::Result<Self> {
        let shortcut = Accelerator::new(Modifiers::CONTROL | Modifiers::ALT, Code::KeyD);
        let menu = Menu::with_items(&[
            &MenuItem::with_id(TOGGLE, "显示/隐藏", true, Some(shortcut)),
            &MenuItem::with_id(CLEAR, "清空剪贴板历史", true, None),
            &PredefinedMenuItem::separator(),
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
                QUIT => PlatformEvent::Quit,
                _ => return,
            };
            events.unbounded_send(event).ok();
        })));
        Ok(Self { _tray: tray })
    }
}

/// 临时图标：一个屏幕轮廓，上面三分之一填实。正式图标在第 8 步做。
fn icon() -> anyhow::Result<Icon> {
    const SIZE: u32 = 36;
    let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let inside = (3..33).contains(&x) && (6..30).contains(&y);
            let hollow = (6..30).contains(&x) && (15..27).contains(&y);
            let alpha = if inside && !hollow { 255 } else { 0 };
            rgba.extend([0, 0, 0, alpha]);
        }
    }
    Icon::from_rgba_with_scale(rgba, SIZE, SIZE, 2.).context("菜单栏图标数据不对")
}
