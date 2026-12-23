//! 视图测试，全部在 GPUI 的测试窗口里跑，不会在桌面上弹窗口。

mod files;
mod notes;
mod readme;
mod settings;

use std::{
    cell::{Cell, RefCell},
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui::{
    AppContext, BackgroundExecutor, ClipboardItem, Entity, HeadlessAppContext, Image, Pixels,
    Point, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, WindowAppearance, point,
    px, size,
};
use tempfile::TempDir;

use self::settings::FakeSystem;
use super::{
    panel::{PANEL_HEIGHT, PanelView},
    settings::{HEIGHT, SettingsView, WIDTH},
};
use crate::{
    app::{AppState, ClipContent, ClipEntry, PaneKind, SLIDE, watch_clipboard},
    platform::{ClipboardWatcher, FileOps, MacFileOps},
    store::{Session, Store},
    text::{Language, set_language},
};

const COLUMNS: [&str; 3] = ["Clipboard", "Files", "Notes"];
/// 比轮询间隔和写盘延迟都长。
const A_WHILE: Duration = Duration::from_secs(1);

/// 复制是真的；「废纸篓」是数据目录里的一个文件夹，不碰用户的废纸篓。
struct TestFileOps {
    trash: PathBuf,
}

impl FileOps for TestFileOps {
    fn copy(&self, from: &Path, to: &Path) -> anyhow::Result<()> {
        MacFileOps.copy(from, to)
    }

    fn trash(&self, path: &Path) -> anyhow::Result<()> {
        anyhow::ensure!(path.file_stem() != Some("删不掉".as_ref()), "没有权限");
        Ok(fs::rename(
            path,
            self.trash.join(path.file_name().unwrap()),
        )?)
    }

    fn icon(&self, path: &Path, points: f32) -> Option<Image> {
        MacFileOps.icon(path, points)
    }
}

/// 数据目录同时只能打开一次，重新打开之前要先用 [`quit`] 放掉旧的。
fn load_state(
    dir: &Path,
    executor: &BackgroundExecutor,
    cx: &mut impl AppContext,
) -> Entity<AppState> {
    load_state_with(dir, executor, FakeSystem::default(), cx)
}

fn load_state_with(
    dir: &Path,
    executor: &BackgroundExecutor,
    system: FakeSystem,
    cx: &mut impl AppContext,
) -> Entity<AppState> {
    let store = Store::open(dir, executor).unwrap();
    let trash = dir.join("trash");
    fs::create_dir_all(&trash).unwrap();
    let ops = Arc::new(TestFileOps { trash });
    cx.new(|cx| {
        AppState::new(
            store,
            ops,
            Box::new(system.clone()),
            Box::new(system.clone()),
            Box::new(system),
            cx,
        )
    })
}

/// 放掉应用状态，相当于进程退出。
fn quit(state: Entity<AppState>, cx: &mut TestAppContext) {
    let weak = state.downgrade();
    drop(state);
    cx.update(|cx| cx.shutdown());
    cx.run_until_parked();
    weak.assert_released();
}

/// 面板已经完全展开。
fn show_panel(state: &Entity<AppState>, cx: &mut impl AppContext) {
    cx.update_entity(state, |state, cx| {
        state.toggle_panel(Instant::now(), cx);
        state.panel_shown(cx);
    });
    // 状态机用真实时间，等滑入动画走完，否则面板还在窗口外面，点不到。
    std::thread::sleep(SLIDE);
}

/// 历史里有 20 条，暂存区有 3 个文件，面板已经展开。数据目录随返回值一起删掉。
fn open_state(cx: &mut TestAppContext) -> (TempDir, Entity<AppState>) {
    let dir = tempfile::tempdir().unwrap();
    let executor = cx.executor();
    let entries: Vec<_> = (0..20)
        .map(|n| ClipEntry::text(format!("第 {n} 条")))
        .collect();
    let store = Store::open(dir.path(), &executor).unwrap();
    store.save_history(&entries);
    store.flush();
    // 后写的排在前面，列表里是 a、b、c。
    for name in ["c.txt", "b.txt", "a.txt"] {
        fs::write(dir.path().join("files").join(name), name).unwrap();
    }
    drop(store);
    let state = load_state(dir.path(), &executor, cx);
    show_panel(&state, cx);
    (dir, state)
}

fn texts(state: &Entity<AppState>, cx: &TestAppContext) -> Vec<String> {
    state.read_with(cx, |state, _| {
        let items = state.panes.clipboard.items();
        let text = |entry: &ClipEntry| match &entry.content {
            ClipContent::Text { text } => text.to_string(),
            ClipContent::Image { file } => file.clone(),
        };
        items.iter().map(text).collect()
    })
}

fn wait(cx: &TestAppContext) {
    cx.executor().advance_clock(A_WHILE);
    cx.run_until_parked();
}

/// 和真实情况一样，窗口一打开就是面板的高度。先开大再缩小会让滚动位置归零。
fn open_view(state: &Entity<AppState>, cx: &mut TestAppContext) -> VisualTestContext {
    let state = state.clone();
    cx.update(|cx| super::init(&state, cx));
    let window = cx.open_window(size(px(2048.), px(PANEL_HEIGHT)), |window, cx| {
        PanelView::new(state, Instant::now(), window, cx)
    });
    let cx = VisualTestContext::from_window(window.into(), cx);
    cx.run_until_parked();
    cx
}

/// 名字见各处的 `debug_selector`。
fn item_center(window: &mut VisualTestContext, name: &str) -> Point<Pixels> {
    // GPUI 只收静态字符串，测试里漏掉几十个字节没关系。
    let bounds = window.debug_bounds(String::from(name).leak());
    bounds.unwrap_or_else(|| panic!("没有画出 {name}")).center()
}

#[gpui::test]
fn columns_split_any_width_evenly(cx: &mut TestAppContext) {
    let (_dir, state) = open_state(cx);
    let mut cx = open_view(&state, cx);
    for width in [1280., 1512., 2048., 3440.] {
        cx.simulate_resize(size(px(width), px(PANEL_HEIGHT)));
        cx.run_until_parked();
        let columns = COLUMNS.map(|name| cx.debug_bounds(name).unwrap());
        assert_eq!(columns[0].left(), px(0.));
        assert_eq!(columns[0].right(), columns[1].left());
        assert_eq!(columns[1].right(), columns[2].left());
        assert_eq!(columns[2].right(), px(width));
        for column in columns {
            // 除不尽时按像素取整，差不超过 1。
            assert!((column.size.width - px(width / 3.)).abs() <= px(1.));
        }
    }
}

#[gpui::test]
fn tab_moves_focus_and_arrows_move_selection(cx: &mut TestAppContext) {
    let (_dir, state) = open_state(cx);
    let mut cx = open_view(&state, cx);
    cx.simulate_keystrokes("down down");
    cx.simulate_keystrokes("tab");
    cx.simulate_keystrokes("down");
    state.read_with(&cx, |state, _| {
        assert_eq!(state.panes.focused(), PaneKind::Files);
        assert_eq!(state.panes.clipboard.cursor(), Some(1));
        assert_eq!(state.panes.files.cursor(), Some(0));
    });
    cx.simulate_keystrokes("shift-tab shift-tab");
    state.read_with(&cx, |state, _| {
        assert_eq!(state.panes.focused(), PaneKind::Notes);
    });
}

#[gpui::test]
fn clicking_a_file_selects_it_and_focuses_its_column(cx: &mut TestAppContext) {
    let (_dir, state) = open_state(cx);
    let mut cx = open_view(&state, cx);
    let second = item_center(&mut cx, "file-1");
    cx.simulate_click(second, Default::default());
    state.read_with(&cx, |state, _| {
        assert_eq!(state.panes.focused(), PaneKind::Files);
        assert_eq!(state.panes.files.cursor(), Some(1));
    });
}

#[gpui::test]
fn reopening_keeps_selection_scroll_and_focus(cx: &mut TestAppContext) {
    let (_dir, state) = open_state(cx);
    let offset = {
        let mut cx = open_view(&state, cx);
        for _ in 0..15 {
            cx.simulate_keystrokes("down");
        }
        cx.simulate_keystrokes("tab tab");
        let offset = state.read_with(&cx, |state, _| state.panes.clipboard.scroll().offset());
        assert!(offset.y < px(0.), "选中第 15 行时列表应该已经滚动");
        cx.update(|window, _| window.remove_window());
        offset
    };
    cx.run_until_parked();
    assert!(cx.windows().is_empty());

    let mut cx = open_view(&state, cx);
    state.read_with(&cx, |state, _| {
        assert_eq!(state.panes.clipboard.scroll().offset(), offset);
        assert_eq!(state.panes.clipboard.cursor(), Some(14));
        assert_eq!(state.panes.focused(), PaneKind::Notes);
    });
    // 焦点也要真的落在新窗口里，按键才有反应。
    cx.simulate_keystrokes("tab");
    state.read_with(&cx, |state, _| {
        assert_eq!(state.panes.focused(), PaneKind::Clipboard);
    });
}

#[gpui::test]
fn escape_removes_the_window_after_sliding_out(cx: &mut TestAppContext) {
    let (_dir, state) = open_state(cx);
    let mut cx = open_view(&state, cx);
    cx.simulate_keystrokes("escape");
    assert_eq!(cx.windows().len(), 1, "滑出动画期间窗口还在");
    cx.executor().advance_clock(SLIDE);
    cx.run_until_parked();
    assert!(cx.windows().is_empty());
}

#[gpui::test]
fn losing_focus_closes_the_panel(cx: &mut TestAppContext) {
    let (_dir, state) = open_state(cx);
    let mut cx = open_view(&state, cx);
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    cx.deactivate_window();
    cx.executor().advance_clock(SLIDE);
    cx.run_until_parked();
    state.read_with(&cx, |state, _| assert!(state.panel().is_closed()));
}

/// 每次 `copy` 之后就「变过」一次的假监视器，内容走 GPUI 测试平台自己的剪贴板。
#[derive(Clone, Default)]
struct FakeWatcher {
    changed: Rc<Cell<bool>>,
    private: Rc<Cell<bool>>,
    source: Rc<RefCell<Option<PathBuf>>>,
}

impl FakeWatcher {
    fn copy(&self, item: ClipboardItem, cx: &TestAppContext) {
        cx.write_to_clipboard(item);
        self.changed.set(true);
        wait(cx);
    }

    fn copy_text(&self, text: &str, cx: &TestAppContext) {
        self.copy(ClipboardItem::new_string(text.into()), cx);
    }
}

impl ClipboardWatcher for FakeWatcher {
    fn changed(&mut self) -> bool {
        self.changed.take()
    }

    fn is_private(&self) -> bool {
        self.private.get()
    }

    fn source(&self) -> Option<PathBuf> {
        self.source.borrow().clone()
    }
}

fn watched_state(dir: &TempDir, cx: &mut TestAppContext) -> (Entity<AppState>, FakeWatcher) {
    let executor = cx.executor();
    let state = load_state(dir.path(), &executor, cx);
    let watcher = FakeWatcher::default();
    cx.update(|cx| watch_clipboard(&state, watcher.clone(), cx));
    (state, watcher)
}

#[gpui::test]
fn copied_text_enters_history_once_and_survives_restart(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (state, watcher) = watched_state(&dir, cx);
    for text in ["a", "b", "c", "a"] {
        watcher.copy_text(text, cx);
    }
    assert_eq!(texts(&state, cx), ["a", "c", "b"]);

    quit(state, cx);
    let (state, _) = watched_state(&dir, cx);
    assert_eq!(texts(&state, cx), ["a", "c", "b"]);
}

#[gpui::test]
fn private_content_is_never_stored(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (state, watcher) = watched_state(&dir, cx);
    watcher.copy_text("公开", cx);
    watcher.private.set(true);
    watcher.copy_text("密码", cx);
    assert_eq!(texts(&state, cx), ["公开"]);
    let history = fs::read_to_string(dir.path().join("clipboard/history.json")).unwrap();
    assert!(!history.contains("密码"));
}

#[gpui::test]
fn copied_picture_is_stored_and_can_be_copied_back(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (state, watcher) = watched_state(&dir, cx);
    let picture = crate::store::png(800, 600);
    watcher.copy(ClipboardItem::new_image(&picture), cx);
    watcher.copy_text("后来的文字", cx);

    let file = texts(&state, cx)[1].clone();
    state.read_with(cx, |state, _| assert!(state.blobs().contains(&file)));
    state.update(cx, |state, cx| state.copy_clip(1, cx));
    assert_eq!(
        cx.read_from_clipboard(),
        Some(ClipboardItem::new_image(&picture))
    );
    assert_eq!(texts(&state, cx)[0], file);
}

#[gpui::test]
fn pictures_pushed_out_of_history_are_deleted(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (state, watcher) = watched_state(&dir, cx);
    watcher.copy(ClipboardItem::new_image(&crate::store::png(8, 8)), cx);
    let file = texts(&state, cx)[0].clone();
    for n in 0..50 {
        watcher.copy_text(&n.to_string(), cx);
    }
    assert_eq!(texts(&state, cx).len(), 50);
    state.read_with(cx, |state, _| assert!(!state.blobs().contains(&file)));
}

#[gpui::test]
fn enter_copies_the_selection_back_and_closes_the_panel(cx: &mut TestAppContext) {
    let (_dir, state) = open_state(cx);
    let mut window = open_view(&state, cx);
    window.simulate_keystrokes("down down down enter");
    assert_eq!(
        cx.read_from_clipboard(),
        Some(ClipboardItem::new_string("第 2 条".into()))
    );
    assert_eq!(texts(&state, cx)[..3], ["第 2 条", "第 0 条", "第 1 条"]);
    wait(cx);
    assert!(cx.windows().is_empty());
}

#[gpui::test]
fn clicking_a_history_row_copies_it(cx: &mut TestAppContext) {
    let (_dir, state) = open_state(cx);
    let mut window = open_view(&state, cx);
    let second = item_center(&mut window, "clip-1");
    window.simulate_click(second, Default::default());
    assert_eq!(
        cx.read_from_clipboard(),
        Some(ClipboardItem::new_string("第 1 条".into()))
    );
}

/// 鼠标移到第 `index` 条历史上。
fn hover_clip(window: &mut VisualTestContext, index: usize) {
    let row = item_center(window, &format!("clip-{index}"));
    window.simulate_mouse_move(row, None, Default::default());
    window.run_until_parked();
}

fn click(window: &mut VisualTestContext, name: &str) {
    let position = item_center(window, name);
    window.simulate_click(position, Default::default());
    window.run_until_parked();
}

#[gpui::test]
fn only_the_hovered_row_has_buttons(cx: &mut TestAppContext) {
    let (_dir, state) = open_state(cx);
    let mut window = open_view(&state, cx);
    assert!(window.debug_bounds("copy-clip").is_none());
    for index in [0, 2, 1] {
        hover_clip(&mut window, index);
        let row = window.debug_bounds(format!("clip-{index}").leak()).unwrap();
        for button in ["copy-clip", "delete-clip", "pin-clip"] {
            assert!(row.contains(&item_center(&mut window, button)), "{button}");
        }
    }
    let elsewhere = item_center(&mut window, "Notes");
    window.simulate_mouse_move(elsewhere, None, Default::default());
    window.run_until_parked();
    assert!(window.debug_bounds("copy-clip").is_none());

    // 滚动时鼠标没动，下面换了一条，按钮要跟过去。
    hover_clip(&mut window, 1);
    let position = item_center(&mut window, "clip-1");
    window.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.), px(-56.))),
        ..Default::default()
    });
    window.run_until_parked();
    let button = item_center(&mut window, "copy-clip");
    let row = window.debug_bounds("clip-3").unwrap();
    assert!(row.contains(&button));
}

