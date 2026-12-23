use gpui::{App, Rgba, WindowAppearance, rgb};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub background: Rgba,
    /// 有焦点的那一栏。
    pub focused_background: Rgba,
    pub divider: Rgba,
    pub text: Rgba,
    pub selection: Rgba,
    pub selection_text: Rgba,
    /// 没有焦点的栏里，选中项的底色。
    pub inactive_selection: Rgba,
    /// 出错或正在进行的提示。
    pub notice: Rgba,
}

impl Theme {
    /// 组件库的控件（笔记输入框、设置里的开关）颜色取自它自己的主题，一起换。
    pub fn apply(appearance: WindowAppearance, cx: &mut App) -> Self {
        gpui_component::Theme::change(appearance, None, cx);
        Self::for_appearance(appearance)
    }

    fn for_appearance(appearance: WindowAppearance) -> Self {
        match appearance {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Self {
                background: rgb(0x1e1e1e),
                focused_background: rgb(0x272727),
                divider: rgb(0x3a3a3a),
                text: rgb(0xe6e6e6),
                selection: rgb(0x0a5bd0),
                selection_text: rgb(0xffffff),
                inactive_selection: rgb(0x3d3d3d),
                notice: rgb(0xe0a030),
            },
            WindowAppearance::Light | WindowAppearance::VibrantLight => Self {
                background: rgb(0xf0f0f0),
                focused_background: rgb(0xffffff),
                divider: rgb(0xd2d2d2),
                text: rgb(0x1f1f1f),
                selection: rgb(0x0a64d8),
                selection_text: rgb(0xffffff),
                inactive_selection: rgb(0xdadada),
                notice: rgb(0x9a5b00),
            },
        }
    }
}
