//! 持久化：剪贴板历史、笔记、文件暂存目录。
//!
//! 全是普通文件，放在一个目录里。剪贴板和笔记可能有隐私内容，目录和文件都只有本人能读。

mod blobs;
mod notes;
mod saver;
mod shelf;

use std::{
    fs::{self, File, TryLockError},
    io,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context as _, bail};
use gpui::BackgroundExecutor;
use serde::{Deserialize, Serialize};

pub use blobs::Blobs;
#[cfg(test)]
pub use blobs::tests::png;
pub use notes::NoteFiles;
use saver::Saver;
pub use shelf::{Shelf, ShelfFile};

use crate::app::{ClipEntry, PaneKind, Settings};

pub struct Store {
    history: Saver,
    notes: NoteFiles,
    session: Saver,
    settings: Saver,
    blobs: Blobs,
    shelf: Shelf,
    /// 占着数据目录，进程结束时由系统释放，崩溃也一样。
    _lock: File,
}

/// 重启后要恢复的界面状态。
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub focused: PaneKind,
    /// 正在看哪份笔记，见 [`NoteFiles`]。
    #[serde(default)]
    pub note: Option<PathBuf>,
    #[serde(default)]
    pub note_list_hidden: bool,
}

impl Store {
    /// `~/Library/Application Support/topdrawer`
    pub fn default_dir() -> anyhow::Result<PathBuf> {
        let home = std::env::home_dir().context("找不到用户目录")?;
        Ok(home.join("Library/Application Support/topdrawer"))
    }

    /// 同一个目录同时只能打开一次，两个进程一起写会互相覆盖。
    pub fn open(dir: &Path, executor: &BackgroundExecutor) -> anyhow::Result<Self> {
        create_private_dir(dir)?;
        // 要先锁住再碰别的：下面会清理没复制完的文件，那可能是另一个进程正在复制的。
        let lock = lock(dir)?;
        create_private_dir(&dir.join("clipboard/blobs/thumbs"))?;
        let saver = |name: &str| Saver::new(dir.join(name), executor.clone());
        Ok(Self {
            history: saver("clipboard/history.json"),
            notes: NoteFiles::open(dir, executor)?,
            session: saver("session.json"),
            settings: saver("settings.json"),
            blobs: Blobs::new(dir.join("clipboard/blobs")),
            shelf: Shelf::open(dir.join("files"))?,
            _lock: lock,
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
        entries.retain(|entry| {
            entry
                .image_file()
                .is_none_or(|file| self.blobs.contains(file))
        });
        self.blobs.retain(&entries);
        entries
    }

    pub fn save_history(&self, entries: &[ClipEntry]) {
        self.history.save_json(&entries);
    }

    pub fn notes(&self) -> &NoteFiles {
        &self.notes
    }

    pub fn notes_mut(&mut self) -> &mut NoteFiles {
        &mut self.notes
    }

    pub fn load_session(&self) -> Session {
        load_json(self.session.path()).unwrap_or_default()
    }

    pub fn save_session(&self, session: &Session) {
        self.session.save_json(session);
    }

    pub fn load_settings(&self) -> Settings {
        load_json(self.settings.path()).unwrap_or_default()
    }

    pub fn save_settings(&self, settings: &Settings) {
        self.settings.save_json(settings);
    }

    /// 把还没写的都写掉，退出前调用。
    pub fn flush(&self) {
        for saver in [&self.history, &self.session, &self.settings] {
            saver.flush();
        }
        self.notes.flush();
    }
}

fn lock(dir: &Path) -> anyhow::Result<File> {
    let path = dir.join(".lock");
    let file = File::create(&path).with_context(|| format!("建不了 {}", path.display()))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => bail!("已经有一个 topdrawer 在运行"),
        Err(TryLockError::Error(error)) => Err(error).context("锁不住数据目录"),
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
        let session = || Session {
            focused: PaneKind::Notes,
            note: Some("notes/a.md".into()),
            note_list_hidden: true,
        };
        let mut store = open(dir.path(), cx);
        store.save_history(&entries);
        store
            .notes_mut()
            .save(Path::new("notes/a.md"), "# 笔记\n中文");
        store.save_session(&session());
        store.flush();
        drop(store);

        let store = open(dir.path(), cx);
        assert_eq!(store.load_history(), entries);
        assert_eq!(
            store.notes().load(),
            [("notes/a.md".into(), "# 笔记\n中文".into())]
        );
        assert_eq!(store.load_session(), session());
    }

    #[gpui::test]
    fn sessions_from_older_versions_still_load(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("session.json"), r#"{"focused":"notes"}"#).unwrap();
        let session = open(dir.path(), cx).load_session();
        assert_eq!(session.focused, PaneKind::Notes);
        assert_eq!((session.note, session.note_list_hidden), (None, false));
    }

    #[gpui::test]
    fn first_launch_starts_empty(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let store = open(&dir.path().join("还没有的目录"), cx);
        assert!(store.load_history().is_empty());
        assert!(store.notes().load().is_empty());
        assert_eq!(store.load_session(), Session::default());
    }

    #[gpui::test]
    fn a_second_instance_is_refused_and_touches_nothing(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let first = open(dir.path(), cx);
        let copying = dir.path().join("files/.incoming/正在复制");
        fs::write(&copying, "").unwrap();

        let error = Store::open(dir.path(), &cx.executor()).err().unwrap();
        assert_eq!(error.to_string(), "已经有一个 topdrawer 在运行");
        assert!(copying.exists(), "不能清掉第一个进程正在复制的文件");

        // 第一个退出后，锁文件还在，但不影响再次打开。
        drop(first);
        assert!(dir.path().join(".lock").exists());
        open(dir.path(), cx);
    }

    #[gpui::test]
    fn unreadable_files_are_set_aside(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let mut store = open(dir.path(), cx);
        fs::write(dir.path().join("notes.md"), [0xff, 0xfe, 0x00]).unwrap();
        assert!(store.notes().load().is_empty());
        store.notes_mut().save(Path::new("notes.md"), "新的");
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
        let mut store = open(&dir, cx);
        store.notes_mut().save(Path::new("notes/a.md"), "秘密");
        store.flush();
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&dir), 0o700);
        assert_eq!(mode(&dir.join("notes")), 0o700);
        assert_eq!(mode(&dir.join("notes/a.md")), 0o600);
    }
}
