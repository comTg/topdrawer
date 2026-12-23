//! 三栏的状态。滚动位置也在这里，窗口重建后还能回到原处。

use std::ops::Range;

use gpui::{Pixels, Point, ScrollHandle, SharedString};
use serde::{Deserialize, Serialize};

use super::clipboard::ClipEntry;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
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
pub struct ListPane<T> {
    items: Vec<T>,
    selected: Option<usize>,
    scroll: ScrollHandle,
}

impl<T: Clone + PartialEq> ListPane<T> {
    fn new(items: Vec<T>) -> Self {
        Self {
            items,
            selected: None,
            scroll: ScrollHandle::new(),
        }
    }

    pub fn items(&self) -> &[T] {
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

    /// 放到最前面，已经有的就移上来；超过 `limit` 的从末尾去掉并返回。
    /// 选中的条目位置变了，选中状态跟着它走。
    pub fn promote(&mut self, item: T, limit: usize) -> Vec<T> {
        let selected = self.selected.map(|index| self.items[index].clone());
        self.items.retain(|existing| *existing != item);
        self.items.insert(0, item);
        let removed = self.items.split_off(limit.min(self.items.len()));
        self.selected =
            selected.and_then(|item| self.items.iter().position(|existing| *existing == item));
        removed
    }

    fn select_next(&mut self) {
        let last = self.items.len().saturating_sub(1);
        self.select(self.selected.map_or(0, |index| (index + 1).min(last)));
    }

    fn select_previous(&mut self) {
        self.select(self.selected.map_or(0, |index| index.saturating_sub(1)));
    }
}

/// 输入框绑定在窗口上，窗口重建时靠这些恢复原样。
#[derive(Default)]
pub struct NotesPane {
    pub text: SharedString,
    pub selection: Range<usize>,
    pub scroll: Point<Pixels>,
}

pub struct Panes {
    focused: PaneKind,
    pub clipboard: ListPane<ClipEntry>,
    pub files: ListPane<SharedString>,
    pub notes: NotesPane,
}

impl Panes {
    pub fn new(clipboard: Vec<ClipEntry>, notes: String, focused: Option<PaneKind>) -> Self {
        let files = [
            "报价单.xlsx",
            "Screenshot 2026-12-22.png",
            "素材",
            "notes.txt",
        ];
        Self {
            focused: focused.unwrap_or(PaneKind::Clipboard),
            clipboard: ListPane::new(clipboard),
            // 假数据，第 6 步换成真的。
            files: ListPane::new(files.map(SharedString::from).to_vec()),
            notes: NotesPane {
                text: notes.into(),
                ..Default::default()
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
        match self.focused {
            PaneKind::Clipboard => self.clipboard.select_next(),
            PaneKind::Files => self.files.select_next(),
            PaneKind::Notes => {}
        }
    }

    pub fn select_previous(&mut self) {
        match self.focused {
            PaneKind::Clipboard => self.clipboard.select_previous(),
            PaneKind::Files => self.files.select_previous(),
            PaneKind::Notes => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn panes() -> Panes {
        Panes::new(vec![ClipEntry::text("a")], String::new(), None)
    }

    #[test]
    fn focus_cycles_in_both_directions() {
        let mut panes = panes();
        assert_eq!(panes.focused(), PaneKind::Clipboard);
        panes.focus_previous();
        assert_eq!(panes.focused(), PaneKind::Notes);
        panes.focus_next();
        panes.focus_next();
        assert_eq!(panes.focused(), PaneKind::Files);
    }

    #[test]
    fn selection_starts_at_the_top_and_stops_at_the_ends() {
        let mut list = ListPane::new(vec!["a", "b"]);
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
        let mut list = ListPane::new(Vec::<&str>::new());
        list.select_next();
        list.select_previous();
        assert_eq!(list.selected(), None);
    }

    #[test]
    fn arrow_keys_only_move_the_focused_list() {
        let mut panes = panes();
        panes.focus(PaneKind::Files);
        panes.select_next();
        assert_eq!(panes.files.selected(), Some(0));
        assert_eq!(panes.clipboard.selected(), None);

        panes.focus(PaneKind::Notes);
        panes.select_next();
        assert_eq!(panes.files.selected(), Some(0));
    }

    #[test]
    fn promote_deduplicates_and_puts_the_newest_first() {
        let mut list = ListPane::new(vec![]);
        for item in ["a", "b", "c", "a"] {
            assert!(list.promote(item, 10).is_empty());
        }
        assert_eq!(list.items(), ["a", "c", "b"]);
    }

    #[test]
    fn promote_drops_the_oldest_beyond_the_limit() {
        let mut list = ListPane::new(vec!["b", "a"]);
        assert_eq!(list.promote("c", 2), ["a"]);
        assert_eq!(list.items(), ["c", "b"]);
        // 已有的条目移上来，总数不变，不该挤掉别的。
        assert!(list.promote("b", 2).is_empty());
        assert_eq!(list.items(), ["b", "c"]);
    }

    #[test]
    fn selection_follows_its_item() {
        let mut list = ListPane::new(vec!["b", "a"]);
        list.select(1);
        list.promote("c", 3);
        assert_eq!(list.selected(), Some(2));
        list.promote("a", 3);
        assert_eq!(list.selected(), Some(0));
        // 选中的条目被挤掉，就没有选中项了。
        list.select(2);
        list.promote("d", 3);
        assert_eq!(list.selected(), None);
    }
}
