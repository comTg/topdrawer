//! 延迟写盘：改动攒一会儿，在后台线程写最新的一份。

use std::{
    fs,
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

use gpui::BackgroundExecutor;
use serde::Serialize;

/// 从第一处没保存的改动算起，最多过这么久就写盘。
pub const DELAY: Duration = Duration::from_millis(500);

#[derive(Clone)]
pub struct Saver(Arc<Inner>);

struct Inner {
    path: PathBuf,
    executor: BackgroundExecutor,
    pending: Mutex<Option<Vec<u8>>>,
    /// 写盘时持有，保证先后顺序。和 `pending` 分开，写盘时界面线程不用等。
    writing: Mutex<()>,
}

impl Saver {
    pub fn new(path: PathBuf, executor: BackgroundExecutor) -> Self {
        Self(Arc::new(Inner {
            path,
            executor,
            pending: Mutex::new(None),
            writing: Mutex::new(()),
        }))
    }

    pub fn path(&self) -> &Path {
        &self.0.path
    }

    pub fn save(&self, bytes: Vec<u8>) {
        let already_scheduled = self.0.pending.lock().unwrap().replace(bytes).is_some();
        if already_scheduled {
            return;
        }
        let this = self.clone();
        let delay = self.0.executor.timer(DELAY);
        self.0
            .executor
            .spawn(async move {
                delay.await;
                this.flush();
            })
            .detach();
    }

    pub fn save_json(&self, value: &impl Serialize) {
        match serde_json::to_vec_pretty(value) {
            Ok(bytes) => self.save(bytes),
            Err(error) => log::error!("序列化 {} 失败：{error}", self.path().display()),
        }
    }

    /// 立刻写掉还没写的内容。
    pub fn flush(&self) {
        let _writing = self.0.writing.lock().unwrap();
        let Some(bytes) = self.0.pending.lock().unwrap().take() else {
            return;
        };
        if let Err(error) = write_atomically(&self.0.path, &bytes) {
            log::error!("保存 {} 失败：{error}", self.path().display());
        }
    }
}

/// 先写临时文件再改名，中途崩溃也不会留下半个文件。
pub fn write_atomically(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".tmp");
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&temporary)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    fs::rename(&temporary, path)
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::*;

    #[gpui::test]
    fn writes_the_latest_content_after_the_delay(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        let saver = Saver::new(path.clone(), cx.executor());
        saver.save(b"1".to_vec());
        saver.save(b"2".to_vec());
        cx.run_until_parked();
        assert!(!path.exists(), "还没到时间，不该写盘");

        cx.executor().advance_clock(DELAY);
        cx.run_until_parked();
        assert_eq!(fs::read(&path).unwrap(), b"2");

        // 写完之后的改动要重新计时，不能丢。
        saver.save(b"3".to_vec());
        cx.executor().advance_clock(DELAY);
        cx.run_until_parked();
        assert_eq!(fs::read(&path).unwrap(), b"3");
    }
}
