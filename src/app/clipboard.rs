//! 剪贴板历史：什么该记，以及轮询。

use std::{path::PathBuf, time::Duration};

use gpui::{App, ClipboardEntry, ClipboardItem, Entity, Image, SharedString};
use serde::{Deserialize, Serialize};

use super::AppState;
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
}

/// 内容一样就是同一条，不管是从哪、什么时候复制的。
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

    #[test]
    fn history_file_format_is_stable() {
        let entries = [
            ClipEntry::text("a"),
            ClipEntry {
                app: Some("/Applications/Safari.app".into()),
                copied_at: Some(1_766_400_000),
                ..ClipEntry::image("0f.png".into())
            },
        ];
        // 没有来源和时间的，就是以前版本写的样子。
        let json = concat!(
            r#"[{"kind":"text","text":"a"},{"kind":"image","file":"0f.png","#,
            r#""app":"/Applications/Safari.app","copied_at":1766400000}]"#
        );
        assert_eq!(serde_json::to_string(&entries).unwrap(), json);

        let read: Vec<ClipEntry> = serde_json::from_str(json).unwrap();
        assert_eq!(read, entries);
        assert_eq!((&read[0].app, read[0].copied_at), (&None, None));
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