#[gpui::test]
fn the_copy_button_does_the_same_as_clicking_the_row(cx: &mut TestAppContext) {
    let (_dir, state) = open_state(cx);
    let mut window = open_view(&state, cx);
    hover_clip(&mut window, 2);
    click(&mut window, "copy-clip");
    assert_eq!(
        cx.read_from_clipboard(),
        Some(ClipboardItem::new_string("第 2 条".into()))
    );
    wait(cx);
    assert!(cx.windows().is_empty());
}

#[gpui::test]
fn the_delete_button_removes_only_its_row(cx: &mut TestAppContext) {
    let (dir, state) = open_state(cx);
    let mut window = open_view(&state, cx);
    let before = cx.read_from_clipboard();
    window.simulate_keystrokes("down");
    hover_clip(&mut window, 2);
    // 鼠标不动，接着删下一条。
    click(&mut window, "delete-clip");
    click(&mut window, "delete-clip");
    assert_eq!(texts(&state, cx)[..3], ["第 0 条", "第 1 条", "第 4 条"]);
    assert_eq!(cx.read_from_clipboard(), before, "不该连带复制");
    state.read_with(cx, |state, _| {
        assert!(!state.panel().is_closed());
        assert_eq!(state.panes.clipboard.cursor(), Some(0), "选中的不变");
    });
    wait(cx);
    let history = fs::read_to_string(dir.path().join("clipboard/history.json")).unwrap();
    assert!(!history.contains("第 2 条") && !history.contains("第 3 条"));
}

