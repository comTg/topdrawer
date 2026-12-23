//! GPUI 的按键换成系统快捷键用的物理按键，注册快捷键和菜单显示都用它。

use anyhow::Context as _;
use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use gpui::Keystroke;

use crate::text::tr;

pub fn physical(shortcut: &Keystroke) -> anyhow::Result<(Modifiers, Code)> {
    let pressed = shortcut.modifiers;
    let mut modifiers = Modifiers::empty();
    modifiers.set(Modifiers::CONTROL, pressed.control);
    modifiers.set(Modifiers::ALT, pressed.alt);
    modifiers.set(Modifiers::SHIFT, pressed.shift);
    modifiers.set(Modifiers::META, pressed.platform);
    let key: HotKey = shortcut
        .key
        .parse()
        .ok()
        .context(tr("不能当快捷键", "can't be used as a shortcut"))?;
    Ok((modifiers, key.key))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(key: &str) -> Option<Code> {
        let shortcut = Keystroke {
            key: key.into(),
            ..Default::default()
        };
        physical(&shortcut).ok().map(|(_, code)| code)
    }

    #[test]
    fn modifiers_are_kept() {
        let shortcut = Keystroke::parse("ctrl-alt-shift-cmd-d").unwrap();
        let all = Modifiers::CONTROL | Modifiers::ALT | Modifiers::SHIFT | Modifiers::META;
        assert_eq!(physical(&shortcut).unwrap(), (all, Code::KeyD));
    }

    #[test]
    fn knows_the_names_gpui_gives_to_keys() {
        for key in ('a'..='z').chain('0'..='9').chain("`-=[]\\;',./".chars()) {
            assert!(code(&key.to_string()).is_some(), "{key}");
        }
        for (key, expected) in [
            ("space", Code::Space),
            ("enter", Code::Enter),
            ("tab", Code::Tab),
            ("backspace", Code::Backspace),
            ("delete", Code::Delete),
            ("up", Code::ArrowUp),
            ("left", Code::ArrowLeft),
            ("home", Code::Home),
            ("end", Code::End),
            ("pageup", Code::PageUp),
            ("pagedown", Code::PageDown),
            ("f1", Code::F1),
            ("f12", Code::F12),
        ] {
            assert_eq!(code(key), Some(expected), "{key}");
        }
        assert_eq!(code("é"), None);
    }
}
