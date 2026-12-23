//! 三栏的状态。滚动位置也在这里，窗口重建后还能回到原处。

use std::collections::BTreeSet;

use gpui::ScrollHandle;
use serde::{Deserialize, Serialize};

use super::{clipboard::ClipEntry, notes::NotesPane};
use crate::store::ShelfFile;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PaneKind {
    #[default]
    Clipboard,
    Files,
    Notes,
}

impl PaneKind {
    /// 从左到右的顺序。
    pub const ALL: [Self; 3] = [Self::Clipboard, Self::Files, Self::Notes];

    fn next(self) -> Self {
        self.offset(1)
    }

    fn previous(self) -> Self {
        self.offset(Self::ALL.len() - 1)
    }

    fn offset(self, by: usize) -> Self {
        Self::ALL[(self as usize + by) % Self::ALL.len()]
    }
}

type Filter<T> = Box<dyn Fn(&T) -> bool>;

/// 可以选中条目的列表，剪贴板和文件栏共用。
///
/// 对外说的「第几条」都是在 `items` 里的位置，和筛没筛无关。
pub struct ListPane<T> {
    items: Vec<T>,
    selected: BTreeSet<usize>,
    /// 方向键从这里移动，`⇧` 点击从这里开始连选。
    cursor: Option<usize>,
    /// 搜索条件，`None` 是全部显示。
    filter: Option<Filter<T>>,
    /// 界面上显示的那些，第几个显示的是第几条。
    visible: Vec<usize>,
    scroll: ScrollHandle,
}

impl<T: Clone + PartialEq> ListPane<T> {
    pub(super) fn new(items: Vec<T>) -> Self {
        Self {
            visible: (0..items.len()).collect(),
            items,
            selected: BTreeSet::new(),
            cursor: None,
            filter: None,
            scroll: ScrollHandle::new(),
        }
    }

    pub fn items(&self) -> &[T] {
        &self.items
    }

    /// 要显示的条目，带上是第几条。
    pub fn visible(&self) -> impl Iterator<Item = (usize, &T)> {
        self.visible
            .iter()
            .map(|index| (*index, &self.items[*index]))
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
            if let Some(position) = self.position(index) {
                self.scroll.scroll_to_item(position);
            }
        }
    }

    /// 第 `index` 条显示在第几个。
    fn position(&self, index: usize) -> Option<usize> {
        self.visible.iter().position(|visible| *visible == index)
    }

    /// 只显示符合的，并选中第一条。
    fn show_only(&mut self, filter: Filter<T>) {
        self.filter = Some(filter);
        self.update_visible();
        self.selected.clear();
        self.cursor = None;
        if let Some(first) = self.visible.first() {
            self.select(*first);
        }
    }

    /// 不筛了，选中的那条仍然看得见。
    fn show_all(&mut self) {
        if self.filter.take().is_some() {
            self.update_visible();
            if let Some(cursor) = self.cursor {
                self.select(cursor);
            }
        }
    }

    fn update_visible(&mut self) {
        let shown = |item: &T| self.filter.as_ref().is_none_or(|filter| filter(item));
        self.visible = (0..self.items.len())
            .filter(|index| shown(&self.items[*index]))
            .collect();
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
        self.update_visible();
    }

    /// 去掉这一条并返回，别的选中项不变。去掉的正好是选中的，就改为选中下一项。
    pub fn remove(&mut self, index: usize) -> Vec<T> {
        if self.is_selected(index) {
            self.select(index);
            return self.remove_selected();
        }
        if index >= self.items.len() {
            return Vec::new();
        }
        let mut items = self.items.clone();
        let removed = items.remove(index);
        self.set_items(items);
        vec![removed]
    }

    /// 去掉选中的条目并返回，改为选中紧跟着的那一项，方便连续删除。
    pub fn remove_selected(&mut self) -> Vec<T> {
        let removed: Vec<_> = self.selected_items().cloned().collect();
        if let Some(first) = self.selected.first().copied() {
            let mut items = self.items.clone();
            items.retain(|item| !removed.contains(item));
            self.set_items(items);
            let next = self.visible.iter().find(|index| **index >= first);
            if let Some(next) = next.or(self.visible.last()) {
                self.select(*next);
            }
        }
        removed
    }

    fn select_next(&mut self) {
        self.move_cursor(|position, last| (position + 1).min(last));
    }

    fn select_previous(&mut self) {
        self.move_cursor(|position, _| position.saturating_sub(1));
    }

    /// 移到下一行的同一列。下一行没那么长，就移到最后一个。
    fn select_below(&mut self) {
        let columns = self.columns();
        self.move_cursor(|position, last| {
            let on_last_row = position / columns == last / columns;
            if on_last_row {
                position
            } else {
                (position + columns).min(last)
            }
        });
    }

    fn select_above(&mut self) {
        let columns = self.columns();
        self.move_cursor(|position, _| position.checked_sub(columns).unwrap_or(position));
    }

    /// `target` 从现在是第几个、最后是第几个，算出要去第几个。还没有选中的就选第一个。
    fn move_cursor(&mut self, target: impl Fn(usize, usize) -> usize) {
        let Some(last) = self.visible.len().checked_sub(1) else {
            return;
        };
        let position = self.cursor.and_then(|cursor| self.position(cursor));
        let position = position.map_or(0, |position| target(position, last));
        self.select(self.visible[position]);
    }

    /// 一行放几个，从上一帧的排版结果里数，不用再算一遍宽度。普通列表就是 1。
    fn columns(&self) -> usize {
        let top = |position| Some(self.scroll.bounds_for_item(position)?.top());
        let first = top(0);
        let same_row = |position: &usize| first.is_some() && top(*position) == first;
        1 + (1..self.visible.len()).take_while(same_row).count()
    }
}

