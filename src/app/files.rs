//! 文件暂存：读目录、拖入、移到废纸篓。

use std::{path::PathBuf, sync::Arc};

use gpui::{Context, Image, SharedString};

use super::{AppState, PaneKind, icons::Icons};
use crate::{
    platform::FileOps,
    store::{Shelf, ShelfFile},
    text::tr,
};

/// 文件图标在界面上的边长。
pub const FILE_ICON: f32 = 44.;

pub struct Files {
    ops: Arc<dyn FileOps>,
    icons: Icons,
    copying: usize,
    error: Option<SharedString>,
}

impl Files {
    pub fn new(ops: Arc<dyn FileOps>) -> Self {
        Self {
            icons: Icons::new(ops.clone(), FILE_ICON),
            ops,
            copying: 0,
            error: None,
        }
    }

    pub(super) fn ops(&self) -> &dyn FileOps {
        &*self.ops
    }

    pub fn icon(&self, file: &ShelfFile) -> Option<Arc<Image>> {
        self.icons.get(&file.path)
    }

    /// 栏底部要告诉用户的事：没做成，或者还没做完。
    pub fn notice(&self) -> Option<SharedString> {
        let copying = (self.copying > 0).then(|| tr("正在复制…", "Copying…").into());
        self.error.clone().or(copying)
    }
}

impl AppState {
    fn shelf(&self) -> &Shelf {
        self.store.shelf()
    }

    pub fn refresh_files(&mut self, cx: &mut Context<Self>) {
        let files = self.shelf().list();
        let paths = files.iter().map(|file| file.path.clone()).collect();
        self.panes.files.set_items(files);
        self.load_icons(|this| &mut this.files.icons, paths, cx);
        cx.notify();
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
                        Err(error) => {
                            let what = tr("没有复制进来", " wasn't copied");
                            this.report(what, &source, &error);
                        }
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
                let what = tr("没有移到废纸篓", " wasn't moved to the Trash");
                self.report(what, &file.path, &error);
            }
        }
        // 没移走的会重新出现在列表里。
        self.refresh_files(cx);
    }

    fn report(&mut self, what: &str, path: &std::path::Path, error: &anyhow::Error) {
        log::error!("{} {what}：{error:#}", path.display());
        let name = path.file_name().unwrap_or(path.as_os_str());
        self.files.error =
            Some(format!("“{}”{what}{}{error}", name.display(), tr("：", ": ")).into());
    }

    pub(super) fn open_selected_files(&self, cx: &mut Context<Self>) {
        for file in self.panes.files.selected_items() {
            cx.open_with_system(&file.path);
        }
    }

    pub fn open_shelf(&self, cx: &mut Context<Self>) {
        cx.open_with_system(self.shelf().dir());
    }

    pub fn reveal_selected_file(&self, cx: &mut Context<Self>) {
        if let Some(file) = self.panes.files.selected_items().next() {
            cx.reveal_path(&file.path);
        }
    }
}
