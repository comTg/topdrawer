//! 视图测试，全部在 GPUI 的测试窗口里跑，不会在桌面上弹窗口。

use std::{sync::Arc, time::Instant};

use gpui::{
    AppContext, Entity, HeadlessAppContext, TestAppContext, VisualTestContext, WindowAppearance,
    point, px, size,
};

use super::{
    panel::{PANEL_HEIGHT, PanelView, bind_keys},
    theme::Theme,
};
use crate::app::{AppState, PaneKind, SLIDE};

const COLUMNS: [&str; 3] = ["Clipboard", "Files", "Notes"];

/// 面板已经完全展开的状态。
fn open_state(cx: &mut impl AppContext) -> Entity<AppState> {
    let state = cx.new(|_| AppState::new());
    cx.update_entity(&state, |state, cx| {
        state.toggle_panel(Instant::now(), cx);
        state.panel_shown(cx);
    });
    // 状态机用真实时间，等滑入动画走完，否则面板还在窗口外面，点不到。
    std::thread::sleep(SLIDE);
    state
}

/// 和真实情况一样，窗口一打开就是面板的高度。先开大再缩小会让滚动位置归零。
fn open_view(state: &Entity<AppState>, cx: &mut TestAppContext) -> VisualTestContext {
    cx.update(bind_keys);
    let state = state.clone();
    let window = cx.open_window(size(px(2048.), px(PANEL_HEIGHT)), |window, cx| {
        PanelView::new(state, Instant::now(), window, cx)
    });
    let cx = VisualTestContext::from_window(window.into(), cx);
    cx.run_until_parked();
    cx
}

#[gpui::test]
fn columns_split_any_width_evenly(cx: &mut TestAppContext) {
    let state = open_state(cx);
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
    let state = open_state(cx);
    let mut cx = open_view(&state, cx);
    cx.simulate_keystrokes("down down");
    cx.simulate_keystrokes("tab");
    cx.simulate_keystrokes("down");
    state.read_with(&cx, |state, _| {
        assert_eq!(state.panes.focused(), PaneKind::Files);
        assert_eq!(state.panes.clipboard.selected(), Some(1));
        assert_eq!(state.panes.files.selected(), Some(0));
    });
    cx.simulate_keystrokes("shift-tab shift-tab");
    state.read_with(&cx, |state, _| {
        assert_eq!(state.panes.focused(), PaneKind::Notes);
    });
}

#[gpui::test]
fn clicking_a_row_selects_it_and_focuses_its_column(cx: &mut TestAppContext) {
    let state = open_state(cx);
    let mut cx = open_view(&state, cx);
    let files = cx.debug_bounds("Files").unwrap();
    // 第二行：上边距 8，行高 28。
    cx.simulate_click(files.origin + point(px(40.), px(50.)), Default::default());
    state.read_with(&cx, |state, _| {
        assert_eq!(state.panes.focused(), PaneKind::Files);
        assert_eq!(state.panes.files.selected(), Some(1));
    });
}

#[gpui::test]
fn reopening_keeps_selection_scroll_and_focus(cx: &mut TestAppContext) {
    let state = open_state(cx);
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
        assert_eq!(state.panes.clipboard.selected(), Some(14));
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
    let state = open_state(cx);
    let mut cx = open_view(&state, cx);
    cx.simulate_keystrokes("escape");
    assert_eq!(cx.windows().len(), 1, "滑出动画期间窗口还在");
    cx.executor().advance_clock(SLIDE);
    cx.run_until_parked();
    assert!(cx.windows().is_empty());
}

#[gpui::test]
fn losing_focus_closes_the_panel(cx: &mut TestAppContext) {
    let state = open_state(cx);
    let mut cx = open_view(&state, cx);
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    cx.deactivate_window();
    cx.executor().advance_clock(SLIDE);
    cx.run_until_parked();
    state.read_with(&cx, |state, _| assert!(state.panel().is_closed()));
}

/// 离屏画出深浅两种外观，存到 `target/screenshots/`，给人看的，默认不跑：
/// `cargo test screenshot -- --ignored`
#[test]
#[ignore = "只用来看效果"]
fn screenshot() {
    let text_system = Arc::new(gpui_platform_apple::AppleTextSystem::new());
    let mut cx = HeadlessAppContext::with_platform(
        text_system,
        Arc::new(()),
        gpui_platform::current_headless_renderer,
    );
    let directory = concat!(env!("CARGO_MANIFEST_DIR"), "/target/screenshots");
    std::fs::create_dir_all(directory).unwrap();

    for (name, appearance) in [
        ("dark", WindowAppearance::Dark),
        ("light", WindowAppearance::Light),
    ] {
        let state = open_state(&mut cx);
        cx.update_entity(&state, |state, _| {
            state.panes.clipboard.select(1);
            state.panes.files.select(2);
        });
        let window = cx
            .open_window(size(px(2048.), px(PANEL_HEIGHT)), |window, cx| {
                cx.new(|cx| PanelView::new(state, Instant::now(), window, cx))
            })
            .unwrap();
        // 窗口刚打开时会按系统外观设一次主题，等它设完再换。
        cx.run_until_parked();
        cx.update(|cx| {
            window.update(cx, |view, _, cx| {
                view.theme = Theme::for_appearance(appearance);
                cx.notify();
            })
        })
        .unwrap();
        cx.run_until_parked();
        let image = cx.capture_screenshot(window.into()).unwrap();
        image.save(format!("{directory}/{name}.png")).unwrap();
    }
}
