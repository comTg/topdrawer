//! 笔记的文件：一份一个 `.md`。
//!
//! `notes/` 里的用新建时间当文件名，所以按文件名排就是新建的先后，不用另建索引。
//! 以前只能存一份，存在 `notes.md` 里，留在原处，当作最早的一份。

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

use gpui::BackgroundExecutor;
use jiff::{ToSpan, ZonedDateTime};

use super::{Saver, load};

const DIR: &str = "notes";
const OLDEST: &str = "notes.md";

/// 用在数据目录里的相对位置认是哪一份，比如 `notes/2026-12-23 09.15.32.md`。
pub struct NoteFiles {
    data_dir: PathBuf,
    executor: BackgroundExecutor,
    /// 改过的才有。
    savers: HashMap<PathBuf, Saver>,
}

impl NoteFiles {
    pub(super) fn open(data_dir: &Path, executor: &BackgroundExecutor) -> anyhow::Result<Self> {
        super::create_private_dir(&data_dir.join(DIR))?;
        Ok(Self {
            data_dir: data_dir.to_owned(),
            executor: executor.clone(),
            savers: HashMap::new(),
        })
    }

    /// 新的在前。
    pub fn load(&self) -> Vec<(PathBuf, String)> {
        let mut ids = self.list();
        ids.sort_by(|a, b| b.cmp(a));
        ids.push(OLDEST.into());
        ids.into_iter()
            .filter_map(|id| {
                let text = load(&self.data_dir.join(&id), |bytes| {
                    Ok(String::from_utf8(bytes)?)
                })?;
                Some((id, text))
            })
            .collect()
    }

    fn list(&self) -> Vec<PathBuf> {
        let entries = match fs::read_dir(self.data_dir.join(DIR)) {
            Ok(entries) => entries,
            Err(error) => {
                log::error!("读不了笔记目录：{error}");
                return Vec::new();
            }
        };
        entries
            .flatten()
            .filter(|entry| {
                let path = entry.path();
                let hidden = entry.file_name().to_string_lossy().starts_with('.');
                !hidden && path.extension().is_some_and(|ext| ext == "md") && path.is_file()
            })
            .map(|entry| Path::new(DIR).join(entry.file_name()))
            .collect()
    }

    /// 给新的一份起名。`taken` 是还没存过盘、但已经用掉的。
    pub fn new_id(&self, taken: impl Fn(&Path) -> bool) -> PathBuf {
        let mut at = ZonedDateTime::now();
        loop {
            let id = Path::new(DIR).join(at.strftime("%Y-%m-%d %H.%M.%S.md").to_string());
            if !taken(&id) && !self.data_dir.join(&id).exists() {
                return id;
            }
            // 往后挪一秒，仍然排在前一份的前面。
            at = at.saturating_add(1.second());
        }
    }

    pub fn save(&mut self, id: &Path, text: &str) {
        let saver = self
            .savers
            .entry(id.to_owned())
            .or_insert_with_key(|id| Saver::new(self.data_dir.join(id), self.executor.clone()));
        saver.save(text.as_bytes().to_vec());
    }

    /// 要删掉这一份：先把没写的写掉，废纸篓里才是最新的，也免得删完又被写回来。
    /// 返回它在盘上的位置，从没存过的没有。
    pub fn release(&mut self, id: &Path) -> Option<PathBuf> {
        if let Some(saver) = self.savers.remove(id) {
            saver.flush();
        }
        let path = self.data_dir.join(id);
        path.exists().then_some(path)
    }

    pub(super) fn flush(&self) {
        for saver in self.savers.values() {
            saver.flush();
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::*;

    fn loaded(notes: &NoteFiles) -> Vec<(String, String)> {
        let name = |id: PathBuf| id.to_str().unwrap().to_owned();
        let notes = notes.load().into_iter();
        notes.map(|(id, text)| (name(id), text)).collect()
    }

    #[gpui::test]
    fn newest_comes_first_and_the_old_single_note_last(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let mut notes = NoteFiles::open(dir.path(), &cx.executor()).unwrap();
        assert!(notes.load().is_empty());

        fs::write(dir.path().join("notes.md"), "以前的").unwrap();
        // 同一秒里连着新建，名字不能重，顺序也不能乱。
        let mut ids: Vec<PathBuf> = Vec::new();
        for text in ["1", "2", "3"] {
            let id = notes.new_id(|id| ids.iter().any(|taken| taken == id));
            notes.save(&id, text);
            ids.push(id);
        }
        notes.flush();
        // 不是笔记的不管。
        for name in [".hidden.md", "a.md.tmp", "a.md.broken-1", "a.txt"] {
            fs::write(dir.path().join("notes").join(name), "别读").unwrap();
        }
        fs::create_dir(dir.path().join("notes/文件夹.md")).unwrap();

        let texts: Vec<_> = notes.load().into_iter().map(|(_, text)| text).collect();
        assert_eq!(texts, ["3", "2", "1", "以前的"]);
        assert!(
            dir.path().join("notes/文件夹.md").is_dir(),
            "不能改别人的名"
        );
    }

    #[gpui::test]
    fn the_old_note_is_edited_in_place(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.md");
        fs::write(&path, "以前的").unwrap();
        let mut notes = NoteFiles::open(dir.path(), &cx.executor()).unwrap();
        assert_eq!(loaded(&notes), [("notes.md".into(), "以前的".into())]);
        notes.save(Path::new("notes.md"), "改过");
        notes.flush();
        assert_eq!(fs::read_to_string(path).unwrap(), "改过");
    }

    #[gpui::test]
    fn released_notes_are_up_to_date_and_never_written_again(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let mut notes = NoteFiles::open(dir.path(), &cx.executor()).unwrap();
        let id = notes.new_id(|_| false);
        assert_eq!(notes.release(&id), None, "从没存过");
        notes.save(&id, "还没写盘");
        let path = notes.release(&id).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "还没写盘");

        fs::remove_file(&path).unwrap();
        cx.executor().advance_clock(super::super::saver::DELAY);
        cx.run_until_parked();
        assert!(!path.exists());
    }
}
