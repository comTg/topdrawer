//! 多份笔记：新建、切换、删除、列表的开关。

use gpui::Modifiers;

use super::*;
use crate::ui::panel::DeleteNote;

/// 每份的标题，新的在前；正在看的带方括号。
fn titles(state: &Entity<AppState>, cx: &TestAppContext) -> String {
    state.read_with(cx, |state, _| {
        let notes = &state.panes.notes;
        let mut titles: Vec<_> = notes
            .all()
            .iter()
            .map(|note| note.title().unwrap_or("空").to_owned())
            .collect();
        let current = &mut titles[notes.current_index()];
        *current = format!("[{current}]");
        titles.join(" ")
    })
}

/// 依次写下几份笔记，正在看最后一份。
fn write_notes(
    texts: &[&str],
    cx: &mut TestAppContext,
) -> (TempDir, Entity<AppState>, VisualTestContext) {
    let (dir, state) = open_state(cx);
    let mut window = open_notes(&state, cx);
    for (index, text) in texts.iter().enumerate() {
        if index > 0 {
            window.simulate_keystrokes("cmd-n");
        }
        window.simulate_input(text);
    }
    window.run_until_parked();
    (dir, state, window)
}

fn hover(window: &mut VisualTestContext, name: &str) {
    let position = item_center(window, name);
    window.simulate_mouse_move(position, None, Modifiers::default());
    window.run_until_parked();
}

fn trashed(dir: &TempDir) -> Vec<String> {
    let entries = fs::read_dir(dir.path().join("trash")).unwrap();
    entries
        .map(|entry| fs::read_to_string(entry.unwrap().path()).unwrap())
        .collect()
}

#[gpui::test]
fn each_note_has_its_own_file_and_survives_restart(cx: &mut TestAppContext) {
    let (dir, state, mut window) = write_notes(&["a", "b", "c"], cx);
    assert_eq!(titles(&state, cx), "[c] b a");
    let second = item_center(&mut window, "note-1");
    window.simulate_click(second, Modifiers::default());
    assert_eq!(titles(&state, cx), "c [b] a");
    // 点完不用再点正文，直接就能写。
    window.simulate_keystrokes("cmd-down");
    window.simulate_input("!");
    assert_eq!(titles(&state, cx), "c [b!] a", "标题跟着第一行变");
    quit(state, cx);
    assert_eq!(saved_notes(dir.path()), ["c", "b!", "a"]);

    let executor = cx.executor();
    let state = load_state(dir.path(), &executor, cx);
    assert_eq!(titles(&state, cx), "c [b!] a");
}

#[gpui::test]
fn the_note_from_older_versions_stays_where_it_was(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let old = dir.path().join("notes.md");
    fs::write(&old, "以前的").unwrap();
    let executor = cx.executor();
    let state = load_state(dir.path(), &executor, cx);
    show_panel(&state, cx);
    let mut window = open_notes(&state, cx);
    window.simulate_keystrokes("cmd-down");
    window.simulate_input("，改过");
    window.simulate_keystrokes("cmd-n");
    window.simulate_input("新的");
    wait(cx);
    assert_eq!(titles(&state, cx), "[新的] 以前的，改过");
    assert_eq!(fs::read_to_string(old).unwrap(), "以前的，改过");
    assert_eq!(saved_notes(dir.path()), ["新的"]);
}

#[gpui::test]
fn control_tab_cycles_and_tab_still_leaves_the_column(cx: &mut TestAppContext) {
    let (_dir, state, mut window) = write_notes(&["a", "b", "c"], cx);
    for expected in ["c [b] a", "c b [a]", "[c] b a"] {
        window.simulate_keystrokes("ctrl-tab");
        assert_eq!(titles(&state, cx), expected);
    }
    window.simulate_keystrokes("ctrl-shift-tab");
    assert_eq!(titles(&state, cx), "c b [a]");
    window.simulate_keystrokes("tab");
    state.read_with(cx, |state, _| {
        assert_eq!(state.panes.focused(), PaneKind::Clipboard);
    });
    // 从别的栏也能新建，直接就能写。
    window.simulate_keystrokes("cmd-n");
    window.simulate_input("d");
    assert_eq!(titles(&state, cx), "[d] c b a");
}

#[gpui::test]
fn undo_and_cursor_belong_to_each_note(cx: &mut TestAppContext) {
    let (_dir, state, mut window) = write_notes(&["abcd", "xy"], cx);
    window.simulate_keystrokes("ctrl-tab");
    window.simulate_keystrokes("cmd-z");
    assert_eq!(notes_text(&state, cx), "abcd", "不能撤销出别的笔记的内容");
    window.simulate_keystrokes("cmd-up right");
    window.simulate_keystrokes("ctrl-tab ctrl-tab");
    window.simulate_input("-");
    assert_eq!(notes_text(&state, cx), "a-bcd");
    // 关掉面板再打开也还在。
    window.simulate_keystrokes("escape");
    wait(cx);
    assert!(cx.windows().is_empty());
    show_panel(&state, cx);
    let mut window = open_view(&state, cx);
    window.simulate_input("-");
    assert_eq!(notes_text(&state, cx), "a--bcd");
}

