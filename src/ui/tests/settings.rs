//! 设置窗口：录快捷键、历史条数、语言、开机启动。

use gpui::{Keystroke, Modifiers};
use gpui_component::kbd::Kbd;

use super::*;
use crate::{
    app::{LanguageChanged, OpenPanel},
    platform::{LanguageSetting, LoginItem, Trigger},
    text::{language, tr},
    ui::settings::{HEIGHT, SettingsView, WIDTH},
};

/// 假的系统快捷键、登录项和语言设置。克隆出来的指向同一份，测试用它看应用做了什么。
#[derive(Clone, Default)]
pub struct FakeSystem {
    shortcut: Rc<RefCell<Option<Keystroke>>>,
    login: Rc<Cell<Option<bool>>>,
    language: Rc<Cell<Option<Language>>>,
    /// 系统的语言，`None` 是测试现在用的那种。
    system_language: Rc<Cell<Option<Language>>>,
}

impl Trigger for FakeSystem {
    fn set_shortcut(&mut self, shortcut: Option<&Keystroke>) -> anyhow::Result<()> {
        *self.shortcut.borrow_mut() = None;
        if let Some(shortcut) = shortcut {
            let taken = tr("已经被别的应用占用", "is already used by another app");
            anyhow::ensure!(shortcut.key != "t", taken);
            *self.shortcut.borrow_mut() = Some(shortcut.clone());
        }
        Ok(())
    }
}

impl LoginItem for FakeSystem {
    fn is_enabled(&self) -> Option<bool> {
        self.login.get()
    }

    fn set_enabled(&self, enabled: bool) -> anyhow::Result<()> {
        self.login.set(Some(enabled));
        Ok(())
    }
}

impl LanguageSetting for FakeSystem {
    fn chosen(&self) -> Option<Language> {
        self.language.get()
    }

    fn preferred(&self) -> Language {
        let system = self.system_language.get();
        self.language.get().or(system).unwrap_or(language())
    }

    fn choose(&self, language: Option<Language>) {
        self.language.set(language);
    }
}

impl FakeSystem {
    pub fn bundled() -> Self {
        let this = Self::default();
        this.login.set(Some(false));
        this
    }

    fn shortcut(&self) -> Option<String> {
        self.shortcut.borrow().as_ref().map(Kbd::format)
    }
}

struct Fixture {
    dir: TempDir,
    system: FakeSystem,
    state: Entity<AppState>,
    window: VisualTestContext,
}

fn open_settings(cx: &mut TestAppContext) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let system = FakeSystem::bundled();
    let state = load_state_with(dir.path(), &cx.executor(), system.clone(), cx);
    let view = state.clone();
    cx.update(|cx| crate::ui::init(&view, cx));
    let window = cx.open_window(size(px(WIDTH), px(HEIGHT)), |window, cx| {
        SettingsView::new(view, window, cx)
    });
    let mut window = VisualTestContext::from_window(window.into(), cx);
    window.update(|window, _| window.activate_window());
    window.run_until_parked();
    Fixture {
        dir,
        system,
        state,
        window,
    }
}

impl Fixture {
    fn click(&mut self, name: &'static str) {
        let position = self.window.debug_bounds(name).unwrap().center();
        self.window.simulate_click(position, Modifiers::default());
        self.window.run_until_parked();
    }

    fn error(&self) -> Option<String> {
        self.state.read_with(&self.window, |state, _| {
            let error = state.preferences().shortcut_error();
            error.map(|error| error.to_string())
        })
    }

    fn history_limit(&self) -> usize {
        self.state.read_with(&self.window, |state, _| {
            state.preferences().settings().history_limit
        })
    }
}

#[gpui::test]
fn a_recorded_shortcut_takes_effect_and_survives_restart(cx: &mut TestAppContext) {
    let mut settings = open_settings(cx);
    assert_eq!(settings.system.shortcut().as_deref(), Some("⌃⌥D"));

    settings.click("shortcut");
    assert_eq!(settings.system.shortcut(), None, "录制时旧的要停用");
    settings.window.simulate_keystrokes("ctrl-shift-k");
    assert_eq!(settings.system.shortcut().as_deref(), Some("⌃⇧K"));
    // 录完以后，按键不再被截走。
    settings.window.simulate_keystrokes("cmd-shift-j");
    assert_eq!(settings.system.shortcut().as_deref(), Some("⌃⇧K"));

    let Fixture { dir, state, .. } = settings;
    quit(state, cx);
    let system = FakeSystem::default();
    let _state = load_state_with(dir.path(), &cx.executor(), system.clone(), cx);
    assert_eq!(system.shortcut().as_deref(), Some("⌃⇧K"));
}

#[gpui::test]
fn the_old_shortcut_can_be_recorded_again(cx: &mut TestAppContext) {
    let mut settings = open_settings(cx);
    settings.click("shortcut");
    settings.window.simulate_keystrokes("ctrl-alt-d");
    assert_eq!(settings.system.shortcut().as_deref(), Some("⌃⌥D"));
    assert_eq!(settings.error(), None);
}

#[gpui::test]
fn unusable_shortcuts_are_explained_and_recording_goes_on(cx: &mut TestAppContext) {
    let mut settings = open_settings(cx);
    settings.click("shortcut");
    settings.window.simulate_keystrokes("cmd-c");
    assert_eq!(settings.error().as_deref(), Some("至少要两个修饰键"));
    settings.window.simulate_keystrokes("ctrl-alt-t");
    assert_eq!(settings.error().as_deref(), Some("⌃⌥T 已经被别的应用占用"));
    settings.window.simulate_keystrokes("ctrl-alt-k");
    assert_eq!(settings.error(), None);
    assert_eq!(settings.system.shortcut().as_deref(), Some("⌃⌥K"));
}

