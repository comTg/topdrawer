//! 持久化：剪贴板历史、笔记、文件暂存目录。
//!
//! 全是普通文件，放在一个目录里。剪贴板和笔记可能有隐私内容，目录和文件都只有本人能读。

mod blobs;
mod saver;
mod shelf;

use std::{
    fs, io,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::Context as _;
use gpui::BackgroundExecutor;
use serde::{Deserialize, Serialize};

pub use blobs::Blobs;
#[cfg(test)]
pub use blobs::tests::png;
use saver::Saver;
pub use shelf::{Shelf, ShelfFile};

use crate::app::{ClipEntry, PaneKind};

pub struct Store {
    history: Saver,
    notes: Saver,
    session: Saver,
    blobs: Blobs,
    shelf: Shelf,
}

/// 重启后要恢复的界面状态。
#[derive(Serialize, Deserialize)]
struct Session {
    focused: PaneKind,
}

impl Store {
    /// `~/Library/Application Support/topdrawer`
    pub fn default_dir() -> anyhow::Result<PathBuf> {
        let home = std::env::home_dir().context("找不到用户目录")?;
        Ok(home.join("Library/Application Support/topdrawer"))
    }

    pub fn open(dir: &Path, executor: &BackgroundExecutor) -> anyhow::Result<Self> {
        create_private_dir(&dir.join("clipboard/blobs/thumbs"))?;
        let saver = |name: &str| Saver::new(dir.join(name), executor.clone());
        Ok(Self {
            history: saver("clipboard/history.json"),
            notes: saver("notes.md"),
            session: saver("session.json"),
            blobs: Blobs::new(dir.join("clipboard/blobs")),
            shelf: Shelf::open(dir.join("files"))?,
        })
    }

    pub fn blobs(&self) -> &Blobs {
        &self.blobs
    }

    pub fn shelf(&self) -> &Shelf {
        &self.shelf
    }

    pub fn load_history(&self) -> Vec<ClipEntry> {
        let mut entries: Vec<ClipEntry> = load_json(self.history.path()).unwrap_or_default();
        entries.retain(|entry| match entry {
            ClipEntry::Text { .. } => true,
            ClipEntry::Image { file } => self.blobs.contains(file),
        });
        self.blobs.retain(&entries);
        entries
    }

    pub fn save_history(&self, entries: &[ClipEntry]) {
        self.history.save_json(&entries);
    }

    pub fn load_notes(&self) -> String {
        load(self.notes.path(), |bytes| Ok(String::from_utf8(bytes)?)).unwrap_or_default()
    }

    pub fn save_notes(&self, text: &str) {
        self.notes.save(text.as_bytes().to_vec());
    }

    pub fn load_focused(&self) -> Option<PaneKind> {
        load_json(self.session.path()).map(|session: Session| session.focused)
    }

    pub fn save_focused(&self, focused: PaneKind) {
        self.session.save_json(&Session { focused });
    }

    /// 把还没写的都写掉，退出前调用。
    pub fn flush(&self) {
        for saver in [&self.history, &self.notes, &self.session] {
            saver.flush();
        }
    }
}

fn create_private_dir(dir: &Path) -> anyhow::Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .with_context(|| format!("建不了目录 {}", dir.display()))
}

fn load_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Option<T> {
    load(path, |bytes| Ok(serde_json::from_slice(&bytes)?))
}

/// 读不了的文件改名留在原处，不能让后面的保存把它盖掉。
fn load<T>(path: &Path, parse: impl FnOnce(Vec<u8>) -> anyhow::Result<T>) -> Option<T> {
    let error = match fs::read(path) {
        Ok(bytes) => match parse(bytes) {
            Ok(value) => return Some(value),
            Err(error) => error,
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => return None,
        Err(error) => error.into(),
    };
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    let mut aside = path.as_os_str().to_owned();
    aside.push(format!(".broken-{seconds}"));
    log::error!("读不了 {}：{error:#}，改名保留", path.display());
    if let Err(error) = fs::rename(path, &aside) {
        log::error!("改名也失败：{error}");
    }
    None
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use gpui::TestAppContext;

    use super::*;

    fn open(dir: &Path, cx: &TestAppContext) -> Store {
        Store::open(dir, &cx.executor()).unwrap()
    }

    #[gpui::test]
    fn everything_survives_a_round_trip(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let entries = [ClipEntry::text("第一条\n带换行"), ClipEntry::text("b")];
        let store = open(dir.path(), cx);
        store.save_history(&entries);
        store.save_notes("# 笔记\n中文");
        store.save_focused(PaneKind::Notes);
        store.flush();

        let store = open(dir.path(), cx);
        assert_eq!(store.load_history(), entries);
        assert_eq!(store.load_notes(), "# 笔记\n中文");
        assert_eq!(store.load_focused(), Some(PaneKind::Notes));
    }

    #[gpui::test]
    fn first_launch_starts_empty(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let store = open(&dir.path().join("还没有的目录"), cx);
        assert!(store.load_history().is_empty());
        assert_eq!(store.load_notes(), "");
        assert_eq!(store.load_focused(), None);
    }

    #[gpui::test]
    fn unreadable_files_are_set_aside(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let store = open(dir.path(), cx);
        fs::write(dir.path().join("notes.md"), [0xff, 0xfe, 0x00]).unwrap();
        assert_eq!(store.load_notes(), "");
        store.save_notes("新的");
        store.flush();

        let kept = fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|path| path.to_string_lossy().contains("notes.md.broken-"))
            .expect("坏文件应该还在");
        assert_eq!(fs::read(kept).unwrap(), [0xff, 0xfe, 0x00]);
    }

    #[gpui::test]
    fn files_are_private(cx: &mut TestAppContext) {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("topdrawer");
        let store = open(&dir, cx);
        store.save_notes("秘密");
        store.flush();
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&dir), 0o700);
        assert_eq!(mode(&dir.join("notes.md")), 0o600);
    }
}
