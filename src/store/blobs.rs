//! 剪贴板图片：原图用来写回剪贴板，缩略图用来显示。

use std::{collections::HashSet, fs, io::Cursor, path::PathBuf};

use anyhow::Context as _;
use gpui::{Image, ImageFormat};

use super::saver::write_atomically;
use crate::app::ClipEntry;

/// 缩略图的像素上限。界面上高 48pt，按 2 倍屏算。
const THUMB_WIDTH: u32 = 640;
const THUMB_HEIGHT: u32 = 96;

const FORMATS: [(ImageFormat, &str); 6] = [
    (ImageFormat::Png, "png"),
    (ImageFormat::Jpeg, "jpg"),
    (ImageFormat::Webp, "webp"),
    (ImageFormat::Gif, "gif"),
    (ImageFormat::Bmp, "bmp"),
    (ImageFormat::Tiff, "tiff"),
];

#[derive(Clone)]
pub struct Blobs {
    dir: PathBuf,
}

impl Blobs {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// 存一张图，返回文件名。同一张图的文件名相同。大图要几百毫秒，别在界面线程上调。
    pub fn add(&self, image: &Image) -> anyhow::Result<String> {
        let (_, extension) = FORMATS
            .iter()
            .find(|(format, _)| *format == image.format)
            .with_context(|| format!("不支持的图片格式 {:?}", image.format))?;
        let file = format!("{:016x}.{extension}", image.id());
        if self.contains(&file) {
            return Ok(file);
        }

        let picture = image::load_from_memory(&image.bytes).context("图片解码失败")?;
        let thumbnail = if picture.width() > THUMB_WIDTH || picture.height() > THUMB_HEIGHT {
            picture.thumbnail(THUMB_WIDTH, THUMB_HEIGHT)
        } else {
            picture
        };
        let mut png = Cursor::new(Vec::new());
        thumbnail
            .to_rgba8()
            .write_to(&mut png, image::ImageFormat::Png)?;
        write_atomically(&self.thumbnail(&file), png.get_ref())?;
        write_atomically(&self.dir.join(&file), &image.bytes)?;
        Ok(file)
    }

    pub fn load(&self, file: &str) -> anyhow::Result<Image> {
        let (format, _) = FORMATS
            .iter()
            .find(|(_, extension)| file.ends_with(extension))
            .context("认不出图片格式")?;
        let bytes = fs::read(self.dir.join(file))?;
        Ok(Image::from_bytes(*format, bytes))
    }

    pub fn thumbnail(&self, file: &str) -> PathBuf {
        self.dir.join("thumbs").join(format!("{file}.png"))
    }

    pub fn contains(&self, file: &str) -> bool {
        self.dir.join(file).is_file() && self.thumbnail(file).is_file()
    }

    pub fn remove(&self, file: &str) {
        for path in [self.dir.join(file), self.thumbnail(file)] {
            if let Err(error) = fs::remove_file(&path) {
                log::warn!("删不掉 {}：{error}", path.display());
            }
        }
    }

    /// 清掉历史里已经没有的图片，比如上次崩溃留下的。
    pub fn retain(&self, entries: &[ClipEntry]) {
        let used: HashSet<&str> = entries.iter().filter_map(ClipEntry::image_file).collect();
        let Ok(files) = fs::read_dir(&self.dir) else {
            return;
        };
        for file in files.flatten() {
            let name = file.file_name();
            let Some(name) = name.to_str() else { continue };
            if file.path().is_file() && !used.contains(name) {
                self.remove(name);
            }
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn png(width: u32, height: u32) -> Image {
        let mut bytes = Cursor::new(Vec::new());
        image::RgbaImage::from_fn(width, height, |x, y| {
            image::Rgba([(x % 256) as u8, (y % 256) as u8, 160, 255])
        })
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
        Image::from_bytes(ImageFormat::Png, bytes.into_inner())
    }

    fn blobs() -> (tempfile::TempDir, Blobs) {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("thumbs")).unwrap();
        let blobs = Blobs::new(dir.path().to_path_buf());
        (dir, blobs)
    }

    #[test]
    fn keeps_the_original_and_a_small_thumbnail() {
        let (_dir, blobs) = blobs();
        let picture = png(1600, 900);
        let file = blobs.add(&picture).unwrap();
        assert_eq!(blobs.load(&file).unwrap(), picture);
        let thumbnail = image::open(blobs.thumbnail(&file)).unwrap();
        assert_eq!((thumbnail.width(), thumbnail.height()), (171, 96));
        assert_eq!(blobs.add(&picture).unwrap(), file);
    }

    #[test]
    fn small_pictures_are_not_enlarged() {
        let (_dir, blobs) = blobs();
        let file = blobs.add(&png(16, 16)).unwrap();
        let thumbnail = image::open(blobs.thumbnail(&file)).unwrap();
        assert_eq!(thumbnail.width(), 16);
    }

    #[test]
    fn retain_removes_only_unused_pictures() {
        let (_dir, blobs) = blobs();
        let kept = blobs.add(&png(10, 10)).unwrap();
        let unused = blobs.add(&png(20, 20)).unwrap();
        blobs.retain(&[ClipEntry::Image { file: kept.clone() }]);
        assert!(blobs.contains(&kept));
        assert!(!blobs.contains(&unused));
        assert!(!blobs.thumbnail(&unused).exists());
    }

    #[test]
    fn broken_pictures_leave_nothing_behind() {
        let (dir, blobs) = blobs();
        let broken = Image::from_bytes(ImageFormat::Png, vec![1, 2, 3]);
        assert!(blobs.add(&broken).is_err());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
