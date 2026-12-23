//! 剪贴板历史：什么该记，以及轮询。

use std::{path::PathBuf, time::Duration};

use gpui::{App, ClipboardEntry, ClipboardItem, Entity, Image, SharedString};
use serde::{Deserialize, Serialize};

use super::{AppState, ListPane};
use crate::platform::ClipboardWatcher;

const POLL_INTERVAL: Duration = Duration::from_millis(500);
/// 再大的文字和图片不记：历史每次变动都整份重写，单条太大会拖慢。
const MAX_TEXT_BYTES: usize = 1 << 20;
const MAX_IMAGE_BYTES: usize = 32 << 20;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum ClipContent {
    Text { text: SharedString },
    Image { file: String },
}

/// 历史里的一条。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClipEntry {
    #[serde(flatten)]
    pub content: ClipContent,
    /// 从哪个应用复制的，`.app` 的路径。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<PathBuf>,
    /// 复制的时刻，Unix 秒。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copied_at: Option<i64>,
    /// 置顶的排在最前面，不会被新的挤掉。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pinned: bool,
}

/// 内容一样就是同一条，不管是从哪、什么时候复制的，有没有置顶。
impl PartialEq for ClipEntry {
    fn eq(&self, other: &Self) -> bool {
        self.content == other.content
    }
}

impl From<ClipContent> for ClipEntry {
    fn from(content: ClipContent) -> Self {
        Self {
            content,
            app: None,
            copied_at: None,
            pinned: false,
        }
    }
}

impl ClipEntry {
    #[cfg(test)]
    pub fn text(text: impl Into<SharedString>) -> Self {
        ClipContent::Text { text: text.into() }.into()
    }

    #[cfg(test)]
    pub fn image(file: String) -> Self {
        ClipContent::Image { file }.into()
    }

    pub fn image_file(&self) -> Option<&str> {
        match &self.content {
            ClipContent::Text { .. } => None,
            ClipContent::Image { file } => Some(file),
        }
    }

    /// `query` 要先转成小写。图片没有文字，搜不到。
    pub fn matches(&self, query: &str) -> bool {
        match &self.content {
            ClipContent::Text { text } => text.to_lowercase().contains(query),
            ClipContent::Image { .. } => false,
        }
    }
}

/// 历史的顺序：置顶的在最前，后置顶的在上；其余的新的在前。
impl ListPane<ClipEntry> {
    /// 最近记下的那条，不算置顶的。
    pub(super) fn newest(&self) -> Option<&ClipEntry> {
        self.items().iter().find(|entry| !entry.pinned)
    }

    /// 记一条，已经有的就移上来。置顶的不动，只更新时间。返回超过 `limit` 被去掉的。
    pub(super) fn record(&mut self, entry: ClipEntry, limit: usize) -> Vec<ClipEntry> {
        let mut items = self.items().to_vec();
        if let Some(pinned) = items.iter_mut().find(|item| item.pinned && **item == entry) {
            pinned.copied_at = entry.copied_at;
        } else {
            items.retain(|item| *item != entry);
            items.insert(count_pinned(&items), entry);
        }
        self.keep(items, limit)
    }

    /// 去掉超过 `limit` 的并返回。置顶的不占条数。
    pub(super) fn trim(&mut self, limit: usize) -> Vec<ClipEntry> {
        self.keep(self.items().to_vec(), limit)
    }

    fn keep(&mut self, mut items: Vec<ClipEntry>, limit: usize) -> Vec<ClipEntry> {
        let kept = count_pinned(&items) + limit;
        let removed = items.split_off(kept.min(items.len()));
        self.set_items(items);
        removed
    }

    /// 置顶，或者取消置顶，回到按时间该在的位置。
    pub(super) fn toggle_pinned(&mut self, index: usize) {
        let mut items = self.items().to_vec();
        if index >= items.len() {
            return;
        }
        let mut entry = items.remove(index);
        entry.pinned = !entry.pinned;
        let position = if entry.pinned {
            0
        } else {
            let older = |item: &ClipEntry| !item.pinned && item.copied_at <= entry.copied_at;
            items.iter().position(older).unwrap_or(items.len())
        };
        items.insert(position, entry);
        self.set_items(items);
    }

    /// 只留置顶的，返回去掉的。
    pub(super) fn clear(&mut self) -> Vec<ClipEntry> {
        self.trim(0)
    }
}