#[gpui::test]
fn buttons_do_not_linger_after_their_row_is_gone(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (state, watcher) = watched_state(&dir, cx);
    watcher.copy_text("a", cx);
    show_panel(&state, cx);
    let mut window = open_view(&state, cx);
    hover_clip(&mut window, 0);
    click(&mut window, "delete-clip");
    let elsewhere = item_center(&mut window, "Notes");
    window.simulate_mouse_move(elsewhere, None, Default::default());
    watcher.copy_text("b", &window);
    assert!(window.debug_bounds("clip-0").is_some());
    assert!(window.debug_bounds("copy-clip").is_none());
}

#[gpui::test]
fn pinned_entries_survive_restart_and_clearing(cx: &mut TestAppContext) {
    let (dir, state) = open_state(cx);
    let mut window = open_view(&state, cx);
    let before = cx.read_from_clipboard();
    hover_clip(&mut window, 3);
    click(&mut window, "pin-clip");
    assert_eq!(texts(&state, cx)[..2], ["第 3 条", "第 0 条"]);
    assert_eq!(cx.read_from_clipboard(), before, "不该连带复制");

    // 从历史里复制别的，排在置顶的后面，选中的是它。
    state.update(cx, |state, cx| state.copy_clip(2, cx));
    assert_eq!(texts(&state, cx)[..3], ["第 3 条", "第 1 条", "第 0 条"]);
    state.read_with(cx, |state, _| {
        assert_eq!(state.panes.clipboard.cursor(), Some(1));
    });
    // 复制置顶的，它不动。
    state.update(cx, |state, cx| state.copy_clip(0, cx));
    assert_eq!(texts(&state, cx)[..2], ["第 3 条", "第 1 条"]);
    state.update(cx, AppState::clear_history);
    assert_eq!(texts(&state, cx), ["第 3 条"]);

    quit(state, cx);
    let executor = cx.executor();
    let state = load_state(dir.path(), &executor, cx);
    state.read_with(cx, |state, _| {
        assert!(state.panes.clipboard.items()[0].pinned);
    });
    // 再点一次就取消。
    show_panel(&state, cx);
    let mut window = open_view(&state, cx);
    hover_clip(&mut window, 0);
    click(&mut window, "pin-clip");
    state.update(cx, AppState::clear_history);
    assert!(texts(&state, cx).is_empty());
}

