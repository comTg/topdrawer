//! 文件栏：拖入、拖出、多选、废纸篓。

use gpui::{
    ExternalPaths, FileDropEvent, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels,
    Point,
};

use super::*;

fn file_names(state: &Entity<AppState>, cx: &TestAppContext) -> Vec<String> {
    state.read_with(cx, |state, _| {
        let files = state.panes.files.items();
        files.iter().map(|file| file.name.to_string()).collect()
    })
}

fn selected_files(state: &Entity<AppState>, cx: &TestAppContext) -> Vec<String> {
    state.read_with(cx, |state, _| {
        let files = state.panes.files.selected_items();
        files.map(|file| file.name.to_string()).collect()
    })
}

fn notice(state: &Entity<AppState>, cx: &TestAppContext) -> Option<String> {
    state.read_with(cx, |state, _| {
        state.files().notice().map(|notice| notice.to_string())
    })
}

/// 第 `index` 个文件的中间。
fn file_center(window: &mut VisualTestContext, index: usize) -> Point<Pixels> {
    item_center(window, &format!("file-{index}"))
}

/// 模拟访达把文件拖到面板的 `position` 上松手。
fn drop_files(window: &mut VisualTestContext, paths: &[PathBuf], position: Point<Pixels>) {
    window.simulate_event(FileDropEvent::Entered {
        position,
        paths: ExternalPaths(paths.iter().cloned().collect()),
    });
    window.simulate_event(FileDropEvent::Submit { position });
    window.simulate_event(FileDropEvent::Exited);
    window.run_until_parked();
}

/// 从第 `index` 个文件按下鼠标并拖开一段。
fn start_drag(window: &mut VisualTestContext, index: usize) -> Point<Pixels> {
    let start = file_center(window, index);
    let end = start + point(px(30.), px(0.));
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    window.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    assert!(window.update(|_, cx| cx.has_active_drag()));
    end
}

fn open_active_view(state: &Entity<AppState>, cx: &mut TestAppContext) -> VisualTestContext {
    let mut window = open_view(state, cx);
    window.update(|window, _| window.activate_window());
    window.run_until_parked();
    window
}

#[gpui::test]
fn dropped_files_are_copied_and_selected(cx: &mut TestAppContext) {
    let (dir, state) = open_state(cx);
    let outside = tempfile::tempdir().unwrap();
    let file = outside.path().join("a.txt");
    let folder = outside.path().join("素材");
    fs::write(&file, "新的").unwrap();
    fs::create_dir(&folder).unwrap();

    let mut window = open_view(&state, cx);
    // 落在笔记输入框上也要能接住。
    let notes = window.debug_bounds("Notes").unwrap().center();
    drop_files(&mut window, &[file.clone(), folder.clone()], notes);

    let mut selected = selected_files(&state, cx);
    selected.sort();
    assert_eq!(selected, ["a 2.txt", "素材"]);
    assert_eq!(file_names(&state, cx).len(), 5);
    let read = |name| fs::read_to_string(dir.path().join("files").join(name)).unwrap();
    assert_eq!(read("a.txt"), "a.txt", "原来的 a.txt 不能被覆盖");
    assert_eq!(read("a 2.txt"), "新的");
    assert!(file.exists() && folder.exists(), "原文件要留在原处");
    assert_eq!(notes_text(&state, cx), "", "不能把路径写进笔记");
    assert_eq!(notice(&state, cx), None);
}

#[gpui::test]
fn failed_copy_tells_the_user(cx: &mut TestAppContext) {
    let (_dir, state) = open_state(cx);
    let mut window = open_view(&state, cx);
    let position = file_center(&mut window, 0);
    drop_files(&mut window, &["/不存在/丢了.txt".into()], position);
    let notice = notice(&state, cx).unwrap();
    assert!(notice.starts_with("“丢了.txt”没有复制进来："), "{notice}");
}

#[gpui::test]
fn backspace_moves_selected_files_to_the_trash(cx: &mut TestAppContext) {
    let (dir, state) = open_state(cx);
    fs::write(dir.path().join("files/删不掉"), "").unwrap();
    state.update(cx, |state, cx| state.refresh_files(cx));
    let mut window = open_view(&state, cx);
    assert_eq!(
        file_names(&state, cx),
        ["删不掉", "a.txt", "b.txt", "c.txt"]
    );

    let first = file_center(&mut window, 0);
    let third = file_center(&mut window, 2);
    window.simulate_click(first, Modifiers::default());
    window.simulate_click(third, Modifiers::shift());
    window.simulate_keystrokes("backspace");
    assert_eq!(file_names(&state, cx), ["删不掉", "c.txt"]);
    assert!(dir.path().join("trash/a.txt").exists());
    assert!(dir.path().join("trash/b.txt").exists());
    assert_eq!(
        notice(&state, cx).unwrap(),
        "“删不掉”没有移到废纸篓：没有权限"
    );
}

#[gpui::test]
fn double_click_opens_the_file(cx: &mut TestAppContext) {
    let (dir, state) = open_state(cx);
    let mut window = open_view(&state, cx);
    let position = file_center(&mut window, 1);
    let button = MouseButton::Left;
    for click_count in [1, 2] {
        assert_eq!(cx.opened_path(), None);
        window.simulate_event(MouseDownEvent {
            position,
            click_count,
            button,
            ..Default::default()
        });
        window.simulate_event(MouseUpEvent {
            position,
            click_count,
            button,
            ..Default::default()
        });
    }
    assert_eq!(cx.opened_path(), Some(dir.path().join("files/b.txt")));
}

