//! 用户能改的设置：快捷键、历史条数、语言、开机启动。

use gpui::{Context, EventEmitter, Keystroke, Modifiers, SharedString};
use gpui_component::kbd::Kbd;
use serde::{Deserialize, Serialize};

use super::AppState;
use crate::{
    platform::{LanguageSetting, LoginItem, Trigger},
    text::{self, Language, tr},
};

pub const HISTORY_LIMITS: [usize; 4] = [20, 50, 100, 200];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    #[serde(with = "keystroke")]
    pub shortcut: Keystroke,
    pub history_limit: usize,
}

impl Default for Settings {
    fn default() -> Self {
        let modifiers = Modifiers {
            control: true,
            alt: true,
            ..Modifiers::none()
        };
        Self {
            // `⌃⌥Space` 是系统的「选择下一个输入法」，不能用。
            shortcut: Keystroke {
                modifiers,
                key: "d".into(),
                key_char: None,
            },
            history_limit: 50,
        }
    }
}

/// 存成 `ctrl-alt-d` 这样的文字。
mod keystroke {
    use gpui::{Keystroke, OperatingSystem};
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(value: &Keystroke, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&value.unparse(OperatingSystem::Mac))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Keystroke, D::Error> {
        let text = String::deserialize(deserializer)?;
        Keystroke::parse_with_os(&text, OperatingSystem::Mac).map_err(D::Error::custom)
    }
}

/// 快捷键变了，菜单里显示的也要跟着变。
pub struct ShortcutChanged;

impl EventEmitter<ShortcutChanged> for AppState {}

/// 换了界面语言。画在窗口里的会自己重画，别处的要跟着改。
pub struct LanguageChanged;

impl EventEmitter<LanguageChanged> for AppState {}

/// 设置和它们背后的系统功能。
pub struct Preferences {
    settings: Settings,
    language: Box<dyn LanguageSetting>,
    trigger: Box<dyn Trigger>,
    login_item: Box<dyn LoginItem>,
    shortcut_error: Option<SharedString>,
    login_item_error: Option<SharedString>,
}

impl Preferences {
    pub fn new(
        settings: Settings,
        trigger: Box<dyn Trigger>,
        login_item: Box<dyn LoginItem>,
        language: Box<dyn LanguageSetting>,
    ) -> Self {
        // 要在最前面，下面注册不了快捷键时就有文字要给用户看。
        text::set_language(language.preferred());
        let mut this = Self {
            settings,
            language,
            trigger,
            login_item,
            shortcut_error: None,
            login_item_error: None,
        };
        this.use_shortcut();
        this
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// 快捷键没设成的原因。
    pub fn shortcut_error(&self) -> Option<SharedString> {
        self.shortcut_error.clone()
    }

    /// 开机启动没改成的原因。
    pub fn login_item_error(&self) -> Option<SharedString> {
        self.login_item_error.clone()
    }

    /// 没打包时不支持，返回 `None`。
    pub fn launch_at_login(&self) -> Option<bool> {
        self.login_item.is_enabled()
    }

    /// 用户指定的语言，`None` 是跟随系统。
    pub fn language(&self) -> Option<Language> {
        self.language.chosen()
    }

    fn use_shortcut(&mut self) {
        let shortcut = &self.settings.shortcut;
        if let Err(error) = self.trigger.set_shortcut(Some(shortcut)) {
            self.shortcut_error = Some(cannot_use(shortcut, &error));
        }
    }
}

fn cannot_use(shortcut: &Keystroke, error: &anyhow::Error) -> SharedString {
    log::error!("快捷键 {} 不能用：{error:#}", Kbd::format(shortcut));
    format!("{} {error}", Kbd::format(shortcut)).into()
}

impl AppState {
    pub fn preferences(&self) -> &Preferences {
        &self.preferences
    }

    /// 开始录新的快捷键。旧的先停用，否则按到它会开合面板，录不下来。
    ///
    /// 之后一定要跟着 [`Self::set_shortcut`] 成功一次，或者 [`Self::stop_recording_shortcut`]。
    pub fn record_shortcut(&mut self) {
        self.preferences.shortcut_error = None;
        if let Err(error) = self.preferences.trigger.set_shortcut(None) {
            log::error!("旧的快捷键停不掉：{error:#}");
        }
    }

    /// 没录成，接着用原来的。
    pub fn stop_recording_shortcut(&mut self) {
        self.preferences.shortcut_error = None;
        self.preferences.use_shortcut();
    }

    /// 返回要不要结束录制。不能当快捷键的组合会说明原因，让用户接着按。
    pub fn set_shortcut(&mut self, pressed: &Keystroke, cx: &mut Context<Self>) -> bool {
        let preferences = &mut self.preferences;
        let Some(shortcut) = as_shortcut(pressed) else {
            preferences.shortcut_error =
                Some(tr("至少要两个修饰键", "Use at least two modifier keys").into());
            return false;
        };
        if let Err(error) = preferences.trigger.set_shortcut(Some(&shortcut)) {
            preferences.shortcut_error = Some(cannot_use(&shortcut, &error));
            return false;
        }
        preferences.shortcut_error = None;
        preferences.settings.shortcut = shortcut;
        self.store.save_settings(self.preferences.settings());
        cx.emit(ShortcutChanged);
        true
    }

