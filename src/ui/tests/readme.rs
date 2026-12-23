//! README 的配图，中英文界面各一套，存到 `docs/images/`。界面改了就重新生成：
//! `cargo test readme_images -- --ignored`
//!
//! 界面是真的，桌面和里面的内容是演示用的。文件图标跟着本机的默认程序走，
//! 所以只用系统自带图标的类型。

use std::io::{BufWriter, Cursor};

use gpui::{
    Context, ImageFormat, MouseMoveEvent, PlatformInput, Render, Rgba, Window, WindowHandle, div,
    img, linear_color_stop, linear_gradient, prelude::*, relative, rgb, rgba,
};
use image::{RgbaImage, imageops};
use jiff::ZonedDateTime;

use super::*;
use crate::text::{Language, set_language, tr};

/// 正好一行放四个文件。
const COLUMN: f32 = 450.;
const MENU_BAR: f32 = 24.;
/// 面板下面露出来的桌面。
const DESKTOP: f32 = 56.;
/// 特写不要最下面这一条，那里有面板的圆角。
const CORNER: f32 = 14.;
/// 截图是 2 倍屏的像素。
const SCALE: f32 = 2.;
/// 动图两帧之间隔多久，毫秒。
const FRAME: u16 = 30;

/// 一块桌面，面板从菜单栏下面垂下来。
struct Desktop {
    panel: Entity<PanelView>,
    dark: bool,
    /// 面板露出来多少，1 是完全展开。
    shown: f32,
    pointer: Option<Point<Pixels>>,
    /// 指针旁边的箭头，表示正在向下滚。值是箭头往下挪了多少。
    scrolling: Option<f32>,
}

impl Render for Desktop {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let (top, bottom, bar, text): (_, _, _, Rgba) = if self.dark {
            (
                rgb(0x1f3a68),
                rgb(0x54306b),
                rgba(0x00000059),
                rgb(0xffffff),
            )
        } else {
            (
                rgb(0x7db6f5),
                rgb(0xf3c6d3),
                rgba(0xffffff80),
                rgb(0x1f1f1f),
            )
        };
        let menu_bar = div()
            .h(px(MENU_BAR))
            .px_4()
            .flex()
            .items_center()
            .justify_end()
            .gap_3()
            .bg(bar)
            .text_color(text)
            .text_size(px(13.))
            .child(img(Arc::new(status_icon(self.dark))).size(px(18.)))
            .child("10:42");
        // 和真的一样：窗口不动，里面的内容滑进来；停稳了才有阴影。
        let panel = div()
            .relative()
            .h(px(PANEL_HEIGHT))
            .rounded_b(px(12.))
            .map(|window| {
                if self.shown < 1. {
                    window.overflow_hidden()
                } else {
                    window.shadow_2xl()
                }
            })
            .child(
                div()
                    .absolute()
                    .top(relative(self.shown - 1.))
                    .size_full()
                    .child(self.panel.clone()),
            );
        let pointer = self.pointer.map(|at| {
            div()
                .absolute()
                .left(at.x - px(1.))
                .top(at.y - px(1.))
                .child(img(svg(POINTER)).size(px(22.)))
        });
        let arrows = self.pointer.zip(self.scrolling).map(|(at, moved)| {
            let color = if self.dark { "white" } else { "#1f1f1f" };
            div()
                .absolute()
                .left(at.x + px(18.))
                .top(px(1. + moved))
                .child(img(svg(&ARROWS.replace("COLOR", color))).size(px(16.)))
        });
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(linear_gradient(
                160.,
                linear_color_stop(top, 0.),
                linear_color_stop(bottom, 1.),
            ))
            .child(menu_bar)
            .child(panel)
            .children(arrows)
            .children(pointer)
    }
}

const POINTER: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="44" height="44" viewBox="0 0 22 22"><path d="M1 1v15.5l3.7-3.5 2.4 5.8 2.7-1.1-2.4-5.7h5.1z" fill="#000" stroke="#fff" stroke-width="1.2" stroke-linejoin="round"/></svg>"##;
const ARROWS: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 24 24" fill="none" stroke="COLOR" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="m7 6 5 5 5-5M7 13l5 5 5-5"/></svg>"##;

