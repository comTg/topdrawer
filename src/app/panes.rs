//! 三栏的状态。滚动位置也在这里，窗口重建后还能回到原处。

use std::{collections::BTreeSet, ops::Range};

use gpui::{Pixels, Point, ScrollHandle, SharedString};
use serde::{Deserialize, Serialize};

use super::clipboard::ClipEntry;
use crate::store::ShelfFile;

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

/// 可以选中条目的列表，剪贴板和文件栏共用。
pub struct ListPane<T> {
    items: Vec<T>,
    selected: BTreeSet<usize>,
    /// 方向键从这里移动，`⇧` 点击从这里开始连选。
    cursor: Option<usize>,
    scroll: ScrollHandle,
}

impl<T: Clone + PartialEq> ListPane<T> {
    fn new(items: Vec<T>) -> Self {
        Self {
            items,
            selected: BTreeSet::new(),
            cursor: None,
            scroll: ScrollHandle::new(),
        }
    }

    pub fn items(&self) -> &[T] {
        &self.items
    }

    pub fn is_selected(&self, index: usize) -> bool {
        self.selected.contains(&index)
    }

    pub fn selected_items(&self) -> impl Iterator<Item = &T> {
        self.selected.iter().map(|index| &self.items[*index])
    }

    pub fn cursor(&self) -> Option<usize> {
        self.cursor
    }

    pub fn scroll(&self) -> &ScrollHandle {
        &self.scroll
    }

    /// 只选这一项。
    pub fn select(&mut self, index: usize) {
        if index < self.items.len() {
            self.selected = BTreeSet::from([index]);
            self.cursor = Some(index);
            self.scroll.scroll_to_item(index);
        }
    }

    /// 选中所有符合条件的，一个都没有就保持原样。
    pub fn select_where(&mut self, matches: impl Fn(&T) -> bool) {
        let matched: BTreeSet<_> = (0..self.items.len())
            .filter(|index| matches(&self.items[*index]))
            .collect();
        if let Some(first) = matched.first().copied() {
            self.select(first);
            self.selected = matched;
        }
    }

    /// `⌘` 点击：加选或取消这一项。
    pub fn toggle(&mut self, index: usize) {
        if !self.selected.remove(&index) && index < self.items.len() {
            self.selected.insert(index);
        }
        self.cursor = self.selected.contains(&index).then_some(index);
    }

    /// `⇧` 点击：从上次选中的那项一直选到这一项。
    pub fn extend_to(&mut self, index: usize) {
        if index < self.items.len() {
            let anchor = *self.cursor.get_or_insert(index);
            self.selected = (anchor.min(index)..=anchor.max(index)).collect();
        }
    }

    /// 换成新的内容，还在的条目保持选中。
    pub fn set_items(&mut self, items: Vec<T>) {
        let old = std::mem::replace(&mut self.items, items);
        let moved = |index: &usize| self.items.iter().position(|item| *item == old[*index]);
        self.selected = self.selected.iter().filter_map(moved).collect();
        self.cursor = self.cursor.as_ref().and_then(moved);
    }

    /// 放到最前面，已经有的就移上来；超过 `limit` 的从末尾去掉并返回。
    pub fn promote(&mut self, item: T, limit: usize) -> Vec<T> {
        let mut items = self.items.clone();
        items.retain(|existing| *existing != item);
        items.insert(0, item);
        let removed = items.split_off(limit.min(items.len()));
        self.set_items(items);
        removed
    }

    /// 只留最前面 `limit` 条，返回去掉的。
    pub fn truncate(&mut self, limit: usize) -> Vec<T> {
        let mut items = self.items.clone();
        let removed = items.split_off(limit.min(items.len()));
        self.set_items(items);
        removed
    }

    /// 去掉选中的条目并返回，改为选中紧跟着的那一项，方便连续删除。
    pub fn remove_selected(&mut self) -> Vec<T> {
        let removed: Vec<_> = self.selected_items().cloned().collect();
        if let Some(first) = self.selected.first().copied() {
            let mut items = self.items.clone();
            items.retain(|item| !removed.contains(item));
            self.set_items(items);
            self.select(first.min(self.items.len().saturating_sub(1)));
        }
        removed
    }

    fn select_next(&mut self) {
        let last = self.items.len().saturating_sub(1);
        self.select(self.cursor.map_or(0, |index| (index + 1).min(last)));
    }

    fn select_previous(&mut self) {
        self.select(self.cursor.map_or(0, |index| index.saturating_sub(1)));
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
    pub files: ListPane<ShelfFile>,
    pub notes: NotesPane,
}

impl Panes {
    pub fn new(clipboard: Vec<ClipEntry>, notes: String, focused: Option<PaneKind>) -> Self {
        Self {
            focused: focused.unwrap_or(PaneKind::Clipboard),
            clipboard: ListPane::new(clipboard),
            // 每次打开面板时读目录。
            files: ListPane::new(Vec::new()),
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
        assert_eq!(list.cursor(), None);
        list.select_next();
        assert_eq!(list.cursor(), Some(0));
        list.select_previous();
        assert_eq!(list.cursor(), Some(0));
        list.select_next();
        list.select_next();
        assert_eq!(list.cursor(), Some(1));
        list.select(9);
        assert_eq!(list.cursor(), Some(1));
    }

    #[test]
    fn empty_list_has_nothing_to_select() {
        let mut list = ListPane::new(Vec::<&str>::new());
        list.select_next();
        list.select_previous();
        assert_eq!(list.cursor(), None);
    }

    #[test]
    fn command_and_shift_click_select_several() {
        let mut list = ListPane::new(vec!["a", "b", "c", "d", "e"]);
        let selected =
            |list: &ListPane<&'static str>| list.selected_items().copied().collect::<String>();
        list.select(1);
        list.toggle(3);
        assert_eq!(selected(&list), "bd");
        list.extend_to(4);
        assert_eq!(selected(&list), "de");
        // 起点不动，往回拉要能选到另一边。
        list.extend_to(1);
        assert_eq!(selected(&list), "bcd");
        list.toggle(2);
        assert_eq!(selected(&list), "bd");
        list.select(0);
        assert_eq!(selected(&list), "a");
    }

    #[test]
    fn removing_selects_the_next_item() {
        let mut list = ListPane::new(vec!["a", "b", "c", "d"]);
        assert!(list.remove_selected().is_empty());
        list.select(1);
        assert_eq!(list.remove_selected(), ["b"]);
        assert_eq!(list.selected_items().next(), Some(&"c"));
        list.extend_to(2);
        assert_eq!(list.remove_selected(), ["c", "d"]);
        assert_eq!(list.selected_items().next(), Some(&"a"));
        assert_eq!(list.remove_selected(), ["a"]);
        assert_eq!(list.cursor(), None);
        assert!(list.items().is_empty());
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
        assert_eq!(list.cursor(), Some(2));
        list.promote("a", 3);
        assert_eq!(list.cursor(), Some(0));
        // 选中的条目被挤掉，就没有选中项了。
        list.select(2);
        list.promote("d", 3);
        assert_eq!(list.cursor(), None);
    }
}
