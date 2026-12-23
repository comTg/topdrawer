//! 剪贴板历史：什么该记，以及轮询。

use std::time::Duration;

use gpui::{App, ClipboardEntry, ClipboardItem, Entity, Image, SharedString};
use serde::{Deserialize, Serialize};

use super::AppState;
use crate::platform::ClipboardWatcher;

/// 历史最多留几条。
pub const LIMIT: usize = 50;
const POLL_INTERVAL: Duration = Duration::from_millis(500);
/// 再大的文字和图片不记：历史每次变动都整份重写，单条太大会拖慢。
const MAX_TEXT_BYTES: usize = 1 << 20;
const MAX_IMAGE_BYTES: usize = 32 << 20;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum ClipEntry {
    Text { text: SharedString },
    Image { file: String },
}

impl ClipEntry {
    pub fn text(text: impl Into<SharedString>) -> Self {
        Self::Text { text: text.into() }
    }

    pub fn image_file(&self) -> Option<&str> {
        match self {
            Self::Text { .. } => None,
            Self::Image { file } => Some(file),
        }
    }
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
            let item = cx.update(|cx| cx.read_from_clipboard());
            // 读的过程中又变了，读到的内容和刚才查的标记可能对不上，丢掉重来。
            if watcher.changed() {
                changed = true;
                continue;
            }
            let entry = match item.and_then(Copied::from_item) {
                None => continue,
                Some(Copied::Text(text)) => ClipEntry::text(text),
                Some(Copied::Image(image)) => {
                    let Ok(blobs) = state.read_with(cx, |state, _| state.blobs().clone()) else {
                        return;
                    };
                    // 等图片存完再看下一次变化，历史的顺序才不会乱。
                    let stored = cx
                        .background_executor()
                        .spawn(async move { blobs.add(&image) });
                    match stored.await {
                        Ok(file) => ClipEntry::Image { file },
                        Err(error) => {
                            log::warn!("图片没有记进历史：{error:#}");
                            continue;
                        }
                    }
                }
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
            ClipEntry::Image {
                file: "0f.png".into(),
            },
        ];
        assert_eq!(
            serde_json::to_string(&entries).unwrap(),
            r#"[{"kind":"text","text":"a"},{"kind":"image","file":"0f.png"}]"#
        );
    }
}
