use super::{Palette, bold, row, shell_icons};
use forensic_locale::tr;
use gpui_kit::{
    component::{ActiveTheme, GlobalState, Icon, IconName, Sizable, TitleBar},
    prelude::FluentBuilder,
    *,
};

pub const HEIGHT: f32 = 48.;
pub const COMPACT_HEIGHT: f32 = 36.;
pub const BUTTON_WIDTH: f32 = 46.;
pub fn height(window: &Window) -> f32 {
    if f32::from(window.viewport_size().height) < 620. {
        COMPACT_HEIGHT
    } else {
        HEIGHT
    }
}
pub fn options() -> WindowOptions {
    TitleBar::window_options()
}
pub fn render(title: &'static str, p: Palette, window: &Window, cx: &App) -> Div {
    let h = height(window);
    let theme = cx.theme();
    let normal = (
        theme.secondary_hover,
        theme.secondary_active,
        theme.secondary_foreground,
    );
    let danger = (
        rgb(0xc42b1c).into(),
        rgb(0xa4261c).into(),
        rgb(0xffffff).into(),
    );
    let button = |id: &'static str,
                  label: &'static str,
                  area: WindowControlArea,
                  glyph: IconName,
                  (hover, pressed, ink): (Hsla, Hsla, Hsla)| {
        // The 24-unit GPUI minimize path is centered at y=11.2, the other glyphs at y=12.
        let minimize = matches!(glyph, IconName::WindowMinimize);
        row()
            .id(id)
            .role(Role::Button)
            .aria_label(label)
            .w(px(BUTTON_WIDTH))
            .h_full()
            .flex_shrink_0()
            .justify_center()
            .text_color(rgb(p.ink))
            .hover(move |s| s.bg(hover).text_color(ink))
            .active(move |s| s.bg(pressed).text_color(ink))
            .window_control_area(area)
            .child(
                Icon::new(glyph)
                    .small()
                    .when(minimize, |icon| icon.relative().top(px(0.5))),
            )
    };
    let zoomed = window.is_maximized();
    let glyph = if zoomed {
        IconName::WindowRestore
    } else {
        IconName::WindowMaximize
    };
    let logo = shell_icons::app_mark((window.scale_factor() * 24.).round() as i32);
    #[cfg(feature = "capture")]
    debug_assert!(logo.is_some());
    // Only the caption owns native hit regions. The toolbar, menus and dialogs below stay client controls.
    div()
        .flex()
        .flex_row()
        .h(px(h))
        .w_full()
        .flex_shrink_0()
        .border_b_1()
        .border_color(rgb(p.rule))
        .bg(rgb(p.bg))
        .on_mouse_down(MouseButton::Left, |_, _, cx| {
            GlobalState::suppress_text_selection(cx)
        })
        .child(
            row()
                .h_full()
                .flex_1()
                .min_w_0()
                .pl(px(16.))
                .gap(px(10.))
                .window_control_area(WindowControlArea::Drag)
                .children(logo.map(|logo| img(logo).size(px(24.)).object_fit(ObjectFit::Contain)))
                .child(bold(title, 14., p.ink)),
        )
        .child(button(
            "caption-min",
            tr("최소화", "Minimize"),
            WindowControlArea::Min,
            IconName::WindowMinimize,
            normal,
        ))
        .child(button(
            "caption-max",
            if zoomed {
                tr("이전 크기로 복원", "Restore")
            } else {
                tr("최대화", "Maximize")
            },
            WindowControlArea::Max,
            glyph,
            normal,
        ))
        .child(button(
            "caption-close",
            tr("창 닫기", "Close window"),
            WindowControlArea::Close,
            IconName::WindowClose,
            danger,
        ))
}