fn count_pinned(items: &[ClipEntry]) -> usize {
    items.iter().filter(|entry| entry.pinned).count()
}

pub(super) fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}

/// 从系统剪贴板读到的、该记下来的内容。图片还没落盘。
#[derive(Debug, PartialEq)]
enum Copied {
    Text(String),
    Image(Image),
}

impl Copied {
    fn from_item(item: ClipboardItem) -> Option<Self> {
        let is_files = |entry: &ClipboardEntry| matches!(entry, ClipboardEntry::ExternalPaths(_));
        // 在访达里复制文件时，附带的文字只是文件名，记下来没有用。文件归文件栏管。
        if item.entries.iter().any(is_files) {
            return None;
        }
        match item.entries.into_iter().next()? {
            ClipboardEntry::String(string) => {
                let keep = !string.text.trim().is_empty() && string.text.len() <= MAX_TEXT_BYTES;
                keep.then_some(Self::Text(string.text))
            }
            ClipboardEntry::Image(image) => {
                (image.bytes.len() <= MAX_IMAGE_BYTES).then_some(Self::Image(image))
            }
            ClipboardEntry::ExternalPaths(_) => None,
        }
    }
}

/// 一直盯着剪贴板，变了就记进历史。
pub fn watch(state: &Entity<AppState>, mut watcher: impl ClipboardWatcher + 'static, cx: &App) {
    let state = state.downgrade();
    cx.spawn(async move |cx| {
        let mut changed = false;
        loop {
            cx.background_executor().timer(POLL_INTERVAL).await;
            changed |= watcher.changed();
            if !std::mem::take(&mut changed) || watcher.is_private() {
                continue;
            }
            let app = watcher.source();
            let item = cx.update(|cx| cx.read_from_clipboard());
            // 读的过程中又变了，读到的内容和刚才查的标记可能对不上，丢掉重来。
            if watcher.changed() {
                changed = true;
                continue;
            }
            let content = match item.and_then(Copied::from_item) {
                None => continue,
                Some(Copied::Text(text)) => ClipContent::Text { text: text.into() },
                Some(Copied::Image(image)) => {
                    let Ok(blobs) = state.read_with(cx, |state, _| state.blobs().clone()) else {
                        return;
                    };
                    // 等图片存完再看下一次变化，历史的顺序才不会乱。
                    let stored = cx
                        .background_executor()
                        .spawn(async move { blobs.add(&image) });
                    match stored.await {
                        Ok(file) => ClipContent::Image { file },
                        Err(error) => {
                            log::warn!("图片没有记进历史：{error:#}");
                            continue;
                        }
                    }
                }
            };
            let entry = ClipEntry {
                content,
                app,
                copied_at: Some(now()),
                pinned: false,
            };
            if state
                .update(cx, |state, cx| state.record(entry, cx))
                .is_err()
            {
                return;
            }
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use gpui::{ClipboardString, ExternalPaths, ImageFormat};

    use super::*;

    fn string(text: &str) -> ClipboardEntry {
        ClipboardEntry::String(ClipboardString::new(text.into()))
    }

    fn copied(entries: Vec<ClipboardEntry>) -> Option<Copied> {
        Copied::from_item(ClipboardItem { entries })
    }

    #[test]
    fn keeps_text_as_it_is() {
        assert_eq!(
            copied(vec![string("  a\nb ")]),
            Some(Copied::Text("  a\nb ".into()))
        );
    }

    #[test]
    fn skips_blank_oversized_and_files() {
        assert_eq!(copied(vec![]), None);
        assert_eq!(copied(vec![string(" \n\t")]), None);
        assert_eq!(copied(vec![string(&"a".repeat(MAX_TEXT_BYTES + 1))]), None);
        let huge = Image::from_bytes(ImageFormat::Png, vec![0; MAX_IMAGE_BYTES + 1]);
        assert_eq!(copied(vec![ClipboardEntry::Image(huge)]), None);
        let files = ClipboardEntry::ExternalPaths(ExternalPaths(vec!["/tmp/a".into()].into()));
        assert_eq!(copied(vec![files, string("a")]), None);
    }

    /// `(内容, 时间)`，新的在前。
    fn history(entries: &[(&str, i64)]) -> ListPane<ClipEntry> {
        let entry = |(text, at): &(&str, i64)| copied_at(text, *at);
        ListPane::new(entries.iter().map(entry).collect())
    }

    fn copied_at(text: &str, at: i64) -> ClipEntry {
        ClipEntry {
            copied_at: Some(at),
            ..ClipEntry::text(text.to_owned())
        }
    }

    /// 置顶的后面带星号。
    fn shown(list: &ListPane<ClipEntry>) -> String {
        shown_items(list.items())
    }

    fn shown_items(items: &[ClipEntry]) -> String {
        let text = |entry: &ClipEntry| match &entry.content {
            ClipContent::Text { text } => format!("{text}{}", if entry.pinned { "*" } else { "" }),
            ClipContent::Image { file } => file.clone(),
        };
        items.iter().map(text).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn recording_deduplicates_and_puts_the_newest_first() {
        let mut list = history(&[]);
        for (at, text) in ["a", "b", "c", "a"].into_iter().enumerate() {
            assert!(list.record(copied_at(text, at as i64), 10).is_empty());
        }
        assert_eq!(shown(&list), "a c b");
    }

    #[test]
    fn recording_drops_the_oldest_beyond_the_limit() {
        let mut list = history(&[("b", 2), ("a", 1)]);
        assert_eq!(shown_items(&list.record(copied_at("c", 3), 2)), "a");
        assert_eq!(shown(&list), "c b");
        // 已有的条目移上来，总数不变，不该挤掉别的。
        assert!(list.record(copied_at("b", 4), 2).is_empty());
        assert_eq!(shown(&list), "b c");
    }

    #[test]
    fn pinned_entries_stay_on_top_and_are_never_pushed_out() {
        let mut list = history(&[("c", 3), ("b", 2), ("a", 1)]);
        list.toggle_pinned(2);
        list.toggle_pinned(2);
        assert_eq!(shown(&list), "b* a* c", "后置顶的在上");
        assert_eq!(shown_items(&list.record(copied_at("d", 4), 1)), "c");
        assert_eq!(shown(&list), "b* a* d");

        // 又复制了一次置顶的，位置不变。
        assert!(list.record(copied_at("a", 5), 1).is_empty());
        assert_eq!(shown(&list), "b* a* d");
        assert_eq!(list.newest(), Some(&ClipEntry::text("d")));

        assert_eq!(shown_items(&list.clear()), "d");
        assert_eq!(shown(&list), "b* a*");
        assert_eq!(list.newest(), None);
    }

    #[test]
    fn unpinning_puts_the_entry_back_where_it_was() {
        let mut list = history(&[("c", 3), ("b", 2), ("a", 1)]);
        for index in 0..3 {
            list.select(index);
            list.toggle_pinned(index);
            assert_eq!(list.cursor(), Some(0), "选中项跟着走");
            list.toggle_pinned(0);
            assert_eq!(shown(&list), "c b a");
            assert_eq!(list.cursor(), Some(index));
        }
        list.toggle_pinned(9);
        assert_eq!(shown(&list), "c b a");
    }

    #[test]
    fn history_file_format_is_stable() {
        let entries = [
            ClipEntry::text("a"),
            ClipEntry {
                app: Some("/Applications/Safari.app".into()),
                copied_at: Some(1_766_400_000),
                pinned: true,
                ..ClipEntry::image("0f.png".into())
            },
        ];
        // 只有内容的，就是最早的版本写的样子。
        let json = concat!(
            r#"[{"kind":"text","text":"a"},{"kind":"image","file":"0f.png","#,
            r#""app":"/Applications/Safari.app","copied_at":1766400000,"pinned":true}]"#
        );
        assert_eq!(serde_json::to_string(&entries).unwrap(), json);

        let read: Vec<ClipEntry> = serde_json::from_str(json).unwrap();
        assert_eq!(read, entries);
        assert_eq!((&read[0].app, read[0].copied_at), (&None, None));
        assert_eq!((read[0].pinned, read[1].pinned), (false, true));
        assert_eq!(read[1].app, entries[1].app);
        assert_eq!(read[1].copied_at, entries[1].copied_at);
    }

    #[test]
    fn search_ignores_case_and_skips_pictures() {
        assert!(ClipEntry::text("Cargo 构建").matches("cargo"));
        assert!(ClipEntry::text("Cargo 构建").matches("构建"));
        assert!(!ClipEntry::text("Cargo 构建").matches("npm"));
        assert!(!ClipEntry::image("0f.png".into()).matches("0f"));
    }
}