fn svg(source: &str) -> Arc<Image> {
    Arc::new(Image::from_bytes(
        ImageFormat::Svg,
        source.as_bytes().to_vec(),
    ))
}

/// 菜单栏图标是黑色的模板，深色菜单栏上系统会把它变白。
fn status_icon(dark: bool) -> Image {
    let bytes = include_bytes!("../../../assets/status-icon.png");
    let mut icon = image::load_from_memory(bytes).unwrap().to_rgba8();
    if dark {
        for pixel in icon.pixels_mut() {
            pixel.0[..3].fill(255);
        }
    }
    png(&icon)
}

fn png(picture: &RgbaImage) -> Image {
    let mut bytes = Cursor::new(Vec::new());
    picture
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    Image::from_bytes(ImageFormat::Png, bytes.into_inner())
}

/// 演示用的照片：日落和两道山。
fn landscape() -> Image {
    let (width, height) = (1200, 800);
    let mix = |a: [f32; 3], b: [f32; 3], t: f32| [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t);
    png(&RgbaImage::from_fn(width, height, |x, y| {
        let (x, y) = (x as f32 / width as f32, y as f32 / height as f32);
        let far = 0.62 + 0.07 * (x * 7.).sin() + 0.03 * (x * 17.).sin();
        let near = 0.8 + 0.08 * (x * 5. + 2.).sin();
        let sun = ((x - 0.68) * 1.5).hypot(y - 0.42) < 0.11;
        let [r, g, b] = if y > near {
            [38., 52., 84.]
        } else if y > far {
            [92., 88., 138.]
        } else if sun {
            [255., 240., 200.]
        } else {
            mix([84., 120., 200.], [255., 176., 128.], y / 0.62)
        };
        image::Rgba([r as u8, g as u8, b as u8, 255])
    }))
}

/// `days` 天前的几点几分。写死时刻，什么时候生成都一样。
fn at(days: i64, hour: i8, minute: i8) -> Option<i64> {
    let today = ZonedDateTime::now().with().hour(hour).minute(minute);
    Some(today.build().unwrap().timestamp().as_second() - days * 24 * 60 * 60)
}

fn fill(dir: &Path, executor: &BackgroundExecutor) {
    let store = Store::open(dir, executor).unwrap();
    let text = |app: &str, copied_at, text: &'static str| ClipEntry {
        app: Some(app.into()),
        copied_at,
        ..ClipEntry::text(text)
    };
    let picture = store.blobs().add(&landscape()).unwrap();
    const TERMINAL: &str = "/System/Applications/Utilities/Terminal.app";
    store.save_history(&[
        ClipEntry {
            pinned: true,
            ..text(TERMINAL, at(3, 9, 0), "ssh deploy@staging.example.com")
        },
        text(
            // `/Applications/Safari.app` 是个链接，图标会带上替身的箭头。
            "/System/Cryptexes/App/System/Applications/Safari.app",
            at(0, 10, 42),
            "https://docs.rs/gpui/0.3.0/gpui",
        ),
        text(
            "/System/Applications/Mail.app",
            at(0, 10, 38),
            "Rehearsal is Thursday at 3 pm, please come 30 minutes early and bring the spare adapter and the clicker",
        ),
        ClipEntry {
            app: Some("/System/Applications/Preview.app".into()),
            copied_at: at(0, 10, 15),
            ..ClipEntry::image(picture)
        },
        text(
            TERMINAL,
            at(0, 9, 51),
            "cargo clippy --all-targets -- -D warnings",
        ),
        text(
            "/System/Applications/Utilities/Digital Color Meter.app",
            at(0, 9, 30),
            "#0A64D8",
        ),
        text(
            "/System/Applications/Notes.app",
            at(0, 9, 12),
            "Ship on Friday, celebrate on Saturday",
        ),
    ]);
    store.save_session(&Session {
        note: Some("notes/5.md".into()),
        ..Default::default()
    });
    store.flush();
    for (name, text) in [
        ("1", "Packing list\n"),
        ("2", "Coffee recipes\n"),
        ("3", "# Moving day\n"),
        ("4", "Reading list\n"),
        (
            "5",
            "Launch plan\n\n- Update website screenshots\n- Translate the release notes\n- Rehearsal on Thursday\n- Back up the demo video",
        ),
    ] {
        fs::write(dir.join(format!("notes/{name}.md")), text).unwrap();
    }
    // 后写的排在前面。
    let files = dir.join("files");
    for name in [
        "Guide.epub",
        "Floor plan.heic",
        "Interview.m4a",
        "Fonts.zip",
        "Guest list.txt",
        "Opening.mov",
        "Speech.rtf",
    ] {
        fs::write(files.join(name), "").unwrap();
    }
    fs::create_dir(files.join("Launch assets")).unwrap();
}

