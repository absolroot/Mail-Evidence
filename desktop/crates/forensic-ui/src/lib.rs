use gpui_kit::{
    component::{Theme, ThemeMode},
    *,
};
pub mod caption;
pub mod document;
pub mod motion;
pub mod readout;
pub mod shell_icons;

pub const DEFAULT_DARK: bool = true;

// Keep GPUI Base selection, Component inputs, popovers and our tables on one theme.
pub fn apply(dark: bool, w: &mut Window, cx: &mut App) {
    Theme::change(
        if dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        },
        Some(w),
        cx,
    );
    Theme::update(cx, |theme| {
        let tone = |night, day| Hsla::from(rgb(if dark { night } else { day }));
        let mut tokens = theme.semantic_tokens();
        let c = &mut tokens.colors;
        c.background = tone(0x1c1d1f, 0xf2f4f7);
        c.surface = tone(0x252628, 0xffffff);
        c.foreground = tone(0xf2f3f5, 0x191c20);
        c.surface_foreground = c.foreground;
        c.muted_foreground = tone(0xb4b8bf, 0x525c69);
        c.secondary = tone(0x303235, 0xf6f7f9);
        c.secondary_foreground = c.foreground;
        c.border = tone(0x3e4044, 0xdce0e5);
        c.muted = tone(0x1e2022, 0xf4f6f9);
        c.input = tone(0x484b50, 0xcbd1d9);
        c.primary = tone(0x75cbff, 0x005fae);
        c.primary_foreground = tone(0x082c40, 0xffffff);
        c.accent = tone(0x393c40, 0xe8edf3);
        c.accent_foreground = c.foreground;
        c.ring = c.primary;
        c.selection = c.primary.opacity(if dark { 0.34 } else { 0.22 });
        theme.apply_semantic_tokens(&tokens);
        let colors = &mut theme.colors;
        colors.list_active = tone(0x293f50, 0xe0effd);
        colors.table_active = colors.list_active;
        colors.list = colors.popover;
        colors.table = colors.popover;
        colors.table_head = colors.secondary;
        colors.list_hover = colors.accent;
        colors.table_hover = colors.accent;
        colors.link = colors.primary;
        colors.caret = colors.primary;
        colors.warning = tone(0xffc279, 0x894600);
        colors.primary_hover = tone(0x93d8ff, 0x004f96);
        let style = &mut std::sync::Arc::make_mut(&mut theme.highlight_theme).style;
        style.editor_background = Some(colors.muted);
        style.editor_gutter_background = Some(colors.muted);
        style.editor_line_number = Some(colors.muted_foreground);
        style.editor_active_line_number = Some(colors.primary);
        style.editor_active_line = Some(colors.secondary);
        theme.font_family = "Segoe UI Variable Text".into();
        theme.mono_font_family = "Cascadia Mono".into();
        theme.radius = px(5.);
        theme.radius_lg = px(8.);
    });
}
pub const SPACE_XS: f32 = 4.;
pub const SPACE_SM: f32 = 8.;
pub const SPACE_MD: f32 = 12.;
pub const SPACE_LG: f32 = 16.;
pub const BODY: f32 = 13.;
pub const CAPTION: f32 = 12.;
pub const SUBTITLE: f32 = 15.;
pub const TITLE: f32 = 20.;
pub const TAB_HEIGHT: f32 = 35.;
pub const WORKSPACE_HEIGHT: f32 = 46.;
pub const STATUS_HEIGHT: f32 = 28.;
pub const TOOLBAR_HEIGHT: f32 = 54.;
pub const TABLE_HEADER: f32 = 30.;
pub const ROW_NORMAL: f32 = 29.;
pub const ROW_DENSE: f32 = 23.;
pub const LIST_SPLIT: f32 = 1050.;
pub const SIDEBAR: f32 = 178.;
pub const FIELD_HEIGHT: f32 = 31.;
pub const FIELD_LABEL: f32 = 114.;
pub const FIELD_GAP: f32 = 8.;
pub const COMMAND_HEIGHT: f32 = 30.;
pub const PANEL_INSET: f32 = 16.;
#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: u32,
    pub paper: u32,
    pub raised: u32,
    pub rule: u32,
    pub ink: u32,
    pub muted: u32,
    pub accent: u32,
    pub sel: u32,
    pub tint: u32,
    pub orange: u32,
    pub band: u32,
    pub on: u32,
    pub hover: u32,
    pub hover_primary: u32,
}
pub fn row() -> Div {
    div().flex().flex_row().items_center().min_w_0()
}
pub fn col() -> Div {
    div().flex().flex_col().min_h_0().min_w_0()
}
pub fn spacer() -> Div {
    div().flex_1().min_w_0()
}
pub fn label(text: impl Into<String>, size: f32, color: u32) -> Div {
    div()
        .text_size(px(size))
        .line_height(px(size + 6.))
        .text_color(rgb(color))
        .whitespace_nowrap()
        .text_ellipsis()
        .overflow_hidden()
        .child(text.into())
}
pub fn bold(text: impl Into<String>, size: f32, color: u32) -> Div {
    label(text, size, color).font_weight(FontWeight::SEMIBOLD)
}
pub fn mono(text: impl Into<String>, size: f32, color: u32) -> Div {
    label(text, size, color).font_family("Cascadia Mono")
}
pub fn icon(name: &str, color: u32) -> Svg {
    svg()
        .path(format!("icons/{name}.svg"))
        .size(px(16.))
        .flex_shrink_0()
        .text_color(rgb(color))
}
impl Palette {
    pub fn current(cx: &App) -> Self {
        let theme = Theme::global(cx);
        let c = theme.color_tokens();
        let solid = |color: Hsla| {
            let v = color.to_rgb();
            let byte = |n: f32| (n * 255.).round() as u32;
            byte(v.r) << 16 | byte(v.g) << 8 | byte(v.b)
        };
        let selected = c.surface.blend(theme.list_active);
        Self {
            bg: solid(c.background),
            paper: solid(c.surface),
            raised: solid(c.secondary),
            rule: solid(c.border),
            ink: solid(c.foreground),
            muted: solid(c.muted_foreground),
            accent: solid(c.primary),
            sel: solid(selected),
            tint: solid(c.muted),
            orange: solid(theme.warning),
            band: solid(c.surface.blend(c.primary.opacity(0.07))),
            on: solid(c.primary_foreground),
            hover: solid(c.surface.blend(c.accent)),
            hover_primary: solid(theme.primary_hover),
        }
    }
    pub fn rule(self) -> Div {
        div().h(px(1.)).flex_shrink_0().w_full().bg(rgb(self.rule))
    }
    pub fn panel(self) -> Div {
        col()
            .bg(rgb(self.paper))
            .border_1()
            .border_color(rgb(self.rule))
            .rounded(px(8.))
            .overflow_hidden()
    }
    /// A table embedded in the prose column extends to the panel edges.
    pub fn detail_table(self) -> Div {
        col().mx(px(-PANEL_INSET)).flex_shrink_0()
    }
    pub fn detail_header(self) -> Div {
        self.strip().px(px(PANEL_INSET))
    }
    pub fn detail_row(self, selected: bool) -> Div {
        self.entry(selected)
            .pl(px(PANEL_INSET - 3.))
            .pr(px(PANEL_INSET))
    }
    pub fn strip(self) -> Div {
        row()
            .h(px(TABLE_HEADER))
            .px(px(12.))
            .gap(px(10.))
            .bg(rgb(self.raised))
            .flex_shrink_0()
    }
    pub fn notice(self, glyph: &str, title: &str, body: &str) -> Div {
        row()
            .p(px(SPACE_LG))
            .gap(px(SPACE_MD))
            .flex_shrink_0()
            .items_start()
            .child(icon(glyph, self.muted).mt(px(2.)))
            .child(
                col()
                    .flex_1()
                    .gap(px(SPACE_XS))
                    .child(bold(title, 14., self.ink))
                    .children((!body.is_empty()).then(|| {
                        div()
                            .text_size(px(BODY))
                            .text_color(rgb(self.muted))
                            .line_height(px(20.))
                            .child(body.to_owned())
                    })),
            )
    }
    pub fn validation(self, reason: &str) -> Div {
        row()
            .items_start()
            .flex_shrink_0()
            .gap(px(SPACE_SM))
            .py(px(SPACE_XS))
            .child(icon("triangle-alert", self.orange).mt(px(1.)))
            .child(
                div()
                    .flex_1()
                    .text_size(px(CAPTION))
                    .line_height(px(18.))
                    .text_color(rgb(self.orange))
                    .child(reason.to_owned()),
            )
    }
    pub fn entry(self, selected: bool) -> Div {
        row()
            .w_full()
            .flex_shrink_0()
            .pl(px(9.))
            .pr(px(12.))
            .gap(px(10.))
            .border_l(px(3.))
            .border_color(rgb(if selected { self.accent } else { self.paper }))
            .bg(rgb(if selected { self.sel } else { self.paper }))
            .hover(move |s| s.bg(rgb(if selected { self.sel } else { self.raised })))
    }
}