#[gpui::test]
fn blank_notes_do_not_pile_up(cx: &mut TestAppContext) {
    let (dir, state, mut window) = write_notes(&["a"], cx);
    window.simulate_keystrokes("cmd-n cmd-n");
    assert_eq!(titles(&state, cx), "[空] a");
    window.simulate_keystrokes("ctrl-tab");
    assert_eq!(titles(&state, cx), "[a]");
    // 写过又清空的也算空的。
    window.simulate_keystrokes("cmd-n");
    window.simulate_input("b");
    wait(cx);
    window.simulate_keystrokes("cmd-a backspace ctrl-tab");
    assert_eq!(titles(&state, cx), "[a]");
    wait(cx);
    assert_eq!(saved_notes(dir.path()), ["a"]);
}

#[gpui::test]
fn deleted_notes_go_to_the_trash_with_their_latest_text(cx: &mut TestAppContext) {
    let (dir, state, mut window) = write_notes(&["a", "b", "c"], cx);
    hover(&mut window, "note-1");
    click(&mut window, "delete-note");
    assert_eq!(titles(&state, cx), "[c] a", "正在看的不变");
    assert_eq!(trashed(&dir), ["b"], "还没到写盘时间，也要是最新的");

    hover(&mut window, "note-0");
    click(&mut window, "delete-note");
    assert_eq!(titles(&state, cx), "[a]");
    assert_eq!(notes_text(&state, cx), "a");
    window.simulate_input("!");
    wait(cx);
    assert_eq!(saved_notes(dir.path()).len(), 1, "删掉的不能又写回来");
    assert!(window.debug_bounds("note-list").is_none(), "只剩一份");
}

#[gpui::test]
fn the_menu_deletes_the_note_it_was_opened_on(cx: &mut TestAppContext) {
    let (dir, state, mut window) = write_notes(&["a", "b"], cx);
    window.dispatch_action(DeleteNote { index: 1 });
    assert_eq!(titles(&state, cx), "[b]");
    assert_eq!(trashed(&dir), ["a"]);
    // 写笔记时按删除键，删的只是字。
    window.simulate_keystrokes("cmd-up cmd-backspace backspace");
    assert_eq!(titles(&state, cx), "[b]");
}

#[gpui::test]
fn notes_that_cannot_be_trashed_stay(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("notes")).unwrap();
    for name in ["删不掉", "a"] {
        fs::write(dir.path().join(format!("notes/{name}.md")), name).unwrap();
    }
    let executor = cx.executor();
    let state = load_state(dir.path(), &executor, cx);
    state.update(cx, |state, cx| state.delete_note(0, cx));
    assert_eq!(titles(&state, cx), "[删不掉] a");
    let error = |cx: &TestAppContext| state.read_with(cx, |state, _| state.panes.notes.error());
    assert_eq!(error(cx).unwrap(), "没有移到废纸篓：没有权限");
    state.update(cx, |state, cx| state.open_note(1, cx));
    assert_eq!(error(cx), None, "下一次操作就不再提示");
}

#[gpui::test]
fn the_list_can_be_hidden_and_stays_hidden(cx: &mut TestAppContext) {
    let (dir, state, mut window) = write_notes(&["a"], cx);
    let visible = |window: &mut VisualTestContext| {
        window.run_until_parked();
        let shown = |name| window.debug_bounds(name).is_some();
        ["note-list", "toggle-list"].map(shown)
    };
    assert_eq!(visible(&mut window), [false, false], "只有一份");
    click(&mut window, "new-note");
    window.simulate_input("b");
    assert_eq!(visible(&mut window), [true, true]);

    click(&mut window, "toggle-list");
    assert_eq!(visible(&mut window), [false, true]);
    // 藏起来也能接着写、切换和新建。
    window.simulate_input("!");
    assert_eq!(titles(&state, cx), "[b!] a");
    window.simulate_keystrokes("ctrl-tab cmd-n");
    window.simulate_input("c");
    assert_eq!(titles(&state, cx), "[c] b! a");
    assert_eq!(visible(&mut window), [false, true]);
    quit(state, cx);

    let executor = cx.executor();
    let state = load_state(dir.path(), &executor, cx);
    show_panel(&state, cx);
    let mut window = open_view(&state, cx);
    assert_eq!(visible(&mut window), [false, true], "重启后保持");
    click(&mut window, "toggle-list");
    assert_eq!(visible(&mut window), [true, true]);
}
