//! 文件暂存目录。

use std::{
    cmp::Reverse,
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use anyhow::{Context as _, bail};
use gpui::SharedString;

use crate::{platform::FileOps, text::tr};

/// 复制先落在这里，完成后再改名挪出去，列表里不会出现半个文件。
const INCOMING: &str = ".incoming";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShelfFile {
    pub name: SharedString,
    pub path: PathBuf,
    pub is_dir: bool,
}

#[derive(Clone)]
pub struct Shelf {
    dir: PathBuf,
    /// 挑名字和改名要一气呵成，否则两个同名文件一起拖进来会互相覆盖。
    naming: Arc<Mutex<()>>,
}

impl Shelf {
    pub fn open(dir: PathBuf) -> anyhow::Result<Self> {
        let incoming = dir.join(INCOMING);
        if incoming.exists() {
            // 上次复制到一半退出留下的，原文件都还在。
            fs::remove_dir_all(&incoming).context("清不掉没复制完的文件")?;
        }
        super::create_private_dir(&incoming)?;
        Ok(Self {
            dir,
            naming: Arc::default(),
        })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// 新放进来的在前面。
    pub fn list(&self) -> Vec<ShelfFile> {
        let entries = match fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(error) => {
                log::error!("读不了 {}：{error}", self.dir.display());
                return Vec::new();
            }
        };
        let mut files: Vec<_> = entries
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') {
                    return None;
                }
                let metadata = entry.metadata().ok()?;
                // 复制会保留修改时间，只有 ctime 是放进来的时间。
                let added = (metadata.ctime(), metadata.ctime_nsec());
                let file = ShelfFile {
                    name: name.into(),
                    path: entry.path(),
                    is_dir: metadata.is_dir(),
                };
                Some((added, file))
            })
            .collect();
        files.sort_by_key(|(added, file)| (Reverse(*added), file.name.clone()));
        files.into_iter().map(|(_, file)| file).collect()
    }

    /// 复制一份进来，重名加序号。大文件很慢，别在界面线程上调。
    /// 本来就在暂存区里的返回 `None`。
    pub fn import(&self, source: &Path, ops: &dyn FileOps) -> anyhow::Result<Option<PathBuf>> {
        let name = source
            .file_name()
            .context(tr("没有文件名", "it has no file name"))?;
        let dir = self.dir.canonicalize()?;
        let parent = source
            .parent()
            .context(tr("没有上级目录", "it has no parent folder"))?
            .canonicalize()?;
        if parent == dir {
            return Ok(None);
        }
        if dir.starts_with(parent.join(name)) {
            bail!(tr(
                "不能把暂存区所在的文件夹放进暂存区",
                "it contains the shelf itself"
            ));
        }

        // 每次复制用单独的子目录，同名文件同时进来也不冲突。
        let staging = tempfile::tempdir_in(self.dir.join(INCOMING))?;
        let copied = staging.path().join(name);
        ops.copy(source, &copied)?;

        let _naming = self.naming.lock().unwrap();
        let target = free_path(&self.dir, Path::new(name));
        fs::rename(&copied, &target)?;
        Ok(Some(target))
    }
}