#[gpui::test]
fn copies_remember_where_and_when(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (state, watcher) = watched_state(&dir, cx);
    let from = |app: &str| *watcher.source.borrow_mut() = Some(app.into());
    let started = jiff::Timestamp::now().as_second();
    from("/Applications/A.app");
    watcher.copy_text("a", cx);
    from("/Applications/B.app");
    watcher.copy_text("b", cx);
    // 又复制了一次 a，这次是从 B 里。
    watcher.copy_text("a", cx);
    assert_eq!(texts(&state, cx), ["a", "b"]);

    // 从历史里点 b，来源不变。这时最前面的是用户正要粘贴的应用。
    from("/Applications/C.app");
    state.update(cx, |state, cx| state.copy_clip(1, cx));
    watcher.changed.set(true);
    wait(cx);

    quit(state, cx);
    let (state, _) = watched_state(&dir, cx);
    assert_eq!(texts(&state, cx), ["b", "a"]);
    state.read_with(cx, |state, _| {
        for entry in state.panes.clipboard.items() {
            assert_eq!(entry.app.as_deref(), Some("/Applications/B.app".as_ref()));
            assert!(entry.copied_at.unwrap() >= started);
        }
    });
}

/// 当前显示的历史。
fn shown(state: &Entity<AppState>, cx: &TestAppContext) -> Vec<String> {
    let all = texts(state, cx);
    state.read_with(cx, |state, _| {
        let visible = state.panes.clipboard.visible();
        visible.map(|(index, _)| all[index].clone()).collect()
    })
}