/// 四个角变透明，深浅两种网页上都不突兀。
fn round_corners(picture: &mut RgbaImage, scale: f32) {
    let radius = 10. * scale;
    let (width, height) = (picture.width() as f32, picture.height() as f32);
    for (x, y, pixel) in picture.enumerate_pixels_mut() {
        let outside = |at: f32, size: f32| (radius - at).max(at - (size - radius)).max(0.);
        let distance = outside(x as f32 + 0.5, width).hypot(outside(y as f32 + 0.5, height));
        let inside = (radius + 0.5 - distance).clamp(0., 1.);
        pixel.0[3] = (inside * 255.) as u8;
    }
}

/// 打开一块桌面，面板已经展开，焦点在 `focused` 栏。
fn open_desktop(
    dir: &Path,
    dark: bool,
    focused: PaneKind,
    cx: &mut HeadlessAppContext,
) -> (Entity<AppState>, WindowHandle<Desktop>) {
    let executor = cx.background_executor().clone();
    fill(dir, &executor);
    let state = load_state(dir, &executor, cx);
    show_panel(&state, cx);
    cx.update_entity(&state, |state, _| {
        state.panes.focus(focused);
        // 刚读完目录，换成写死的选中项。
        if focused == PaneKind::Files {
            state.panes.files.select(1);
            state.panes.files.toggle(2);
        }
    });
    cx.update(|cx| crate::ui::init(&state, cx));
    let height = MENU_BAR + PANEL_HEIGHT + DESKTOP;
    let shown = state.clone();
    let window = cx
        .open_window(size(px(3. * COLUMN), px(height)), |window, cx| {
            let panel = cx.new(|cx| PanelView::new(shown, Instant::now(), window, cx));
            cx.new(|_| Desktop {
                panel,
                dark,
                shown: 1.,
                pointer: None,
                scrolling: None,
            })
        })
        .unwrap();
    // 窗口刚打开时会按系统外观设一次主题，等它设完再换。
    cx.run_until_parked();
    cx.update(|cx| {
        window.update(cx, |desktop, _, cx| {
            let appearance = if dark {
                WindowAppearance::Dark
            } else {
                WindowAppearance::Light
            };
            let panel = desktop.panel.clone();
            panel.update(cx, |panel, cx| panel.set_appearance(appearance, cx));
        })
    })
    .unwrap();
    // 第一次截图触发图片加载和排版，之后才知道鼠标下面是哪一行。
    shoot(window, cx);
    (state, window)
}

fn shoot(window: WindowHandle<Desktop>, cx: &mut HeadlessAppContext) -> RgbaImage {
    cx.run_until_parked();
    cx.capture_screenshot(window.into()).unwrap()
}

fn move_mouse(position: Point<Pixels>, window: WindowHandle<Desktop>, cx: &mut HeadlessAppContext) {
    cx.update_window(window.into(), |_, window, cx| {
        let moved = MouseMoveEvent {
            position,
            pressed_button: None,
            modifiers: Default::default(),
        };
        window.dispatch_event(PlatformInput::MouseMove(moved), cx);
    })
    .unwrap();
}

/// `column` 栏第 `index` 行的中间，前面都是文字行。
fn row(column: PaneKind, index: f32) -> Point<Pixels> {
    let x = COLUMN * (column as usize as f32) + 70.;
    point(px(x), px(MENU_BAR + 34. + 8. + 28. * (index + 0.5)))
}

fn output(name: &str, dark: bool) -> BufWriter<fs::File> {
    let dir = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/docs/images")).join(tr("zh", "en"));
    fs::create_dir_all(&dir).unwrap();
    let theme = if dark { "dark" } else { "light" };
    BufWriter::new(fs::File::create(dir.join(format!("{name}-{theme}.png"))).unwrap())
}

