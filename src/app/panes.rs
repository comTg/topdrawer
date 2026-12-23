//! 三栏的状态。滚动位置也在这里，窗口重建后还能回到原处。

use gpui::{ScrollHandle, SharedString};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaneKind {
    Clipboard,
    Files,
    Notes,
}

impl PaneKind {
    /// 从左到右的顺序。
    pub const ALL: [Self; 3] = [Self::Clipboard, Self::Files, Self::Notes];

    fn offset(self, by: usize) -> Self {
        Self::ALL[(self as usize + by) % Self::ALL.len()]
    }
}

/// 可以选中一项的列表，剪贴板和文件栏共用。
pub struct ListPane {
    items: Vec<SharedString>,
    selected: Option<usize>,
    scroll: ScrollHandle,
}

impl ListPane {
    fn new(items: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        Self {
            items: items.into_iter().map(Into::into).collect(),
            selected: None,
            scroll: ScrollHandle::new(),
        }
    }

    pub fn items(&self) -> &[SharedString] {
        &self.items
    }

    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    pub fn scroll(&self) -> &ScrollHandle {
        &self.scroll
    }

    pub fn select(&mut self, index: usize) {
        if index < self.items.len() {
            self.selected = Some(index);
            self.scroll.scroll_to_item(index);
        }
    }

    fn select_next(&mut self) {
        let last = self.items.len().saturating_sub(1);
        self.select(self.selected.map_or(0, |index| (index + 1).min(last)));
    }

    fn select_previous(&mut self) {
        self.select(self.selected.map_or(0, |index| index.saturating_sub(1)));
    }
}

pub struct NotesPane {
    text: SharedString,
    scroll: ScrollHandle,
}

impl NotesPane {
    pub fn text(&self) -> &SharedString {
        &self.text
    }

    pub fn scroll(&self) -> &ScrollHandle {
        &self.scroll
    }
}

pub struct Panes {
    focused: PaneKind,
    pub clipboard: ListPane,
    pub files: ListPane,
    pub notes: NotesPane,
}

impl Panes {
    /// 假数据，第 4 到 6 步逐栏换成真的。
    pub fn sample() -> Self {
        let clipboard = [
            "cargo clippy --all-targets -- -D warnings",
            "https://docs.rs/gpui/0.3.0",
            "会议改到周四下午三点，地点不变，记得带上上次的测试数据和那份还没签字的确认单，另外提醒大家提前十分钟到",
            "#1E1E1E",
        ];
        Self {
            focused: PaneKind::Clipboard,
            clipboard: ListPane::new(
                (0..5).flat_map(|_| clipboard.iter().copied().map(SharedString::from)),
            ),
            files: ListPane::new([
                "报价单.xlsx",
                "Screenshot 2026-12-22.png",
                "素材",
                "notes.txt",
            ]),
            notes: NotesPane {
                text:
                    "买牛奶\n\n周四前：\n- 回复合同邮件\n- 把测试数据整理成表格\n- 给显示器换一根线"
                        .into(),
                scroll: ScrollHandle::new(),
            },
        }
    }

    pub fn focused(&self) -> PaneKind {
        self.focused
    }

    pub fn focus(&mut self, pane: PaneKind) {
        self.focused = pane;
    }

    pub fn focus_next(&mut self) {
        self.focused = self.focused.offset(1);
    }

    pub fn focus_previous(&mut self) {
        self.focused = self.focused.offset(PaneKind::ALL.len() - 1);
    }

    pub fn select_next(&mut self) {
        if let Some(list) = self.focused_list() {
            list.select_next();
        }
    }

    pub fn select_previous(&mut self) {
        if let Some(list) = self.focused_list() {
            list.select_previous();
        }
    }

    fn focused_list(&mut self) -> Option<&mut ListPane> {
        match self.focused {
            PaneKind::Clipboard => Some(&mut self.clipboard),
            PaneKind::Files => Some(&mut self.files),
            PaneKind::Notes => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focus_cycles_in_both_directions() {
        let mut panes = Panes::sample();
        assert_eq!(panes.focused(), PaneKind::Clipboard);
        panes.focus_previous();
        assert_eq!(panes.focused(), PaneKind::Notes);
        panes.focus_next();
        panes.focus_next();
        assert_eq!(panes.focused(), PaneKind::Files);
    }

    #[test]
    fn selection_starts_at_the_top_and_stops_at_the_ends() {
        let mut list = ListPane::new(["a", "b"]);
        assert_eq!(list.selected(), None);
        list.select_next();
        assert_eq!(list.selected(), Some(0));
        list.select_previous();
        assert_eq!(list.selected(), Some(0));
        list.select_next();
        list.select_next();
        assert_eq!(list.selected(), Some(1));
        list.select(9);
        assert_eq!(list.selected(), Some(1));
    }

    #[test]
    fn empty_list_has_nothing_to_select() {
        let mut list = ListPane::new(Vec::<SharedString>::new());
        list.select_next();
        list.select_previous();
        assert_eq!(list.selected(), None);
    }

    #[test]
    fn arrow_keys_only_move_the_focused_list() {
        let mut panes = Panes::sample();
        panes.focus(PaneKind::Files);
        panes.select_next();
        assert_eq!(panes.files.selected(), Some(0));
        assert_eq!(panes.clipboard.selected(), None);

        panes.focus(PaneKind::Notes);
        panes.select_next();
        assert_eq!(panes.files.selected(), Some(0));
    }
}