#[gpui::test]
fn searching_filters_history_and_enter_copies_the_match(cx: &mut TestAppContext) {
    let (_dir, state) = open_state(cx);
    let mut window = open_view(&state, cx);
    window.simulate_keystrokes("cmd-f");
    assert_eq!(shown(&state, cx).len(), 20, "还没输入时全部显示");
    window.simulate_input("1");
    let matches = ["第 1 条", "第 10 条", "第 11 条"];
    assert_eq!(shown(&state, cx)[..3], matches);
    assert_eq!(shown(&state, cx).len(), 11);

    // 第一条已经自动选中，往下两次是第三条。
    window.simulate_keystrokes("down down enter");
    assert_eq!(
        cx.read_from_clipboard(),
        Some(ClipboardItem::new_string("第 11 条".into()))
    );
    wait(cx);
    assert!(cx.windows().is_empty());

    show_panel(&state, cx);
    open_view(&state, cx);
    assert_eq!(shown(&state, cx).len(), 20, "搜索不带到下次");
}

#[gpui::test]
fn escape_leaves_the_search_before_closing_the_panel(cx: &mut TestAppContext) {
    let (_dir, state) = open_state(cx);
    // 从笔记里也能直接开始搜。
    let mut window = open_notes(&state, cx);
    window.simulate_keystrokes("cmd-f");
    window.simulate_input("19");
    assert_eq!(shown(&state, cx), ["第 19 条"]);
    assert_eq!(notes_text(&state, cx), "");

    window.simulate_keystrokes("escape");
    assert_eq!(shown(&state, cx).len(), 20);
    state.read_with(cx, |state, _| {
        assert_eq!(state.panes.clipboard.cursor(), Some(19), "选中的还在");
        assert!(!state.panel().is_closed());
    });
    // 焦点回到列表，按键照常。
    window.simulate_keystrokes("up escape");
    state.read_with(cx, |state, _| {
        assert_eq!(state.panes.clipboard.cursor(), Some(18));
    });
    wait(cx);
    assert!(cx.windows().is_empty());
}

#[gpui::test]
fn search_buttons_and_tab_keep_the_search_usable(cx: &mut TestAppContext) {
    let (_dir, state) = open_state(cx);
    let mut window = open_view(&state, cx);
    let search = item_center(&mut window, "search");
    window.simulate_click(search, Default::default());
    window.simulate_input("1");
    window.simulate_keystrokes("tab shift-tab");
    window.simulate_input("2");
    assert_eq!(shown(&state, cx), ["第 12 条"], "切回来接着输入");

    let close = item_center(&mut window, "close-search");
    window.simulate_click(close, Default::default());
    assert_eq!(shown(&state, cx).len(), 20);
}

#[gpui::test]
fn deleting_while_searching_moves_to_the_next_match(cx: &mut TestAppContext) {
    let (_dir, state) = open_state(cx);
    state.update(cx, |state, cx| {
        state.panes.search_clipboard("1");
        state.delete_selection(cx);
        assert_eq!(state.panes.clipboard.cursor(), Some(9), "第 10 条");
    });
    assert_eq!(shown(&state, cx)[..2], ["第 10 条", "第 11 条"]);
    state.update(cx, |state, cx| {
        state.panes.search_clipboard("19");
        state.delete_selection(cx);
        assert_eq!(state.panes.clipboard.cursor(), None);
        assert_eq!(state.panes.clipboard.items().len(), 18);
    });
}

#[gpui::test]
fn the_gear_closes_the_panel_and_opens_settings(cx: &mut TestAppContext) {
    let (_dir, state) = open_state(cx);
    let mut window = open_view(&state, cx);
    let gear = item_center(&mut window, "settings");
    window.simulate_click(gear, Default::default());
    wait(cx);
    state.read_with(cx, |state, _| {
        assert!(state.panel().is_closed());
        assert_eq!(state.panes.focused(), PaneKind::Clipboard, "不该切到笔记");
    });
    let windows = cx.windows();
    assert_eq!(windows.len(), 1);
    assert!(windows[0].downcast::<SettingsView>().is_some());
}

#[gpui::test]
fn backspace_deletes_history_for_good(cx: &mut TestAppContext) {
    let (dir, state) = open_state(cx);
    let mut window = open_view(&state, cx);
    window.simulate_keystrokes("down down backspace backspace");
    assert_eq!(texts(&state, cx)[..2], ["第 0 条", "第 3 条"]);
    wait(cx);
    let history = fs::read_to_string(dir.path().join("clipboard/history.json")).unwrap();
    assert!(!history.contains("第 1 条") && !history.contains("第 2 条"));
}

#[gpui::test]
fn clearing_history_removes_pictures_too(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (state, watcher) = watched_state(&dir, cx);
    watcher.copy(ClipboardItem::new_image(&crate::store::png(8, 8)), cx);
    watcher.copy_text("文字", cx);
    let picture = texts(&state, cx)[1].clone();

    state.update(cx, AppState::clear_history);
    wait(cx);
    assert!(texts(&state, cx).is_empty());
    state.read_with(cx, |state, _| assert!(!state.blobs().contains(&picture)));
    quit(state, cx);
    let (state, _) = watched_state(&dir, cx);
    assert!(texts(&state, cx).is_empty());
}

