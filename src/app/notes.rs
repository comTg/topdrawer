//! 笔记：有哪几份，正在看哪一份。

use std::{
    ops::Range,
    path::{Path, PathBuf},
};

use gpui::{Context, Pixels, Point, ScrollHandle, SharedString};

use super::{AppState, PaneKind};
use crate::text::tr;

/// 输入框绑定在窗口上，窗口重建时靠这些恢复原样。
pub struct Note {
    /// 用来认是哪一份，见 [`crate::store::NoteFiles`]。
    pub id: PathBuf,
    pub text: SharedString,
    pub selection: Range<usize>,
    pub scroll: Point<Pixels>,
}

impl Note {
    fn new(id: PathBuf, text: impl Into<SharedString>) -> Self {
        Self {
            id,
            text: text.into(),
            selection: 0..0,
            scroll: Point::default(),
        }
    }

    /// 第一个有字的行。还没写字的没有标题。
    pub fn title(&self) -> Option<&str> {
        title(&self.text)
    }

    fn is_blank(&self) -> bool {
        self.text.trim().is_empty()
    }
}

/// 去掉 Markdown 的标题和列表记号。`#标签`、`-5` 不是记号，后面有空格的才是。
fn title(text: &str) -> Option<&str> {
    text.lines()
        .map(|line| {
            let line = line.trim();
            let rest = line.trim_start_matches(['#', '-']);
            if rest.is_empty() || rest.starts_with(char::is_whitespace) {
                rest.trim_start()
            } else {
                line
            }
        })
        .find(|line| !line.is_empty())
}

/// 新建的在前，至少有一份。
pub struct NotesPane {
    notes: Vec<Note>,
    current: usize,
    list_hidden: bool,
    list_scroll: ScrollHandle,
    error: Option<SharedString>,
}

impl NotesPane {
    /// `current` 找不到就看第一份。
    fn new(first: Note, rest: Vec<Note>, current: Option<&Path>, list_hidden: bool) -> Self {
        let mut this = Self {
            notes: std::iter::once(first).chain(rest).collect(),
            current: 0,
            list_hidden,
            list_scroll: ScrollHandle::new(),
            error: None,
        };
        if let Some(index) = current.and_then(|id| this.position(id)) {
            this.open(index);
        }
        this
    }

    pub fn all(&self) -> &[Note] {
        &self.notes
    }

    pub fn current(&self) -> &Note {
        &self.notes[self.current]
    }

    pub fn current_index(&self) -> usize {
        self.current
    }

    /// 只有一份时没有列表。
    pub fn has_list(&self) -> bool {
        self.notes.len() > 1
    }

    pub fn list_hidden(&self) -> bool {
        self.list_hidden
    }

    pub fn shows_list(&self) -> bool {
        self.has_list() && !self.list_hidden
    }

    pub fn list_scroll(&self) -> &ScrollHandle {
        &self.list_scroll
    }

    /// 没删成的原因。
    pub fn error(&self) -> Option<SharedString> {
        self.error.clone()
    }

    fn position(&self, id: &Path) -> Option<usize> {
        self.notes.iter().position(|note| note.id == id)
    }

    /// 已经删掉的没有。
    pub fn find_mut(&mut self, id: &Path) -> Option<&mut Note> {
        self.notes.iter_mut().find(|note| note.id == id)
    }

    fn open(&mut self, index: usize) {
        self.current = index;
        self.list_scroll.scroll_to_item(index);
    }

    /// 放到最前面并打开。
    fn insert(&mut self, note: Note) {
        self.notes.insert(0, note);
        self.open(0);
    }

    /// 去掉的是正在看的，就改看下一份。
    fn remove(&mut self, index: usize) {
        self.notes.remove(index);
        if index < self.current || self.current == self.notes.len() {
            self.current -= 1;
        }
    }
}

impl AppState {
    pub(super) fn load_notes(
        store: &crate::store::Store,
        current: Option<&Path>,
        list_hidden: bool,
    ) -> NotesPane {
        let files = store.notes();
        let mut notes = files.load().into_iter();
        let (id, text) = notes
            .next()
            .unwrap_or_else(|| (files.new_id(|_| false), String::new()));
        let rest = notes.map(|(id, text)| Note::new(id, text)).collect();
        NotesPane::new(Note::new(id, text), rest, current, list_hidden)
    }

