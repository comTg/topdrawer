//! 文件暂存：读目录、拖入、移到废纸篓。

use std::{collections::HashMap, path::PathBuf, sync::Arc};

use gpui::{Context, Image, SharedString};

use super::{AppState, PaneKind};
use crate::{
    platform::FileOps,
    store::{Shelf, ShelfFile},
};

pub struct Files {
    ops: Arc<dyn FileOps>,
    /// 取图标要几毫秒，取过的留着。取不到的记 `None`，不反复试。
    icons: HashMap<PathBuf, Option<Arc<Image>>>,
    copying: usize,
    error: Option<SharedString>,
}

impl Files {
    pub fn new(ops: Arc<dyn FileOps>) -> Self {
        Self {
            ops,
            icons: HashMap::new(),
            copying: 0,
            error: None,
        }
    }

    pub fn icon(&self, file: &ShelfFile) -> Option<Arc<Image>> {
        self.icons.get(&file.path).cloned().flatten()
    }

    /// 列表顶上要告诉用户的事：没做成，或者还没做完。
    pub fn notice(&self) -> Option<SharedString> {
        let copying = (self.copying > 0).then(|| "正在复制…".into());
        self.error.clone().or(copying)
    }
}

impl AppState {
    fn shelf(&self) -> &Shelf {
        self.store.shelf()
    }

    pub fn refresh_files(&mut self, cx: &mut Context<Self>) {
        self.panes.files.set_items(self.shelf().list());
        self.load_icons(cx);
        cx.notify();
    }

    fn load_icons(&mut self, cx: &mut Context<Self>) {
        let files = self.panes.files.items();
        let icons = &mut self.files.icons;
        icons.retain(|path, _| files.iter().any(|file| file.path == *path));
        let missing: Vec<_> = files
            .iter()
            .map(|file| file.path.clone())
            .filter(|path| !icons.contains_key(path))
            .collect();
        if missing.is_empty() {
            return;
        }
        // 先占住，加载期间再刷新就不会重复取。
        icons.extend(missing.iter().map(|path| (path.clone(), None)));
        let ops = self.files.ops.clone();
        let loading = cx.background_executor().spawn(async move {
            missing
                .into_iter()
                .map(|path| {
                    let icon = ops.icon(&path).map(Arc::new);
                    (path, icon)
                })
                .collect::<Vec<_>>()
        });
        cx.spawn(async move |this, cx| {
            let loaded = loading.await;
            this.update(cx, |this, cx| {
                for (path, icon) in loaded {
                    // 加载期间文件可能已经移走了。
                    if let Some(slot) = this.files.icons.get_mut(&path) {
                        *slot = icon;
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 复制进暂存区，完成后选中。
    pub fn import_files(&mut self, sources: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.files.error = None;
        self.files.copying += 1;
        self.update_panes(cx, |panes| panes.focus(PaneKind::Files));

        let shelf = self.shelf().clone();
        let ops = self.files.ops.clone();
        let copying = cx.background_executor().spawn(async move {
            let import = |source: &PathBuf| shelf.import(source, &*ops);
            sources
                .into_iter()
                .map(|source| (import(&source), source))
                .collect::<Vec<_>>()
        });
        cx.spawn(async move |this, cx| {
            let results = copying.await;
            this.update(cx, |this, cx| {
                this.files.copying -= 1;
                let mut added = Vec::new();
                for (result, source) in results {
                    match result {
                        Ok(target) => added.extend(target),
                        Err(error) => this.report("没有复制进来", &source, &error),
                    }
                }
                this.refresh_files(cx);
                this.panes
                    .files
                    .select_where(|file| added.contains(&file.path));
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn trash_selected_files(&mut self, cx: &mut Context<Self>) {
        self.files.error = None;
        for file in self.panes.files.remove_selected() {
            if let Err(error) = self.files.ops.trash(&file.path) {
                self.report("没有移到废纸篓", &file.path, &error);
            }
        }
        // 没移走的会重新出现在列表里。
        self.refresh_files(cx);
    }

    fn report(&mut self, what: &str, path: &std::path::Path, error: &anyhow::Error) {
        log::error!("{} {what}：{error:#}", path.display());
        let name = path.file_name().unwrap_or(path.as_os_str());
        self.files.error = Some(format!("“{}”{what}：{error}", name.display()).into());
    }

    pub(super) fn open_selected_files(&self, cx: &mut Context<Self>) {
        for file in self.panes.files.selected_items() {
            cx.open_with_system(&file.path);
        }
    }

    pub fn reveal_selected_file(&self, cx: &mut Context<Self>) {
        if let Some(file) = self.panes.files.selected_items().next() {
            cx.reveal_path(&file.path);
        }
    }
}