    /// 改小了也不马上删，下次打开面板才删，点错了还能改回来。
    pub fn set_history_limit(&mut self, limit: usize, cx: &mut Context<Self>) {
        self.preferences.settings.history_limit = limit;
        self.store.save_settings(self.preferences.settings());
        cx.notify();
    }

    pub(super) fn trim_history(&mut self, cx: &mut Context<Self>) {
        let limit = self.preferences.settings.history_limit;
        let removed = self.panes.clipboard.trim(limit);
        if !removed.is_empty() {
            self.forget_clips(&removed, cx);
        }
    }

    /// `None` 是跟随系统。
    pub fn choose_language(&mut self, language: Option<Language>, cx: &mut Context<Self>) {
        self.preferences.language.choose(language);
        text::set_language(self.preferences.language.preferred());
        cx.emit(LanguageChanged);
        cx.notify();
    }

    pub fn set_launch_at_login(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.preferences.login_item_error = self
            .preferences
            .login_item
            .set_enabled(enabled)
            .inspect_err(|error| log::error!("开机启动没有改成：{error:#}"))
            .err()
            .map(|error| format!("{}{error}", tr("没有改成：", "Couldn't change it: ")).into());
        cx.notify();
    }
}

/// 按着 `⇧` 的符号键，GPUI 给的是上档字符，并且去掉了 `⇧`。按美式键盘换回来。
const SHIFTED: &str = "~!@#$%^&*()_+{}|:\"<>?";
const UNSHIFTED: &str = "`1234567890-=[]\\;',./";

/// 按下的组合能不能当全局快捷键。
///
/// 全局快捷键是独占的，`⌘C`、`⌃A` 这类被占了，所有应用都用不了，所以至少要两个修饰键。
fn as_shortcut(pressed: &Keystroke) -> Option<Keystroke> {
    let mut shortcut = Keystroke {
        key_char: None,
        ..pressed.clone()
    };
    shortcut.modifiers.function = false;
    let shifted = SHIFTED
        .chars()
        .position(|key| shortcut.key == key.to_string());
    if let Some(key) = shifted.and_then(|index| UNSHIFTED.chars().nth(index)) {
        shortcut.key = key.into();
        shortcut.modifiers.shift = true;
    }
    let key = shortcut.key.as_str();
    let is_function_key = key
        .strip_prefix('f')
        .is_some_and(|number| number.parse::<u8>().is_ok());
    (is_function_key || shortcut.modifiers.number_of_modifiers() >= 2).then_some(shortcut)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shortcut(pressed: &'static str) -> Option<String> {
        as_shortcut(&Keystroke::parse(pressed).unwrap()).map(|shortcut| Kbd::format(&shortcut))
    }

    #[test]
    fn needs_two_modifiers_unless_it_is_a_function_key() {
        assert_eq!(shortcut("ctrl-alt-d").as_deref(), Some("⌃⌥D"));
        assert_eq!(shortcut("cmd-shift-v").as_deref(), Some("⇧⌘V"));
        assert_eq!(shortcut("f5").as_deref(), Some("F5"));
        for common in ["d", "f", "cmd-c", "ctrl-a", "shift-d", "fn-ctrl-d"] {
            assert_eq!(shortcut(common), None, "{common}");
        }
    }

    #[test]
    fn shifted_symbols_become_the_key_itself() {
        assert_eq!(SHIFTED.len(), UNSHIFTED.len());
        assert_eq!(shortcut("ctrl-@").as_deref(), Some("⌃⇧2"));
        assert_eq!(shortcut("ctrl-?").as_deref(), Some("⌃⇧/"));
    }

    #[test]
    fn settings_file_format_is_stable() {
        let settings = Settings::default();
        let json = serde_json::to_string(&settings).unwrap();
        assert_eq!(json, r#"{"shortcut":"ctrl-alt-d","history_limit":50}"#);
        assert_eq!(serde_json::from_str::<Settings>(&json).unwrap(), settings);
        // 以后加了新的设置项，旧文件要能接着用。
        assert_eq!(serde_json::from_str::<Settings>("{}").unwrap(), settings);
    }

    #[test]
    fn every_recordable_key_survives_saving() {
        for key in UNSHIFTED
            .chars()
            .map(String::from)
            .chain(["space".into(), "f5".into()])
        {
            let mut settings = Settings::default();
            settings.shortcut.key = key;
            let json = serde_json::to_string(&settings).unwrap();
            assert_eq!(serde_json::from_str::<Settings>(&json).unwrap(), settings);
        }
    }
}