/// `a.txt` 已经有了就试 `a 2.txt`、`a 3.txt`……
fn free_path(dir: &Path, name: &Path) -> PathBuf {
    // 不用 `exists`：指向不存在目标的符号链接也占着名字。
    let taken = |path: &Path| path.symlink_metadata().is_ok();
    let original = dir.join(name);
    if !taken(&original) {
        return original;
    }
    // `v1.2` 这样的文件夹，点后面不是扩展名。
    let extension = name
        .extension()
        .and_then(|extension| extension.to_str())
        .filter(|extension| extension.contains(|c: char| c.is_ascii_alphabetic()));
    let name = name.to_string_lossy();
    let (stem, suffix) = match extension {
        Some(extension) => name.split_at(name.len() - extension.len() - 1),
        None => (name.as_ref(), ""),
    };
    (2..)
        .map(|n| dir.join(format!("{stem} {n}{suffix}")))
        .find(|path| !taken(path))
        .expect("序号用不完")
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;
    use crate::platform::MacFileOps;

    struct Fixture {
        _root: tempfile::TempDir,
        outside: PathBuf,
        shelf: Shelf,
    }

    impl Fixture {
        fn new() -> Self {
            let root = tempfile::tempdir().unwrap();
            let outside = root.path().join("outside");
            fs::create_dir(&outside).unwrap();
            let shelf = Shelf::open(root.path().join("data/files")).unwrap();
            Self {
                _root: root,
                outside,
                shelf,
            }
        }

        fn write(&self, name: &str, content: &str) -> PathBuf {
            let path = self.outside.join(name);
            fs::write(&path, content).unwrap();
            path
        }

        fn import(&self, path: &Path) -> anyhow::Result<Option<PathBuf>> {
            self.shelf.import(path, &MacFileOps)
        }

        fn names(&self) -> Vec<String> {
            let mut names: Vec<_> = self
                .shelf
                .list()
                .iter()
                .map(|file| file.name.to_string())
                .collect();
            names.sort();
            names
        }
    }

    #[test]
    fn importing_copies_and_never_overwrites() {
        let fixture = Fixture::new();
        for content in ["1", "2", "3"] {
            let source = fixture.write("报价单.xlsx", content);
            fixture.import(&source).unwrap();
            assert!(source.exists(), "原文件要留在原处");
        }
        assert_eq!(
            fixture.names(),
            ["报价单 2.xlsx", "报价单 3.xlsx", "报价单.xlsx"]
        );
        let read = |name| fs::read_to_string(fixture.shelf.dir.join(name)).unwrap();
        assert_eq!(read("报价单.xlsx"), "1");
        assert_eq!(read("报价单 3.xlsx"), "3");
    }

    #[test]
    fn numbering_goes_before_real_extensions_only() {
        let dir = tempfile::tempdir().unwrap();
        for (name, expected) in [
            ("a.txt", "a 2.txt"),
            ("无扩展名", "无扩展名 2"),
            ("v1.2", "v1.2 2"),
            ("a.tar.gz", "a.tar 2.gz"),
            (".env", ".env 2"),
            ("My.app", "My 2.app"),
        ] {
            fs::write(dir.path().join(name), "").unwrap();
            let free = free_path(dir.path(), Path::new(name));
            assert_eq!(free, dir.path().join(expected));
        }
    }

    #[test]
    fn folders_come_in_whole() {
        let fixture = Fixture::new();
        let folder = fixture.outside.join("素材");
        fs::create_dir_all(folder.join("子目录")).unwrap();
        fs::write(folder.join("子目录/a.txt"), "a").unwrap();
        symlink("子目录/a.txt", folder.join("链接")).unwrap();
        fixture.import(&folder).unwrap();

        let listed = fixture.shelf.list();
        assert!(listed[0].is_dir);
        let copied = &listed[0].path;
        assert_eq!(
            fs::read_to_string(copied.join("子目录/a.txt")).unwrap(),
            "a"
        );
        assert!(copied.join("链接").is_symlink(), "链接要原样保留");
    }

    #[test]
    fn newest_comes_first() {
        let fixture = Fixture::new();
        for name in ["b", "a", "c"] {
            fixture.import(&fixture.write(name, "")).unwrap();
        }
        let names: Vec<_> = fixture
            .shelf
            .list()
            .iter()
            .map(|file| file.name.to_string())
            .collect();
        assert_eq!(names, ["c", "a", "b"]);
    }

    #[test]
    fn dropping_a_shelf_file_back_does_nothing() {
        let fixture = Fixture::new();
        fixture.import(&fixture.write("a", "")).unwrap();
        let inside = fixture.shelf.list()[0].path.clone();
        assert_eq!(fixture.import(&inside).unwrap(), None);
        assert_eq!(fixture.names(), ["a"]);
    }

    #[test]
    fn the_folder_containing_the_shelf_is_refused() {
        let fixture = Fixture::new();
        let data = fixture.shelf.dir.parent().unwrap().to_path_buf();
        assert!(fixture.import(&data).is_err());
        assert!(fixture.names().is_empty());
    }

    #[test]
    fn failed_copies_leave_nothing_behind() {
        let fixture = Fixture::new();
        assert!(fixture.import(&fixture.outside.join("不存在")).is_err());
        assert!(fixture.names().is_empty());
        let incoming = fixture.shelf.dir.join(INCOMING);
        assert_eq!(fs::read_dir(incoming).unwrap().count(), 0);
    }
}
