use gpui::{App, Rgba, WindowAppearance, rgb};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub background: Rgba,
    /// 标题栏。
    pub header: Rgba,
    pub divider: Rgba,
    pub text: Rgba,
    /// 次要的：没有焦点的标题、按钮、时间。
    pub dim: Rgba,
    /// 鼠标移上去的条目。
    pub hover: Rgba,
    pub selection: Rgba,
    pub selection_text: Rgba,
    /// 没有焦点的栏里，选中项的底色。
    pub inactive_selection: Rgba,
    /// 出错或正在进行的提示。
    pub notice: Rgba,
    /// 分段按钮的底，和其中选中的那一段。
    segmented: Rgba,
    segment: Rgba,
    /// 关着的开关。
    switch_off: Rgba,
}

impl Theme {
    /// 组件库的控件（笔记输入框、标题栏按钮、设置里的开关）颜色取自它自己的主题，一起换。
    pub fn apply(appearance: WindowAppearance, cx: &mut App) -> Self {
        let this = Self::for_appearance(appearance);
        gpui_component::Theme::change(appearance, None, cx);
        // 它的深色主题里，选中的一段和开关的圆钮比底色还黑，看着像凹下去的洞。
        gpui_component::Theme::update(cx, |theme| {
            theme.colors.tab_bar_segmented = this.segmented.into();
            theme.colors.background = this.segment.into();
            theme.colors.switch = this.switch_off.into();
            theme.colors.switch_thumb = rgb(0xffffff).into();
        });
        this
    }

    fn for_appearance(appearance: WindowAppearance) -> Self {
        match appearance {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Self {
                background: rgb(0x1e1e1e),
                header: rgb(0x282828),
                divider: rgb(0x3a3a3a),
                text: rgb(0xe6e6e6),
                dim: rgb(0x969696),
                hover: rgb(0x2c2c2c),
                selection: rgb(0x0a5bd0),
                selection_text: rgb(0xffffff),
                inactive_selection: rgb(0x3d3d3d),
                notice: rgb(0xe0a030),
                segmented: rgb(0x333333),
                segment: rgb(0x5a5a5a),
                switch_off: rgb(0x4a4a4a),
            },
            WindowAppearance::Light | WindowAppearance::VibrantLight => Self {
                background: rgb(0xf0f0f0),
                header: rgb(0xf9f9f9),
                divider: rgb(0xd2d2d2),
                text: rgb(0x1f1f1f),
                dim: rgb(0x6e6e6e),
                hover: rgb(0xe5e5e5),
                selection: rgb(0x0a64d8),
                selection_text: rgb(0xffffff),
                inactive_selection: rgb(0xdadada),
                notice: rgb(0x9a5b00),
                segmented: rgb(0xe2e2e2),
                segment: rgb(0xffffff),
                switch_off: rgb(0xcfcfcf),
            },
        }
    }
}
