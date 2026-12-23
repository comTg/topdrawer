use std::path::Path;

use anyhow::{Context as _, anyhow};
use gpui::{Image, ImageFormat};
use objc2::{AnyThread, rc::Retained};
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSWorkspace};
use objc2_foundation::{
    NSDictionary, NSError, NSFileManager, NSPoint, NSRect, NSSize, NSString, NSURL,
};

use crate::platform::FileOps;

/// 图标在界面上的边长是 18pt，按 2 倍屏取。
const ICON_PIXELS: f64 = 36.;

pub struct MacFileOps;

impl FileOps for MacFileOps {
    fn copy(&self, from: &Path, to: &Path) -> anyhow::Result<()> {
        let (from, to) = (url(from)?, url(to)?);
        // 同一个 APFS 卷上是写时复制，再大的文件也是瞬间完成。
        NSFileManager::defaultManager()
            .copyItemAtURL_toURL_error(&from, &to)
            .map_err(describe)
    }

    fn trash(&self, path: &Path) -> anyhow::Result<()> {
        let path = url(path)?;
        NSFileManager::defaultManager()
            .trashItemAtURL_resultingItemURL_error(&path, None)
            .map_err(describe)
    }

    fn icon(&self, path: &Path) -> Option<Image> {
        let icon = NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(path.to_str()?));
        let mut rect = NSRect::new(NSPoint::new(0., 0.), NSSize::new(ICON_PIXELS, ICON_PIXELS));
        // SAFETY: `rect` 在调用期间有效；没有传 hints，不存在类型不符。
        let picture = unsafe { icon.CGImageForProposedRect_context_hints(&mut rect, None, None) }?;
        let bitmap = NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), &picture);
        // SAFETY: 属性字典是空的，不存在类型不符。
        let png = unsafe {
            bitmap.representationUsingType_properties(
                NSBitmapImageFileType::PNG,
                &NSDictionary::new(),
            )
        }?;
        Some(Image::from_bytes(ImageFormat::Png, png.to_vec()))
    }
}

fn url(path: &Path) -> anyhow::Result<Retained<NSURL>> {
    let path = path.to_str().context("路径不是 UTF-8")?;
    Ok(NSURL::fileURLWithPath(&NSString::from_str(path)))
}

fn describe(error: Retained<NSError>) -> anyhow::Error {
    anyhow!("{}", error.localizedDescription())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_are_small_pngs() {
        let dir = tempfile::tempdir().unwrap();
        let icon = MacFileOps.icon(dir.path()).expect("文件夹应该有图标");
        let picture = image::load_from_memory(&icon.bytes).unwrap();
        assert!((32..=128).contains(&picture.width()), "{}", picture.width());
    }
}