    pub fn set_note(&mut self, id: &Path, text: SharedString, cx: &mut Context<Self>) {
        let Some(note) = self.panes.notes.find_mut(id) else {
            return;
        };
        let renamed = note.title() != title(&text);
        note.text = text;
        self.store.notes_mut().save(id, &note.text);
        if renamed {
            cx.notify();
        }
    }

    /// 新建一份并打开。正在看的还是空的，就用它。
    pub fn new_note(&mut self, cx: &mut Context<Self>) {
        self.panes.notes.error = None;
        if !self.panes.notes.current().is_blank() {
            let taken = |id: &Path| self.panes.notes.position(id).is_some();
            let id = self.store.notes().new_id(taken);
            self.panes.notes.insert(Note::new(id, ""));
        }
        self.show_notes(cx);
    }

    /// 离开的那份要是空的，就去掉。
    pub fn open_note(&mut self, index: usize, cx: &mut Context<Self>) {
        self.panes.notes.error = None;
        let left = self.panes.notes.current;
        if index != left && index < self.panes.notes.notes.len() {
            self.panes.notes.open(index);
            if self.panes.notes.notes[left].is_blank() {
                self.trash_note(left);
            }
        }
        self.show_notes(cx);
    }

    pub fn open_next_note(&mut self, cx: &mut Context<Self>) {
        self.open_note_at(1, cx);
    }

    pub fn open_previous_note(&mut self, cx: &mut Context<Self>) {
        self.open_note_at(self.panes.notes.notes.len() - 1, cx);
    }

    /// 往后数第 `offset` 份，到头了从头数。
    fn open_note_at(&mut self, offset: usize, cx: &mut Context<Self>) {
        let notes = &self.panes.notes;
        self.open_note((notes.current + offset) % notes.notes.len(), cx);
    }

    /// 移到废纸篓。只剩一份时没有列表，也就不能删。
    pub fn delete_note(&mut self, index: usize, cx: &mut Context<Self>) {
        self.panes.notes.error = None;
        if self.panes.notes.has_list() && index < self.panes.notes.notes.len() {
            self.trash_note(index);
        }
        self.show_notes(cx);
    }

    /// 移不走的留着，并说明原因。
    fn trash_note(&mut self, index: usize) {
        let note = &self.panes.notes.notes[index];
        if let Some(path) = self.store.notes_mut().release(&note.id)
            && let Err(error) = self.files.ops().trash(&path)
        {
            log::error!("{} 没有移到废纸篓：{error:#}", path.display());
            self.panes.notes.error = Some(
                format!(
                    "{}{error}",
                    tr("没有移到废纸篓：", "Couldn't move the note to the Trash: ")
                )
                .into(),
            );
            return;
        }
        self.panes.notes.remove(index);
    }

    pub fn toggle_note_list(&mut self, cx: &mut Context<Self>) {
        self.panes.notes.list_hidden = !self.panes.notes.list_hidden;
        self.show_notes(cx);
    }

    fn show_notes(&mut self, cx: &mut Context<Self>) {
        self.panes.focus(PaneKind::Notes);
        self.save_session();
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_title_is_the_first_line_with_words() {
        for (text, expected) in [
            ("买牛奶\n第二行", Some("买牛奶")),
            ("\n\n  ## 标题  \n正文", Some("标题")),
            ("- 回复邮件", Some("回复邮件")),
            ("---\n正文", Some("正文")),
            ("#标签", Some("#标签")),
            ("-5 度", Some("-5 度")),
            ("", None),
            (" \n#\n", None),
        ] {
            assert_eq!(title(text), expected, "{text:?}");
        }
    }

    #[test]
    fn removing_keeps_looking_at_the_same_note_or_the_next() {
        let pane = |current: &str| {
            let note = |id: &str| Note::new(id.into(), id.to_owned());
            let rest = vec![note("b"), note("c")];
            NotesPane::new(note("a"), rest, Some(Path::new(current)), false)
        };
        for (current, removed, expected) in [
            ("b", 0, "b"),
            ("b", 2, "b"),
            ("a", 0, "b"),
            ("b", 1, "c"),
            ("c", 2, "b"),
            ("没有这份", 2, "a"),
        ] {
            let mut pane = pane(current);
            pane.remove(removed);
            assert_eq!(pane.current().id, Path::new(expected));
        }
    }
}
