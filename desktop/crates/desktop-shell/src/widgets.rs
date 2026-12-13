use super::readout::Readout;
use super::*;
use forensic_locale::tr;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Sizable, input::Input};

pub use forensic_ui::{
    COMMAND_HEIGHT, FIELD_GAP, FIELD_HEIGHT, FIELD_LABEL, LIST_SPLIT, PANEL_INSET, ROW_DENSE,
    ROW_NORMAL, SIDEBAR, STATUS_HEIGHT, TAB_HEIGHT, TOOLBAR_HEIGHT, WORKSPACE_HEIGHT, bold, col,
    icon, label, mono, row, spacer,
};
#[derive(Clone, Copy)]
pub struct Palette(pub forensic_ui::Palette, pub motion::Frame);
impl std::ops::Deref for Palette {
    type Target = forensic_ui::Palette;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
pub fn click(d: Div, id: impl Into<ElementId>, cmd: Cmd, cx: &Context<Desktop>) -> Stateful<Div> {
    #[cfg(feature = "capture")]
    let d = crate::capture::demo::target(d, &cmd);
    d.id(id)
        .cursor_pointer()
        .on_click(cx.listener(move |s, _ev, w, cx| {
            cx.stop_propagation();
            s.command(cmd.clone(), w, cx);
        }))
}
impl Palette {
    pub fn current(cx: &App) -> Self {
        Self(forensic_ui::Palette::current(cx), motion::Frame::default())
    }
    pub fn check(self, text: &'static str, checked: bool, cmd: Cmd, cx: &Context<Desktop>) -> Div {
        use gpui_kit::component::checkbox::Checkbox;
        row()
            .h(px(COMMAND_HEIGHT))
            .flex_shrink_0()
            .px(px(4.))
            .rounded(px(4.))
            .hover(move |s| s.bg(rgb(self.raised)))
            .child(
                Checkbox::new(text)
                    .checked(checked)
                    .label(text)
                    .accessibility_label(text)
                    .tab_stop(true)
                    .tab_index(0)
                    .text_size(px(13.))
                    .on_change(cx.listener(move |s, _, w, cx| s.command(cmd.clone(), w, cx))),
            )
    }
    pub fn button(
        self,
        name: &str,
        text: &str,
        primary: bool,
        cmd: Cmd,
        cx: &Context<Desktop>,
    ) -> Stateful<Div> {
        let color = if primary { self.on } else { self.ink };
        let mut b = row()
            .gap(px(6.))
            .h(px(COMMAND_HEIGHT))
            .when(text.is_empty(), |s| s.w(px(COMMAND_HEIGHT)))
            .when(!text.is_empty(), |s| s.px(px(9.)))
            .flex_shrink_0()
            .justify_center()
            .rounded(px(5.))
            .border_1()
            .border_color(rgb(if primary { self.accent } else { self.rule }))
            .bg(rgb(if primary { self.accent } else { self.raised }))
            .hover(move |s| {
                if primary {
                    s.bg(rgb(self.hover_primary))
                } else {
                    s.bg(rgb(self.hover))
                }
            });
        if !name.is_empty() {
            b = b.child(icon(name, color));
        }
        if !text.is_empty() {
            b = b.child(bold(text, 13., color));
        }
        let accessible = if !text.is_empty() {
            text
        } else {
            match name {
                "copy" => tr("복사", "Copy"),
                "external-link" => tr(
                    "새 창에서 원본 열기 (Ctrl+Shift+G)",
                    "Open source in new window (Ctrl+Shift+G)",
                ),
                "ellipsis" => tr("명령 더 보기 (F10)", "More commands (F10)"),
                "folder-open" => tr("저장 폴더 선택", "Select export folder"),
                "file" => tr("원본 파일 선택", "Select source file"),
                "list" => tr("행 간격 전환", "Toggle row spacing"),
                "x" => tr("지우기", "Clear"),
                "sliders-horizontal" => tr("필터 표시 전환", "Toggle filters"),
                "arrow-up" => tr(
                    "시각 오름차순 · 내림차순으로 정렬",
                    "Time ascending · Sort descending",
                ),
                "arrow-down" => tr(
                    "시각 내림차순 · 기본 순서로 복원",
                    "Time descending · Restore default order",
                ),
                "arrow-up-down" => tr(
                    "기본 순서 · 시각 오름차순으로 정렬",
                    "Default order · Sort by time ascending",
                ),
                "chevron-left" if matches!(cmd, Cmd::Run(Op::Jump(..))) => {
                    tr("이전 바이트 보기", "Previous byte")
                }
                "chevron-right" if matches!(cmd, Cmd::Run(Op::Jump(..))) => {
                    tr("다음 바이트 보기", "Next byte")
                }
                "chevron-left" => tr("이전 페이지", "Previous page"),
                "chevron-right" => tr("다음 페이지", "Next page"),
                _ => name,
            }
        };
        let tip = accessible.to_owned();
        click(b, format!("{name}-{text}"), cmd, cx)
            .when(text.is_empty(), move |s| {
                s.tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx))
            })
            .role(Role::Button)
            .aria_label(accessible.to_owned())
            .focusable()
            .tab_index(0)
            .focus_visible(move |s| {
                s.border_color(rgb(if primary { self.on } else { self.accent }))
            })
    }
    pub fn settings_button(
        self,
        active: bool,
        has_case: bool,
        cx: &Context<Desktop>,
    ) -> Stateful<Div> {
        let returns = active && has_case;
        let command = if returns { Cmd::Resume } else { Cmd::Settings };
        let tip = if returns {
            tr("조사 화면으로 돌아가기 (Esc)", "Back to case (Esc)")
        } else if active {
            tr("설정", "Settings")
        } else {
            tr("설정 (Ctrl+,)", "Settings (Ctrl+,)")
        };
        self.button("settings", tr("설정", "Settings"), false, command, cx)
            .aria_toggled(active.into())
            .when(active, |s| {
                s.bg(rgb(self.sel)).border_color(rgb(self.accent))
            })
            .tooltip(move |w, cx| Tooltip::new(tip).build(w, cx))
    }

    pub fn theme_selector(self, dark: bool, cx: &Context<Desktop>) -> Stateful<Div> {
        let mut group = row()
            .id("theme-options")
            .role(Role::RadioGroup)
            .aria_label(tr("테마", "Theme"))
            .h(px(COMMAND_HEIGHT))
            .flex_shrink_0()
            .gap(px(4.));
        for (night, glyph, text) in [
            (true, "moon", tr("다크", "Dark")),
            (false, "sun", tr("라이트", "Light")),
        ] {
            let selected = night == dark;
            let color = if selected { self.accent } else { self.ink };
            let option = row()
                .flex_1()
                .h_full()
                .gap(px(4.))
                .justify_center()
                .rounded(px(5.))
                .border_1()
                .border_color(rgb(if selected { self.accent } else { self.rule }))
                .bg(rgb(if selected { self.sel } else { self.raised }))
                .when(!selected, |s| s.hover(move |s| s.bg(rgb(self.hover))))
                .child(icon(glyph, color))
                .child(bold(text, 13., color));
            group = group.child(
                click(
                    option,
                    ("display-theme", usize::from(night)),
                    Cmd::Theme(night),
                    cx,
                )
                .role(Role::RadioButton)
                .aria_label(if night {
                    tr("다크 모드", "Dark mode")
                } else {
                    tr("라이트 모드", "Light mode")
                })
                .aria_toggled(selected.into())
                .on_key_down(cx.listener(move |s, e: &KeyDownEvent, w, cx| {
                    let key = &e.keystroke;
                    if key.modifiers != Modifiers::default() {
                        return;
                    }
                    match key.key.as_str() {
                        "left" | "right" => {
                            if night {
                                w.focus_next(cx);
                            } else {
                                w.focus_prev(cx);
                            }
                            s.command(Cmd::Theme(!night), w, cx);
                        }
                        "space" | "enter" => s.command(Cmd::Theme(night), w, cx),
                        _ => return,
                    }
                    cx.stop_propagation();
                }))
                .focusable()
                .tab_index(0)
                .focus_visible(move |s| s.border_color(rgb(self.ink))),
            );
        }
        group
    }

    pub fn link(self, text: &str, cmd: Cmd, cx: &Context<Desktop>) -> Stateful<Div> {
        click(
            row()
                .h(px(26.))
                .child(label(text, 13., self.accent))
                .hover(|s| s.underline()),
            text.to_owned(),
            cmd,
            cx,
        )
        .role(Role::Button)
        .aria_label(text.to_owned())
        .focusable()
        .tab_index(0)
        .focus_visible(move |s| s.bg(rgb(self.sel)))
    }
    pub fn tab(self, text: &str, active: bool, cmd: Cmd, cx: &Context<Desktop>) -> Stateful<Div> {
        let cue = if matches!(&cmd, Cmd::Run(Op::Tab(_))) {
            Cue::Detail
        } else {
            Cue::Workspace
        };
        let progress = self.1.value(cue);
        let d = col()
            .h_full()
            .justify_center()
            .items_center()
            .px(px(12.))
            .flex_shrink_0()
            .rounded(px(4.))
            .hover(move |s| s.bg(rgb(self.raised)))
            .child(row().flex_1().child(if active {
                bold(text, 13., self.ink)
            } else {
                bold(text, 13., self.muted)
            }))
            .child(
                div()
                    .h(px(3.))
                    .w(px(8. + 12. * progress))
                    .rounded(px(2.))
                    .when(active, |s| s.bg(rgb(self.accent))),
            );
        click(d, text.to_owned(), cmd, cx)
            .role(Role::Tab)
            .aria_label(text.to_owned())
            .aria_selected(active)
            .focusable()
            .tab_index(0)
            .focus_visible(move |s| s.bg(rgb(self.sel)))
    }
    pub fn field_link(
        self,
        label: &str,
        value: &str,
        cmd: Cmd,
        cx: &Context<Desktop>,
    ) -> Stateful<Div> {
        row()
            .id(format!("jump-{label}"))
            .w_full()
            .h(px(FIELD_HEIGHT))
            .flex_shrink_0()
            .gap(px(FIELD_GAP))
            .child(div().w(px(FIELD_LABEL)).flex_shrink_0().child(Readout {
                id: "key",
                text: label.to_string(),
                color: self.muted,
                accent: self.accent,
            }))
            .child(self.link(value, cmd, cx).tooltip(|w, cx| {
                Tooltip::new(tr(
                    "이 필드의 전체 바이트 선택",
                    "Select all bytes in this field",
                ))
                .build(w, cx)
            }))
    }
    pub fn table_field(self, key: &str, value: String, cx: &Context<Desktop>) -> Stateful<Div> {
        self.field(key, value, cx)
            .w_auto()
            .mx(px(-PANEL_INSET))
            .px(px(PANEL_INSET))
            .rounded_none()
    }
    pub fn field(
        self,
        key: &str,
        value: impl Into<String>,
        cx: &Context<Desktop>,
    ) -> Stateful<Div> {
        self.field_at("detail", 0, key, value, cx)
    }
    pub fn copy_value(
        self,
        group: String,
        key: &str,
        value: String,
        cx: &Context<Desktop>,
    ) -> Stateful<Div> {
        let tip = forensic_locale::ui_format!("{key} 전체 값 복사", "Copy full {key}");
        click(
            row()
                .size(px(24.))
                .flex_shrink_0()
                .justify_center()
                .rounded(px(3.))
                .opacity(0.)
                .group_hover(group.clone(), |s| s.opacity(1.))
                .hover(move |s| s.bg(rgb(self.sel)))
                .child(icon("copy", self.accent)),
            "copy-value",
            Cmd::Copy(value),
            cx,
        )
        .role(Role::Button)
        .aria_label(tip.clone())
        .focusable()
        .tab_index(0)
        .focus_visible(move |s| s.opacity(1.).bg(rgb(self.sel)))
        .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx))
    }
    pub fn field_at(
        self,
        section: &str,
        index: usize,
        key: &str,
        value: impl Into<String>,
        cx: &Context<Desktop>,
    ) -> Stateful<Div> {
        let value = value.into();
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut digest = DefaultHasher::new();
        (key, &value).hash(&mut digest);
        let id = format!("{section}:{index}:{:016x}", digest.finish());
        let group = format!("copy:{id}");
        let copy = self.copy_value(group.clone(), key, value.clone(), cx);
        row()
            .id(id)
            .group(group)
            .w_full()
            .h(px(FIELD_HEIGHT))
            .flex_shrink_0()
            .gap(px(FIELD_GAP))
            .rounded(px(3.))
            .hover(move |s| s.bg(rgb(self.raised)))
            .child(div().w(px(FIELD_LABEL)).flex_shrink_0().child(Readout {
                id: "key",
                text: key.to_owned(),
                color: self.muted,
                accent: self.accent,
            }))
            .child(spacer().child(Readout {
                id: "value",
                text: value,
                color: self.ink,
                accent: self.accent,
            }))
            .child(copy)
    }
    pub fn digest(self, i: usize, value: &str, wrap: bool, cx: &Context<Desktop>) -> Div {
        if !wrap || value.len() != 64 || !value.is_ascii() {
            return col()
                .flex_shrink_0()
                .child(self.field_at("digest", i, "SHA-256", value, cx));
        }
        let (head, tail) = value.split_at(32);
        row()
            .flex_shrink_0()
            .gap(px(FIELD_GAP))
            .child(label("SHA-256", 13., self.muted).w(px(FIELD_LABEL)))
            .child(col().flex_1().id(("digest-value", i)).children(
                [("hi", head), ("lo", tail)].into_iter().map(|(id, line)| {
                    div().h(px(21.)).child(Readout {
                        id,
                        text: line.into(),
                        color: self.ink,
                        accent: self.accent,
                    })
                }),
            ))
            .child(
                row().id(("digest-copy", i)).child(
                    self.button("copy", "", false, Cmd::Copy(value.into()), cx)
                        .aria_label(tr("SHA-256 전체 값 복사", "Copy SHA-256"))
                        .tooltip(|w, cx| {
                            Tooltip::new(tr("SHA-256 전체 값 복사", "Copy SHA-256")).build(w, cx)
                        }),
                ),
            )
    }
    pub fn no_results(self, noun: &str, reset: bool, cx: &Context<Desktop>) -> Div {
        col()
            .flex_shrink_0()
            .child(self.notice(
                "search-x",
                &forensic_locale::ui_format!("일치하는 {noun} 없습니다.", "No matching {noun}."),
                if reset {
                    tr(
                        "검색어나 적용한 조건을 확인하세요.",
                        "Check the query or filters.",
                    )
                } else {
                    ""
                },
            ))
            .when(reset, |s| {
                s.child(row().pl(px(44.)).child(self.button(
                    "x",
                    tr("검색 조건 초기화", "Reset filters"),
                    false,
                    Cmd::ResetQuery,
                    cx,
                )))
            })
    }
    pub fn search(self, input: &Entity<InputState>, cx: &Context<Desktop>) -> Div {
        let field = spacer().child(Input::new(input).small().appearance(false).bordered(false));
        #[cfg(feature = "capture")]
        let field = crate::capture::demo::target(field, &Cmd::Find);
        row()
            .flex_1()
            .min_w(px(100.))
            .max_w(px(350.))
            .h(px(32.))
            .gap(px(6.))
            .px(px(8.))
            .bg(rgb(self.tint))
            .border_1()
            .border_color(rgb(self.rule))
            .rounded(px(5.))
            .child(
                click(icon_wrap("search", self.muted), "submit", Cmd::Search, cx)
                    .role(Role::Button)
                    .aria_label(tr("검색 실행", "Search now"))
                    .tooltip(|w, cx| {
                        Tooltip::new(tr("검색 실행 (Enter)", "Search (Enter)")).build(w, cx)
                    }),
            )
            .child(field)
            .child(
                click(icon_wrap("x", self.muted), "clear", Cmd::Clear, cx)
                    .role(Role::Button)
                    .aria_label(tr("검색어 지우기", "Clear search"))
                    .tooltip(|w, cx| {
                        Tooltip::new(tr("검색어 지우기", "Clear search")).build(w, cx)
                    }),
            )
    }
}
fn icon_wrap(name: &str, color: u32) -> Div {
    row().h(px(26.)).child(icon(name, color))
}