/// 打开面板，焦点已经在笔记里。
fn open_notes(state: &Entity<AppState>, cx: &mut TestAppContext) -> VisualTestContext {
    state.update(cx, |state, cx| {
        state.update_panes(cx, |panes| panes.focus(PaneKind::Notes));
    });
    open_view(state, cx)
}

/// 盘上的笔记，新的在前。
fn saved_notes(dir: &Path) -> Vec<String> {
    let entries = fs::read_dir(dir.join("notes")).unwrap();
    let mut paths: Vec<_> = entries.map(|entry| entry.unwrap().path()).collect();
    paths.sort_by(|a, b| b.cmp(a));
    let read = |path: &PathBuf| fs::read_to_string(path).unwrap();
    paths.iter().map(read).collect()
}

fn notes_text(state: &Entity<AppState>, cx: &TestAppContext) -> String {
    state.read_with(cx, |state, _| state.panes.notes.current().text.to_string())
}

#[gpui::test]
fn typing_in_notes_is_saved_to_disk(cx: &mut TestAppContext) {
    let (dir, state) = open_state(cx);
    let mut window = open_notes(&state, cx);
    window.simulate_input("买牛奶");
    window.simulate_keystrokes("enter");
    window.simulate_input("second line");
    assert_eq!(notes_text(&state, cx), "买牛奶\nsecond line");
    wait(cx);
    assert_eq!(saved_notes(dir.path()), ["买牛奶\nsecond line"]);
}

#[gpui::test]
fn notes_support_the_usual_editing_keys(cx: &mut TestAppContext) {
    let (_dir, state) = open_state(cx);
    let mut window = open_notes(&state, cx);
    window.simulate_input("abc");
    window.simulate_keystrokes("cmd-a cmd-c right cmd-v");
    assert_eq!(notes_text(&state, cx), "abcabc");
    window.simulate_keystrokes("cmd-z");
    assert_eq!(notes_text(&state, cx), "abc");
    window.simulate_keystrokes("cmd-shift-z");
    assert_eq!(notes_text(&state, cx), "abcabc");
    window.simulate_keystrokes("cmd-a cmd-x");
    assert_eq!(notes_text(&state, cx), "");
}

#[gpui::test]
fn tab_and_escape_still_work_inside_notes(cx: &mut TestAppContext) {
    let (_dir, state) = open_state(cx);
    let mut window = open_notes(&state, cx);
    let focused = |cx: &VisualTestContext| state.read_with(cx, |state, _| state.panes.focused());
    window.simulate_keystrokes("shift-tab");
    assert_eq!(focused(&window), PaneKind::Files);
    window.simulate_keystrokes("tab");
    assert_eq!(focused(&window), PaneKind::Notes);
    window.simulate_input("x");
    assert_eq!(notes_text(&state, cx), "x", "切回来以后输入框要真的有焦点");
    window.simulate_keystrokes("tab");
    assert_eq!(focused(&window), PaneKind::Clipboard);
    window.simulate_keystrokes("tab tab escape");
    wait(cx);
    assert!(cx.windows().is_empty());
}

#[gpui::test]
fn notes_cursor_survives_reopening(cx: &mut TestAppContext) {
    let (_dir, state) = open_state(cx);
    let mut window = open_notes(&state, cx);
    window.simulate_input("abcd");
    window.simulate_keystrokes("left left escape");
    wait(cx);
    assert!(cx.windows().is_empty());

    show_panel(&state, cx);
    let mut window = open_view(&state, cx);
    window.simulate_input("-");
    assert_eq!(notes_text(&state, cx), "ab-cd");
}

#[gpui::test]
fn quitting_writes_everything_and_restart_restores_it(cx: &mut TestAppContext) {
    let (dir, state) = open_state(cx);
    let mut window = open_notes(&state, cx);
    window.simulate_input("没到保存时间就退出");
    quit(state, cx);

    let executor = cx.executor();
    let state = load_state(dir.path(), &executor, cx);
    assert_eq!(notes_text(&state, cx), "没到保存时间就退出");
    state.read_with(cx, |state, _| {
        assert_eq!(state.panes.focused(), PaneKind::Notes);
    });
}

fn headless() -> HeadlessAppContext {
    HeadlessAppContext::with_platform(
        Arc::new(gpui_platform_apple::AppleTextSystem::new()),
        Arc::new(()),
        gpui_platform::current_headless_renderer,
    )
}