#[gpui::test]
fn dragging_a_selected_file_keeps_the_whole_selection(cx: &mut TestAppContext) {
    let (_dir, state) = open_state(cx);
    let mut window = open_view(&state, cx);
    let first = file_center(&mut window, 0);
    let third = file_center(&mut window, 2);
    window.simulate_click(first, Modifiers::default());
    window.simulate_click(third, Modifiers::command());
    assert_eq!(selected_files(&state, cx), ["a.txt", "c.txt"]);

    start_drag(&mut window, 2);
    assert_eq!(selected_files(&state, cx), ["a.txt", "c.txt"]);
}

#[gpui::test]
fn clicking_one_of_several_selected_files_selects_only_it(cx: &mut TestAppContext) {
    let (_dir, state) = open_state(cx);
    let mut window = open_view(&state, cx);
    let first = file_center(&mut window, 0);
    let third = file_center(&mut window, 2);
    window.simulate_click(first, Modifiers::default());
    window.simulate_click(third, Modifiers::shift());
    assert_eq!(selected_files(&state, cx).len(), 3);
    window.simulate_click(third, Modifiers::default());
    assert_eq!(selected_files(&state, cx), ["c.txt"]);
}

#[gpui::test]
fn panel_stays_open_while_dragging_and_closes_on_release(cx: &mut TestAppContext) {
    let (_dir, state) = open_state(cx);
    let mut window = open_active_view(&state, cx);
    start_drag(&mut window, 0);
    window.deactivate_window();
    wait(cx);
    assert_eq!(cx.windows().len(), 1, "拖拽中失焦不能收起");

    // 在别的应用里松手时没有鼠标事件，GPUI 直接丢掉拖拽对象。
    window.update(|window, cx| cx.stop_active_drag(window));
    wait(cx);
    assert!(cx.windows().is_empty());
}

#[gpui::test]
fn dropping_back_onto_the_panel_keeps_it_open(cx: &mut TestAppContext) {
    let (_dir, state) = open_state(cx);
    let mut window = open_active_view(&state, cx);
    let end = start_drag(&mut window, 0);
    window.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    wait(cx);
    assert_eq!(cx.windows().len(), 1);
    assert_eq!(file_names(&state, cx).len(), 3, "拖回自己不该多出文件");

    // 拖完以后，失焦照常收起。
    window.deactivate_window();
    wait(cx);
    assert!(cx.windows().is_empty());
}

#[gpui::test]
fn arrows_follow_the_grid(cx: &mut TestAppContext) {
    let (dir, state) = open_state(cx);
    for name in ["d", "e", "f", "g", "h"] {
        fs::write(dir.path().join("files").join(name), "").unwrap();
    }
    state.update(cx, |state, cx| {
        state.refresh_files(cx);
        state.update_panes(cx, |panes| panes.focus(PaneKind::Files));
    });
    let mut window = open_view(&state, cx);
    // 一栏 427 宽，放得下 3 个，一共 8 个：三行，最后一行 2 个。
    window.simulate_resize(size(px(1280.), px(PANEL_HEIGHT)));
    window.run_until_parked();
    for (key, expected) in [
        ("down", 0),
        ("right", 1),
        ("right", 2),
        ("down", 5),
        // 下一行没有第三个，落在最后一个上。
        ("down", 7),
        ("down", 7),
        ("up", 4),
        ("left", 3),
        // 行首再往左，接着上一行的末尾。
        ("left", 2),
        ("up", 2),
    ] {
        window.simulate_keystrokes(key);
        let cursor = state.read_with(&window, |state, _| state.panes.files.cursor());
        assert_eq!(cursor, Some(expected), "{key}");
    }
}

#[gpui::test]
fn the_folder_button_opens_the_shelf(cx: &mut TestAppContext) {
    let (dir, state) = open_state(cx);
    let mut window = open_view(&state, cx);
    let button = item_center(&mut window, "open-shelf");
    window.simulate_click(button, Modifiers::default());
    assert_eq!(cx.opened_path(), Some(dir.path().join("files")));
}

#[gpui::test]
fn messages_follow_the_language(cx: &mut TestAppContext) {
    set_language(Language::English);
    let (dir, state) = open_state(cx);
    state.update(cx, |state, cx| {
        state.import_files(vec!["/没有这个目录/a.txt".into()], cx);
    });
    assert_eq!(notice(&state, cx).unwrap(), "Copying…");
    cx.run_until_parked();
    let failed = notice(&state, cx).unwrap();
    assert!(failed.starts_with("“a.txt” wasn't copied: "), "{failed}");

    // 暂存区所在的文件夹。
    state.update(cx, |state, cx| {
        state.import_files(vec![dir.path().to_owned()], cx);
    });
    cx.run_until_parked();
    let refused = notice(&state, cx).unwrap();
    assert!(
        refused.ends_with(" wasn't copied: it contains the shelf itself"),
        "{refused}"
    );

    let pressed = gpui::Keystroke::parse("cmd-c").unwrap();
    state.update(cx, |state, cx| {
        assert!(!state.set_shortcut(&pressed, cx));
        let error = state.preferences().shortcut_error().unwrap();
        assert_eq!(error, "Use at least two modifier keys");
    });
}
