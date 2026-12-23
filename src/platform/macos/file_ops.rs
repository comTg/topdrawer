use std::path::Path;

use anyhow::{Context as _, anyhow};
use gpui::{Image, ImageFormat};
use objc2::{AnyThread, rc::Retained};
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSWorkspace};
use objc2_foundation::{
    NSDictionary, NSError, NSFileManager, NSPoint, NSRect, NSSize, NSString, NSURL,
};

use crate::{platform::FileOps, text::tr};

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

    fn icon(&self, path: &Path, points: f32) -> Option<Image> {
        // 不存在的路径，系统会给一个白纸图标。
        if !path.exists() {
            return None;
        }
        // 按 2 倍屏取。
        let pixels = f64::from(points * 2.);
        let icon = NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(path.to_str()?));
        let mut rect = NSRect::new(NSPoint::new(0., 0.), NSSize::new(pixels, pixels));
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
    let path = path
        .to_str()
        .context(tr("路径不是 UTF-8", "the path isn't UTF-8"))?;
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
        for points in [16., 44.] {
            let icon = MacFileOps.icon(dir.path(), points).unwrap();
            let picture = image::load_from_memory(&icon.bytes).unwrap();
            let pixels = points as u32 * 2;
            assert!(
                (pixels..=pixels * 3).contains(&picture.width()),
                "{points}pt 取到 {} 像素",
                picture.width()
            );
        }
    }

    #[test]
    fn missing_files_have_no_icon() {
        assert!(MacFileOps.icon(Path::new("/不存在.app"), 16.).is_none());
    }
}
