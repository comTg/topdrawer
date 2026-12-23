//! 文件和应用的系统图标。

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{Context, Image};

use super::AppState;
use crate::platform::FileOps;

/// 取一个要几毫秒，取过的留着。取不到的记 `None`，不反复试。
pub struct Icons {
    ops: Arc<dyn FileOps>,
    points: f32,
    loaded: HashMap<PathBuf, Option<Arc<Image>>>,
}

impl Icons {
    /// `points` 是在界面上的边长。
    pub fn new(ops: Arc<dyn FileOps>, points: f32) -> Self {
        Self {
            ops,
            points,
            loaded: HashMap::new(),
        }
    }

    pub fn get(&self, path: &Path) -> Option<Arc<Image>> {
        self.loaded.get(path).cloned().flatten()
    }

    /// 只留 `wanted` 里的，返回其中还没取过的。
    fn keep_only(&mut self, wanted: Vec<PathBuf>) -> Vec<PathBuf> {
        self.loaded.retain(|path, _| wanted.contains(path));
        let mut missing = Vec::new();
        for path in wanted {
            // 先占住，加载期间再来一次也不会重复取。
            self.loaded.entry(path).or_insert_with_key(|path| {
                missing.push(path.clone());
                None
            });
        }
        missing
    }
}

impl AppState {
    /// 在后台把 `wanted` 的图标取来，`icons` 指明放进哪一份。
    pub(super) fn load_icons(
        &mut self,
        icons: fn(&mut Self) -> &mut Icons,
        wanted: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        let missing = icons(self).keep_only(wanted);
        if missing.is_empty() {
            return;
        }
        let (ops, points) = (icons(self).ops.clone(), icons(self).points);
        let loading = cx.background_executor().spawn(async move {
            missing
                .into_iter()
                .map(|path| {
                    let icon = ops.icon(&path, points).map(Arc::new);
                    (path, icon)
                })
                .collect::<Vec<_>>()
        });
        cx.spawn(async move |this, cx| {
            let loaded = loading.await;
            this.update(cx, |this, cx| {
                for (path, icon) in loaded {
                    // 加载期间可能已经用不着了。
                    if let Some(slot) = icons(this).loaded.get_mut(&path) {
                        *slot = icon;
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