#[gpui::test]
fn abandoning_a_recording_restores_the_old_shortcut(cx: &mut TestAppContext) {
    let mut settings = open_settings(cx);
    let old = Some("⌃⌥D".to_string());

    settings.click("shortcut");
    settings.window.simulate_keystrokes("ctrl-alt-t escape");
    assert_eq!(settings.system.shortcut(), old, "Esc");
    assert_eq!(settings.error(), None);
    assert_eq!(cx.windows().len(), 1, "这次 Esc 只取消录制，不关窗口");

    settings.click("shortcut");
    settings.click("history-limit");
    assert_eq!(settings.system.shortcut(), old, "点了别处");

    settings.click("shortcut");
    settings.window.deactivate_window();
    assert_eq!(settings.system.shortcut(), old, "切到别的应用");

    settings.click("shortcut");
    assert_eq!(settings.system.shortcut(), None);
    settings.window.update(|window, _| window.remove_window());
    settings.window.run_until_parked();
    assert_eq!(settings.system.shortcut(), old, "直接关掉窗口");
}

#[gpui::test]
fn escape_and_command_w_close_the_window(cx: &mut TestAppContext) {
    for key in ["escape", "cmd-w"] {
        let mut settings = open_settings(cx);
        settings.window.simulate_keystrokes(key);
        settings.window.run_until_parked();
        assert!(cx.windows().is_empty(), "{key}");
    }
}

#[gpui::test]
fn a_smaller_history_limit_waits_until_the_panel_opens(cx: &mut TestAppContext) {
    let (dir, state) = open_state(cx);
    state.update(cx, |state, cx| {
        state.dismiss_panel(cx);
        state.set_history_limit(5, cx);
    });
    wait(cx);
    assert_eq!(texts(&state, cx).len(), 20, "点错了还能改回来");

    let opened = Rc::new(Cell::new(0));
    let count = opened.clone();
    cx.update(|cx| {
        cx.subscribe(&state, move |_, _: &OpenPanel, _| {
            count.set(count.get() + 1)
        })
        .detach();
    });
    for _ in 0..2 {
        state.update(cx, |state, cx| state.open_panel(Instant::now(), cx));
    }
    assert_eq!(opened.get(), 1, "已经打开了就不再开");
    assert_eq!(texts(&state, cx).len(), 5);
    assert_eq!(texts(&state, cx)[0], "第 0 条", "留下的是最新的");
    wait(cx);
    let history = fs::read_to_string(dir.path().join("clipboard/history.json")).unwrap();
    assert!(!history.contains("第 5 条"));
}

#[gpui::test]
fn clicking_a_history_limit_saves_it(cx: &mut TestAppContext) {
    let mut settings = open_settings(cx);
    assert_eq!(settings.history_limit(), 50);
    let options = settings.window.debug_bounds("history-limit").unwrap();
    let last = point(options.right() - px(12.), options.center().y);
    settings.window.simulate_click(last, Modifiers::default());
    assert_eq!(settings.history_limit(), 200);
    wait(cx);
    let saved = fs::read_to_string(settings.dir.path().join("settings.json")).unwrap();
    assert!(saved.contains("200"), "{saved}");
}

#[gpui::test]
fn launch_at_login_follows_the_system(cx: &mut TestAppContext) {
    let mut settings = open_settings(cx);
    settings.click("launch-at-login");
    assert_eq!(settings.system.login.get(), Some(true));
    settings.click("launch-at-login");
    assert_eq!(settings.system.login.get(), Some(false));

    // 切出去再回来，要重新问一次系统；没打包时不显示这一行。
    settings.system.login.set(None);
    settings.window.deactivate_window();
    assert!(settings.window.debug_bounds("launch-at-login").is_none());
}

#[gpui::test]
fn switching_the_language_takes_effect_at_once(cx: &mut TestAppContext) {
    let mut settings = open_settings(cx);
    settings.system.system_language.set(Some(Language::Chinese));
    // 三段：跟随系统、中文、English，点最右边或最左边。
    let click_end = |settings: &mut Fixture, right: bool| {
        let bounds = settings.window.debug_bounds("language").unwrap();
        let x = if right {
            bounds.right() - px(12.)
        } else {
            bounds.left() + px(12.)
        };
        let position = point(x, bounds.center().y);
        settings
            .window
            .simulate_click(position, Modifiers::default());
        settings.window.run_until_parked();
    };
    let changes = Rc::new(Cell::new(0));
    let count = changes.clone();
    let state = settings.state.clone();
    settings.window.update(|_, cx| {
        cx.subscribe(&state, move |_, _: &LanguageChanged, _| {
            count.set(count.get() + 1);
        })
        .detach();
    });

    click_end(&mut settings, true);
    assert_eq!(settings.system.language.get(), Some(Language::English));
    assert_eq!(language(), Language::English);
    assert_eq!(settings.window.window_title().unwrap(), "Settings");
    assert_eq!(changes.get(), 1, "菜单栏菜单靠它更新");

    // 重启后保持。
    set_language(Language::Chinese);
    let dir = tempfile::tempdir().unwrap();
    let system = settings.system.clone();
    let executor = settings.window.executor();
    load_state_with(dir.path(), &executor, system, &mut settings.window);
    assert_eq!(language(), Language::English);

    click_end(&mut settings, false);
    assert_eq!(settings.system.language.get(), None);
    assert_eq!(language(), Language::Chinese);
    assert_eq!(settings.window.window_title().unwrap(), "设置");
}
