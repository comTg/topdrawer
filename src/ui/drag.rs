//! 从文件栏往外拖。

use std::{path::PathBuf, rc::Rc, sync::Arc};

use gpui::{
    App, Context, Entity, ExternalDragPayload, FileDragPaths, Image, Pixels, Point, Render,
    SharedString, Window, div, img, prelude::*, px,
};

use super::theme::Theme;
use crate::app::AppState;

const ICON_SIZE: f32 = 18.;

/// 被拖的文件，每个路径带上是不是文件夹。
#[derive(Clone)]
pub struct DraggedFiles {
    pub paths: Rc<[(PathBuf, bool)]>,
    pub label: SharedString,
    pub icon: Option<Arc<Image>>,
}

impl DraggedFiles {
    /// 指针离开面板时交给系统，由系统画图标、和别的应用交接。
    pub fn payload(&self) -> ExternalDragPayload {
        ExternalDragPayload::Files(FileDragPaths::new(self.paths.iter().cloned()))
    }
}

/// 跟着指针走的预览。
///
/// GPUI 没有「拖拽结束」的通知，但拖拽期间它一直拿着这个视图，松手、取消、
/// 交给别的应用后都会释放，所以用释放当作结束的信号。
pub struct DragPreview {
    files: DraggedFiles,
    offset: Point<Pixels>,
    theme: Theme,
}

impl DragPreview {
    pub fn start(
        files: &DraggedFiles,
        offset: Point<Pixels>,
        theme: Theme,
        state: &Entity<AppState>,
        cx: &mut App,
    ) -> Entity<Self> {
        state.update(cx, |state, _| state.drag_started());
        let state = state.clone();
        cx.new(|cx| {
            cx.on_release(move |_, cx| state.update(cx, AppState::drag_ended))
                .detach();
            Self {
                files: files.clone(),
                offset,
                theme,
            }
        })
    }
}

impl Render for DragPreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .pl(self.offset.x + px(12.))
            .pt(self.offset.y + px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .bg(self.theme.selection)
                    .text_color(self.theme.selection_text)
                    .text_size(px(13.))
                    .children(
                        self.files
                            .icon
                            .clone()
                            .map(|icon| img(icon).size(px(ICON_SIZE))),
                    )
                    .child(self.files.label.clone()),
            )
    }
}