/// 离屏画出深浅两种外观，存到 `target/screenshots/`，给人看的，默认不跑：
/// `cargo test screenshot -- --ignored`
#[test]
#[ignore = "只用来看效果"]
fn screenshot() {
    let mut cx = headless();
    let output = concat!(env!("CARGO_MANIFEST_DIR"), "/target/screenshots");
    fs::create_dir_all(output).unwrap();

    let filled = tempfile::tempdir().unwrap();
    let executor = cx.background_executor().clone();
    fill_for_screenshot(filled.path(), &executor);
    let empty = tempfile::tempdir().unwrap();

    use PaneKind::{Clipboard, Files, Notes};
    use WindowAppearance::{Dark, Light};
    // 几份笔记，列表显示着和藏起来。
    let [listed, hidden] = [false, true].map(|note_list_hidden| {
        let dir = tempfile::tempdir().unwrap();
        fill_for_screenshot(dir.path(), &executor);
        for (name, text) in [
            ("1", "读书清单\n"),
            ("2", "# 服务器地址\n"),
            ("3", "12 月 22 日的会议记录，关于明年第一季度的路线图\n"),
            ("4", "v0.2 想做的\n\n- 剪贴板条目加按钮\n- 笔记支持多份\n"),
            ("5", ""),
        ] {
            fs::write(dir.path().join(format!("notes/{name}.md")), text).unwrap();
        }
        let store = Store::open(dir.path(), &executor).unwrap();
        store.save_session(&Session {
            note: Some("notes/4.md".into()),
            note_list_hidden,
            ..Default::default()
        });
        store.flush();
        dir
    });
    let clip = |index| Some((Clipboard, index));
    let note = |index| Some((Notes, index));
    // 最后一项是鼠标停在哪一栏的第几条上。
    for (name, dir, width, appearance, focused, query, hovered) in [
        ("light", &filled, 2048., Light, Clipboard, "", None),
        ("dark", &filled, 2048., Dark, Clipboard, "", None),
        ("light-hover", &filled, 1440., Light, Files, "", clip(4)),
        ("dark-hover", &filled, 1440., Dark, Files, "", clip(3)),
        (
            "light-hover-selected",
            &filled,
            1440.,
            Light,
            Clipboard,
            "",
            clip(1),
        ),
        (
            "dark-hover-pinned",
            &filled,
            1440.,
            Dark,
            Clipboard,
            "",
            clip(0),
        ),
        ("light-files", &filled, 1440., Light, Files, "", None),
        ("dark-files", &filled, 1440., Dark, Files, "", None),
        (
            "light-search",
            &filled,
            1440.,
            Light,
            Clipboard,
            "测试",
            None,
        ),
        ("dark-notes", &filled, 1440., Dark, Notes, "", None),
        (
            "light-notes-list",
            &listed,
            1440.,
            Light,
            Notes,
            "",
            note(2),
        ),
        ("dark-notes-list", &listed, 1440., Dark, Notes, "", note(1)),
        ("light-notes-hidden", &hidden, 1440., Light, Notes, "", None),
        ("light-empty", &empty, 1440., Light, Clipboard, "", None),
        ("dark-empty", &empty, 1440., Dark, Clipboard, "", None),
    ] {
        let state = load_state(dir.path(), &executor, &mut cx);
        show_panel(&state, &mut cx);
        cx.update_entity(&state, |state, _| {
            state.panes.focus(focused);
            state.panes.clipboard.select(1);
            state.panes.files.select(1);
            state.panes.files.toggle(3);
        });
        cx.update(|cx| super::init(&state, cx));
        let window = cx
            .open_window(size(px(width), px(PANEL_HEIGHT)), |window, cx| {
                cx.new(|cx| PanelView::new(state, Instant::now(), window, cx))
            })
            .unwrap();
        // 窗口刚打开时会按系统外观设一次主题，等它设完再换。
        cx.run_until_parked();
        cx.update_window(window.into(), |_, window, cx| {
            let view = window.root::<PanelView>().unwrap().unwrap();
            view.update(cx, |view, cx| {
                view.set_appearance(appearance, cx);
                if !query.is_empty() {
                    view.search_for(query, window, cx);
                }
                if let Some((kind, index)) = hovered {
                    view.hover(kind, index, true, cx);
                }
            });
        })
        .unwrap();
        // 第一次截图触发图片加载，加载完再截一次。
        for _ in 0..2 {
            cx.run_until_parked();
            let image = cx.capture_screenshot(window.into()).unwrap();
            image.save(format!("{output}/{name}.png")).unwrap();
        }
        // 关掉窗口，状态才会释放，下一轮才打得开同一个目录。
        cx.update_window(window.into(), |_, window, _| window.remove_window())
            .unwrap();
        cx.run_until_parked();
    }
}

fn fill_for_screenshot(dir: &Path, executor: &BackgroundExecutor) {
    let mut store = Store::open(dir, executor).unwrap();
    let picture = |width, height| {
        let picture = crate::store::png(width, height);
        ClipEntry::image(store.blobs().add(&picture).unwrap())
    };
    let now = jiff::Timestamp::now().as_second();
    let copied = |entry: ClipEntry, app: &str, minutes_ago: i64| ClipEntry {
        app: Some(format!("/System/Applications/{app}.app").into()),
        copied_at: Some(now - minutes_ago * 60),
        ..entry
    };
    store.save_history(&[
        ClipEntry {
            pinned: true,
            ..copied(ClipEntry::text("ssh build@10.0.0.8"), "Utilities/Terminal", 90)
        },
        copied(
            ClipEntry::text("cargo clippy --all-targets -- -D warnings"),
            "Utilities/Terminal",
            0,
        ),
        copied(ClipEntry::text("https://docs.rs/gpui/0.3.0"), "Mail", 2),
        copied(picture(2560, 1440), "Preview", 25),
        copied(
            ClipEntry::text(
                "会议改到周四下午三点，地点不变，记得带上上次的测试数据和那份还没签字的确认单，另外提醒大家提前十分钟到，会议室在三楼最里面那间，门口贴了名字，找不到就给我打电话",
            ),
            "Mail",
            41,
        ),
        copied(picture(32, 32), "Preview", 24 * 60),
        copied(
            ClipEntry::text("fn main() {\n    println!(\"多行压成一行\");\n}"),
            "TextEdit",
            3 * 24 * 60,
        ),
        // 以前的版本存的，没有来源和时间。
        ClipEntry::text("#1E1E1E"),
    ]);
    store.notes_mut().save(Path::new("notes.md"), "买牛奶\n\n周四前：\n- 回复合同邮件\n- 把测试数据整理成表格\n- 给显示器换一根线，要能支持 144Hz 的，上次买的那根不行，长度至少两米，不然绕不到桌子后面");
    store.flush();
    let files = dir.join("files");
    fs::create_dir(files.join("素材")).unwrap();
    for name in [
        "notes.txt",
        "Screenshot 2026-12-22 at 10.15.32.png",
        "合同.pdf",
        "关于明年第一季度，产品路线图（讨论稿，不要外传）最终版.docx",
        "报价单.xlsx",
        "logo-final.svg",
        "会议录音 12-21.m4a",
    ] {
        fs::write(files.join(name), "").unwrap();
    }
}