/// 每张图一个测试，并行跑。
macro_rules! images {
    ($($name:ident: $language:ident, $draw:expr;)*) => {$(
        #[test]
        #[ignore = "生成 README 的配图"]
        fn $name() {
            set_language(Language::$language);
            $draw;
        }
    )*};
}

images! {
    readme_images_closeups_zh: Chinese, draw_closeups();
    readme_images_closeups_en: English, draw_closeups();
    readme_images_opening_zh_light: Chinese, film_opening(false);
    readme_images_opening_zh_dark: Chinese, film_opening(true);
    readme_images_opening_en_light: English, film_opening(false);
    readme_images_opening_en_dark: English, film_opening(true);
}

/// 三栏的特写。
fn draw_closeups() {
    use PaneKind::{Clipboard, Files, Notes};
    for (name, focused, mouse) in [
        ("clipboard", Clipboard, Some(row(Clipboard, 2.))),
        ("files", Files, None),
        ("notes", Notes, Some(row(Notes, 2.))),
    ] {
        for dark in [false, true] {
            let mut cx = headless();
            let dir = tempfile::tempdir().unwrap();
            let (_state, window) = open_desktop(dir.path(), dark, focused, &mut cx);
            if let Some(position) = mouse {
                move_mouse(position, window, &mut cx);
            }
            let pixels = |points: f32| (points * SCALE) as u32;
            // 左边那条是栏之间的分隔线，不要。
            let left = COLUMN * (focused as usize as f32) + 1.;
            let mut picture = imageops::crop_imm(
                &shoot(window, &mut cx),
                pixels(left),
                pixels(MENU_BAR),
                pixels(COLUMN - 1.),
                pixels(PANEL_HEIGHT - CORNER),
            )
            .to_image();
            round_corners(&mut picture, SCALE);
            save_frames(output(name, dark), &[(picture, 0)]);
        }
    }
}

/// 看看历史，点一条，面板收起；回到菜单栏向下滚，面板又拉出来。首尾相接。
///
/// 点的是最新的那条：复制它，历史的顺序不变，才能接得上。
fn film_opening(dark: bool) {
    let mut cx = headless();
    let dir = tempfile::tempdir().unwrap();
    let (state, window) = open_desktop(dir.path(), dark, PaneKind::Clipboard, &mut cx);
    cx.update_entity(&state, |state, _| state.panes.clipboard.select(1));
    let menu_bar = point(px(560.), px(10.));
    let mut film = Film {
        cx,
        window,
        pointer: menu_bar,
        frames: Vec::new(),
    };
    // 第一帧是展开的，动图放不了的地方看到的也是它。
    film.change(|desktop| desktop.pointer = Some(menu_bar));
    film.hold(900);
    film.move_to(row(PaneKind::Clipboard, 2.) + point(px(120.), px(0.)), 16);
    film.hold(700);
    film.move_to(row(PaneKind::Clipboard, 1.) + point(px(60.), px(4.)), 6);
    film.hold(450);
    film.slide(false);
    film.hold(300);
    film.move_to(menu_bar, 12);
    film.hold(200);
    for step in 0..12 {
        film.change(|desktop| desktop.scrolling = Some((step % 6) as f32));
        film.hold(FRAME + 10);
    }
    film.slide(true);
    film.change(|desktop| desktop.scrolling = None);
    film.hold(FRAME);
    save_frames(output("opening", dark), &film.frames);
}

struct Film {
    cx: HeadlessAppContext,
    window: WindowHandle<Desktop>,
    pointer: Point<Pixels>,
    /// 画面，和它停留的毫秒数。
    frames: Vec<(RgbaImage, u16)>,
}

impl Film {
    fn change(&mut self, change: impl FnOnce(&mut Desktop)) {
        self.cx
            .update(|cx| {
                self.window.update(cx, |desktop, _, cx| {
                    change(desktop);
                    cx.notify();
                })
            })
            .unwrap();
    }

    fn hold(&mut self, millis: u16) {
        let mut picture = halve(&shoot(self.window, &mut self.cx));
        round_corners(&mut picture, SCALE / 2.);
        match self.frames.last_mut() {
            Some((last, held)) if *last == picture => *held += millis,
            _ => self.frames.push((picture, millis)),
        }
    }