pub struct Panes {
    focused: PaneKind,
    pub clipboard: ListPane<ClipEntry>,
    pub files: ListPane<ShelfFile>,
    pub notes: NotesPane,
}

impl Panes {
    pub fn new(clipboard: Vec<ClipEntry>, notes: NotesPane, focused: PaneKind) -> Self {
        Self {
            focused,
            clipboard: ListPane::new(clipboard),
            // 每次打开面板时读目录。
            files: ListPane::new(Vec::new()),
            notes,
        }
    }

    pub fn focused(&self) -> PaneKind {
        self.focused
    }

    pub fn focus(&mut self, pane: PaneKind) {
        self.focused = pane;
    }

    pub fn focus_next(&mut self) {
        self.focused = self.focused.next();
    }

    pub fn focus_previous(&mut self) {
        self.focused = self.focused.previous();
    }

    pub fn select_down(&mut self) {
        match self.focused {
            PaneKind::Clipboard => self.clipboard.select_next(),
            PaneKind::Files => self.files.select_below(),
            PaneKind::Notes => {}
        }
    }

    pub fn select_up(&mut self) {
        match self.focused {
            PaneKind::Clipboard => self.clipboard.select_previous(),
            PaneKind::Files => self.files.select_above(),
            PaneKind::Notes => {}
        }
    }

    pub fn select_right(&mut self) {
        if self.focused == PaneKind::Files {
            self.files.select_next();
        }
    }

    pub fn select_left(&mut self) {
        if self.focused == PaneKind::Files {
            self.files.select_previous();
        }
    }

    /// 只显示含有这段文字的历史，不分大小写。空的就是不搜了。
    pub fn search_clipboard(&mut self, query: &str) {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            self.clipboard.show_all();
        } else {
            self.clipboard
                .show_only(Box::new(move |entry| entry.matches(&query)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focus_cycles_in_both_directions() {
        use PaneKind::{Clipboard, Files, Notes};
        assert_eq!(PaneKind::default(), Clipboard);
        assert_eq!(Clipboard.previous(), Notes);
        assert_eq!(Notes.next(), Clipboard);
        assert_eq!(Clipboard.next(), Files);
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
    fn removing_one_leaves_the_rest_of_the_selection_alone() {
        let mut list = ListPane::new(vec!["a", "b", "c", "d"]);
        list.select(2);
        assert_eq!(list.remove(0), ["a"]);
        assert_eq!(list.selected_items().next(), Some(&"c"));
        // 去掉的就是选中的，改选下一项。
        assert_eq!(list.remove(1), ["c"]);
        assert_eq!(list.selected_items().next(), Some(&"d"));
        assert!(list.remove(9).is_empty());
        assert_eq!(list.items(), ["b", "d"]);
    }

    #[test]
    fn selection_follows_its_item() {
        let mut list = ListPane::new(vec!["b", "a"]);
        list.select(1);
        list.set_items(vec!["c", "b", "a"]);
        assert_eq!(list.cursor(), Some(2));
        list.set_items(vec!["a", "c", "b"]);
        assert_eq!(list.cursor(), Some(0));
        // 选中的条目没了，就没有选中项了。
        list.set_items(vec!["c", "b"]);
        assert_eq!(list.cursor(), None);
    }
}