/// 设置窗口的截图，和 `screenshot` 一起跑。
#[test]
#[ignore = "只用来看效果"]
fn settings_screenshot() {
    let mut cx = headless();
    let output = concat!(env!("CARGO_MANIFEST_DIR"), "/target/screenshots");
    fs::create_dir_all(output).unwrap();
    let executor = cx.background_executor().clone();
    for (name, appearance, error, language) in [
        (
            "settings-dark",
            WindowAppearance::Dark,
            false,
            Language::Chinese,
        ),
        (
            "settings-light",
            WindowAppearance::Light,
            true,
            Language::Chinese,
        ),
        (
            "settings-english",
            WindowAppearance::Light,
            true,
            Language::English,
        ),
    ] {
        set_language(language);
        let dir = tempfile::tempdir().unwrap();
        let state = load_state_with(dir.path(), &executor, FakeSystem::bundled(), &mut cx);
        cx.update(|cx| super::init(&state, cx));
        cx.update_entity(&state, |state, cx| {
            state.set_launch_at_login(error, cx);
            if error {
                let taken = gpui::Keystroke::parse("ctrl-alt-t").unwrap();
                state.set_shortcut(&taken, cx);
            }
        });
        let window = cx
            .open_window(size(px(WIDTH), px(HEIGHT)), |window, cx| {
                cx.new(|cx| SettingsView::new(state, window, cx))
            })
            .unwrap();
        cx.run_until_parked();
        cx.update(|cx| window.update(cx, |view, _, cx| view.set_appearance(appearance, cx)))
            .unwrap();
        cx.run_until_parked();
        let image = cx.capture_screenshot(window.into()).unwrap();
        image.save(format!("{output}/{name}.png")).unwrap();
        cx.update_window(window.into(), |_, window, _| window.remove_window())
            .unwrap();
        cx.run_until_parked();
    }
}

/// 历史有 200 条时重画一帧要多久，默认不跑：
/// `cargo test long_history -- --ignored --nocapture`
#[gpui::test]
#[ignore = "只用来测速度"]
fn long_history(cx: &mut TestAppContext) {
    for count in [50, 200] {
        let dir = tempfile::tempdir().unwrap();
        let executor = cx.executor();
        let store = Store::open(dir.path(), &executor).unwrap();
        let line = "这一条有中文 and some English，长度和平时复制的差不多。".repeat(8);
        let entries: Vec<_> = (0..count)
            .map(|n| ClipEntry::text(format!("{n} {line}")))
            .collect();
        store.save_history(&entries);
        store.flush();
        drop(store);
        let state = load_state(dir.path(), &executor, cx);
        state.update(cx, |state, cx| state.set_history_limit(count, cx));
        show_panel(&state, cx);
        let mut window = open_view(&state, cx);
        let started = Instant::now();
        for _ in 0..100 {
            window.simulate_keystrokes("down");
        }
        println!("{count} 条：每帧 {:?}", started.elapsed() / 100);
    }
}

/// 1 万行笔记的粘贴、打字和滚动各要多久，默认不跑：
/// `cargo test long_notes -- --ignored --nocapture`
#[gpui::test]
#[ignore = "只用来测速度"]
fn long_notes(cx: &mut TestAppContext) {
    let (_dir, state) = open_state(cx);
    let mut window = open_notes(&state, cx);
    let line = "这一行有中文 and some English，长度和平时写的笔记差不多。\n";
    window.write_to_clipboard(ClipboardItem::new_string(line.repeat(10_000)));

    let mut time = |name: &str, count: u32, action: &mut dyn FnMut(&mut VisualTestContext)| {
        let started = Instant::now();
        for _ in 0..count {
            action(&mut window);
        }
        println!("{name}：每次 {:?}", started.elapsed() / count);
    };
    time("粘贴", 1, &mut |cx| cx.simulate_keystrokes("cmd-v"));
    time("打字", 20, &mut |cx| cx.simulate_input("字"));
    let down = ScrollDelta::Pixels(point(px(0.), px(300.)));
    time("滚动", 100, &mut |cx| {
        cx.simulate_event(ScrollEvent {
            position: point(px(1700.), px(100.)),
            delta: down,
            ..Default::default()
        });
    });
    let notes = notes_text(&state, cx);
    assert_eq!(notes.lines().count(), 10_001);
}