    fn move_to(&mut self, target: Point<Pixels>, frames: u16) {
        let from = self.pointer;
        for frame in 1..=frames {
            let t = f32::from(frame) / f32::from(frames);
            let eased = t * t * (3. - 2. * t);
            self.pointer = from + (target - from) * eased;
            let pointer = self.pointer;
            self.change(|desktop| desktop.pointer = Some(pointer));
            move_mouse(pointer, self.window, &mut self.cx);
            self.hold(FRAME);
        }
    }

    /// 时长和缓动都照 `app::panel` 里的。
    fn slide(&mut self, open: bool) {
        let frames = SLIDE.as_millis() as u16 / FRAME;
        for frame in 1..=frames {
            let eased = 1. - (1. - f32::from(frame) / f32::from(frames)).powi(3);
            self.change(|desktop| desktop.shown = if open { eased } else { 1. - eased });
            self.hold(FRAME);
        }
    }
}

/// 存成 PNG；不止一帧就是会动的 PNG，循环播放。每帧只存和上一帧不同的地方。
fn save_frames(file: BufWriter<fs::File>, frames: &[(RgbaImage, u16)]) {
    let (width, height) = frames[0].0.dimensions();
    let mut encoder = png::Encoder::new(file, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::High);
    encoder.set_filter(png::Filter::Adaptive);
    let animated = frames.len() > 1;
    if animated {
        encoder.set_animated(frames.len() as u32, 0).unwrap();
        encoder.set_blend_op(png::BlendOp::Over).unwrap();
    }
    let mut writer = encoder.write_header().unwrap();
    let mut last: Option<&RgbaImage> = None;
    for (frame, millis) in frames {
        let picture = match last {
            None => frame.clone(),
            Some(last) => {
                let (x, y, changes) = changes(last, frame);
                writer.set_frame_position(0, 0).unwrap();
                writer
                    .set_frame_dimension(changes.width(), changes.height())
                    .unwrap();
                writer.set_frame_position(x, y).unwrap();
                changes
            }
        };
        if animated {
            writer.set_frame_delay(*millis, 1000).unwrap();
        }
        writer.write_image_data(&picture).unwrap();
        last = Some(frame);
    }
    writer.finish().unwrap();
}

/// 缩小一半：网页上显示不到原尺寸，文件小得多。
///
/// 不用 `imageops::resize`：它的泛型代码在测试里不优化，慢好几倍。
fn halve(picture: &RgbaImage) -> RgbaImage {
    let stride = picture.width() as usize * 4;
    let mut small = Vec::with_capacity(picture.len() / 4);
    for rows in picture.chunks_exact(stride * 2) {
        let (above, below) = rows.split_at(stride);
        let (above, below) = (above.as_chunks::<8>().0, below.as_chunks::<8>().0);
        for (above, below) in above.iter().zip(below) {
            for channel in 0..4 {
                let sum = [
                    above[channel],
                    above[channel + 4],
                    below[channel],
                    below[channel + 4],
                ]
                .iter()
                .fold(0, |sum, value| sum + u16::from(*value));
                small.push((sum / 4) as u8);
            }
        }
    }
    RgbaImage::from_raw(picture.width() / 2, picture.height() / 2, small).unwrap()
}

/// 变了的那一块和它的位置，里面没变的像素是透明的，叠上去就是新的一帧。
///
/// 圆角边上半透明的像素不管：叠上去颜色不对，而且只差一点阴影，看不出来。
fn changes(last: &RgbaImage, frame: &RgbaImage) -> (u32, u32, RgbaImage) {
    let (mut left, mut top, mut right, mut bottom) = (u32::MAX, u32::MAX, 0, 0);
    let mut changed = RgbaImage::new(frame.width(), frame.height());
    for ((x, y, new), old) in frame.enumerate_pixels().zip(last.pixels()) {
        if new != old && new.0[3] == 255 {
            changed.put_pixel(x, y, *new);
            (left, top) = (left.min(x), top.min(y));
            (right, bottom) = (right.max(x + 1), bottom.max(y + 1));
        }
    }
    if right == 0 {
        return (0, 0, RgbaImage::new(1, 1));
    }
    let area = imageops::crop_imm(&changed, left, top, right - left, bottom - top).to_image();
    (left, top, area)
}
