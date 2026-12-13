use super::*;
use forensic_locale::tr;
use gpui_kit::component::scroll::ScrollableElement;
use widgets::*;
mod batch;
pub(super) use batch::{Batch, BatchAction};
mod comparison;
mod conversation;
mod folders;
mod hex;
mod html;
mod observations;
mod reports;
pub(super) use reports::Guide;
mod discovery;
mod evidence;
mod intake;
mod journal;
mod log_panel;
mod mail;
mod snapshot;

impl Desktop {
    fn status_note(&self) -> bool {
        [
            tr("복사했습니다.", "Copied."),
            tr("저장했습니다.", "Saved."),
            tr(
                "폴더에서 찾은 파일을 확인하세요.",
                "Review the files found in this folder.",
            ),
        ]
        .contains(&self.message.as_str())
    }
}

impl Render for Desktop {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = self.workspace(w, cx);
        let p = Palette::current(cx);
        col()
            .size_full()
            .bg(rgb(p.bg))
            .font_family("Segoe UI Variable Text")
            .child(forensic_ui::caption::render(
                self.product.title(),
                p.0,
                w,
                cx,
            ))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_hidden()
                    .child(content),
            )
    }
}
impl Desktop {
    fn workspace(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        if self.settings {
            self.sync_sources(w, cx);
        }
        let mut p = Palette::current(cx);
        p.1 = self.motion.frame(w, cx.reduce_motion());
        let width = f32::from(w.viewport_size().width);
        if self.index_before.is_some() {
            return self.index_options(p, cx);
        }
        if let Some(tool) = &self.logs {
            return self.log_panel(tool, p, width, cx);
        }
        if self.detached {
            return self.evidence_workspace(p, width, cx);
        }
        if let Some(batch) = &self.batch {
            return self.render_batch(batch, p, cx);
        }
        if let Some(finder) = &self.finder {
            return self.render_finder(finder, p, width, cx);
        }
        if let Some(case) = &self.pending {
            return self.render_review(case, p, width, cx);
        }
        if let Some(guide) = &self.guide {
            return guide.render(self, p, width, cx);
        }
        let mail = self.product == Product::Mail;
        let report = self.case.as_ref().and_then(|c| c.view.report.as_ref());
        let mut tabs = row().h(px(WORKSPACE_HEIGHT)).flex_shrink_0().px(px(12.));
        let q = self
            .case
            .as_ref()
            .map(|c| c.view.query.clone())
            .unwrap_or_default();
        if let Some(parent) = self.case.as_ref().and_then(|c| c.view.parent.as_ref()) {
            let in_comparison = self.view().comparison.is_some();
            let back = if report.is_some() {
                if self.positions.last().is_some_and(|r| r.settings) {
                    tr("설정으로 돌아가기", "Back to settings")
                } else {
                    tr("조사 화면으로 돌아가기", "Back to case")
                }
            } else if parent.report.is_some() {
                tr("원본 정보로 돌아가기", "Back to source details")
            } else if q.exact.is_some() {
                if parent.tab == Tab::Body && parent.html.is_some() {
                    tr("HTML 본문으로 돌아가기", "Back to HTML")
                } else {
                    tr("조사 단서로 돌아가기", "Back to indicators")
                }
            } else if mail {
                tr("대화로 돌아가기", "Back to thread")
            } else if parent.history.is_some() {
                tr("파일 이력으로 돌아가기", "Back to history")
            } else {
                tr("검색 결과로 돌아가기", "Back to results")
            };
            tabs = tabs
                .child(p.button("arrow-left", back, false, Cmd::Run(Op::Parent), cx))
                .child(p.tab(
                    if report.is_some() {
                        tr("원본 정보", "Source details")
                    } else if parent.report.is_some() {
                        tr("판독 문제의 메일", "Affected messages")
                    } else if q.exact.is_some() {
                        tr("단서 검색 결과", "Indicator matches")
                    } else if mail {
                        tr("관련 메일", "Related mail")
                    } else if in_comparison {
                        tr("변경 전후 비교", "Compare changes")
                    } else {
                        tr("주변 기록", "Nearby")
                    },
                    !self.settings,
                    Cmd::Resume,
                    cx,
                ));
        } else if self
            .case
            .as_ref()
            .is_some_and(|case| case.view.mft.is_some())
        {
            tabs = tabs.child(p.tab(
                tr("MFT 항목", "MFT entries"),
                !self.settings,
                Cmd::Resume,
                cx,
            ));
        } else {
            let mail_tabs = [
                tr("전체 메일", "All mail"),
                tr("이상 징후", "Findings"),
                tr("북마크", "Bookmarks"),
            ];
            let ntfs_tabs = [
                tr("전체 기록", "All records"),
                tr("파일 이력", "File history"),
            ];
            let tab_labels = if mail {
                mail_tabs.as_slice()
            } else {
                ntfs_tabs.as_slice()
            };
            for (n, t) in tab_labels.iter().enumerate() {
                let on = if mail {
                    if q.bookmarks {
                        n == 2
                    } else {
                        n == usize::from(q.anomalies)
                    }
                } else {
                    (n == 1)
                        == (q.files || self.case.as_ref().is_some_and(|c| c.view.history.is_some()))
                };
                let mut next = q.clone();
                next.start = 0;
                if mail {
                    next.anomalies = n == 1;
                    next.bookmarks = n == 2;
                } else {
                    next.files = n == 1
                }
                let cmd = if self.case.is_none()
                    || on && (self.settings || self.view().history.is_none())
                {
                    Cmd::Resume
                } else if !mail && n == 0 && self.view().history.is_some() && !q.files {
                    Cmd::Run(Op::Back)
                } else {
                    Cmd::Run(Op::Query(next))
                };
                if self.case.is_some() {
                    tabs = tabs.child(p.tab(t, !self.settings && on, cmd, cx))
                }
            }
        }
        tabs = tabs.child(spacer());
        if !mail && !self.settings && report.is_none() && self.view().comparison.is_none() {
            tabs = tabs.child(p.check(
                tr("전체 경로 표시", "Full paths"),
                self.full_paths,
                Cmd::Paths,
                cx,
            ));
        }
        tabs = tabs
            .gap(px(6.))
            .child(p.settings_button(self.settings, self.case.is_some(), cx))
            .child(p.button(
                "ellipsis",
                "",
                self.menu.is_some(),
                if self.menu.is_some() {
                    Cmd::Dismiss
                } else {
                    Cmd::Menu(0)
                },
                cx,
            ));
        let content = if self.settings {
            self.intake(
                p,
                width,
                f32::from(w.viewport_size().height) - forensic_ui::caption::height(w),
                cx,
            )
        } else if let Some(report) = report {
            self.source_report(report, p, width, cx)
        } else if mail {
            self.mail(p, width, cx)
        } else if self.view().mft.is_some() {
            self.snapshot(p, width, cx)
        } else if let Some(pair) = &self.view().comparison {
            self.comparison(pair, p, width, cx)
        } else {
            self.journal(p, width, cx)
        };
        let mut status = row()
            .px(px(16.))
            .gap(px(10.))
            .h(px(STATUS_HEIGHT))
            .flex_shrink_0()
            .child(icon("lock", p.muted))
            .child(label(tr("읽기 전용", "Read only"), 12., p.muted));
        if let Some(c) = &self.case {
            status = status.child(label(
                forensic_locale::ui_format!(
                    "{}원본 {}개    /    {}{}건",
                    "{}Sources {}    /    {}{}",
                    if self.settings && self.changed_sources {
                        tr("이전 조사 · ", "Previous case · ")
                    } else {
                        ""
                    },
                    c.info.sources.len(),
                    if c.info.sources.len() == 1 && c.info.sources[0].format.contains("$MFT") {
                        tr("기본 항목 ", "Base entries ")
                    } else {
                        ""
                    },
                    c.info.total
                ),
                12.,
                p.muted,
            ));
            if c.info.issues > 0 {
                status = status.child(label(
                    forensic_locale::ui_format!(
                        "판독 주의 {}건",
                        "Read issues ({})",
                        c.info.issues
                    ),
                    12.,
                    p.orange,
                ));
            }
        }
        if self.saving {
            status = status.child(label(tr("저장 중…", "Saving…"), 13., p.accent));
        } else if self.busy.is_some() && !self.settings {
            status = status
                .child(label(tr("처리 중…", "Processing…"), 13., p.accent))
                .child(p.link(tr("취소", "Cancel"), Cmd::Cancel, cx));
        } else {
            let color = if self.status_note() {
                p.muted
            } else {
                p.orange
            };
            if self.invalid.is_none()
                && !self.message.is_empty()
                && (!self.settings || color == p.muted)
            {
                let tip = self.message.clone();
                status = status.child(
                    row()
                        .flex_1()
                        .gap(px(6.))
                        .opacity(0.7 + 0.3 * p.1.value(Cue::Feedback))
                        .child(icon(
                            if color == p.orange {
                                "triangle-alert"
                            } else {
                                "circle-check"
                            },
                            if color == p.orange {
                                p.orange
                            } else {
                                p.accent
                            },
                        ))
                        .child(label(&self.message, 12., color))
                        .id("status-tip")
                        .tooltip(move |w, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(tip.clone())
                                .max_w(px(560.))
                                .build(w, cx)
                        }),
                );
            }
        }
        if self
            .case
            .as_ref()
            .is_some_and(|c| c.view.parent.as_ref().is_none_or(|v| v.report.is_none()))
            && report.is_none()
            && self.busy.is_none()
        {
            status = status.child(
                p.link(
                    tr("원본 정보", "Source details"),
                    Cmd::Run(Op::Report(self.report_index(), 0)),
                    cx,
                )
                .h(px(22.))
                .flex_shrink_0(),
            );
        }
        status = status
            .child(spacer())
            .child(label("UTC", 12., p.muted).flex_shrink_0());
        let mut root = col()
            .relative()
            .size_full()
            .bg(rgb(p.bg))
            .text_color(rgb(p.ink))
            .font_family("Segoe UI Variable Text")
            .text_size(px(13.))
            .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, w, cx| {
                if let Some(which) = s.resizing {
                    if e.pressed_button != Some(MouseButton::Left) {
                        s.resizing = None;
                        return;
                    }
                    let width = f32::from(w.viewport_size().width);
                    let x = f32::from(e.position.x);
                    s.splits[which] = Some(if which == 2 {
                        x - 12. - s.mailbox_width(width)
                    } else {
                        width - 12. - x
                    });
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|s, _, _, _| s.resizing = None),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|s, _, _, _| s.resizing = None),
            )
            .track_focus(&self.focus)
            .on_action(|_: &base::input::Copy, w, cx| {
                let selected = base::TextSelection::selected_text(w, cx);
                if selected.is_empty() {
                    cx.propagate();
                } else {
                    readout::copy(selected, cx);
                    cx.stop_propagation();
                }
            })
            .on_key_down(cx.listener(Self::key))
            .child(tabs)
            .child(col().flex_1().mx(px(12.)).mt(px(4.)).child(content))
            .child(status);
        if let Some(menu) = &self.menu {
            root = root
                .child(click(
                    div().absolute().inset_0().occlude(),
                    "dismiss",
                    Cmd::Dismiss,
                    cx,
                ))
                .child(self.menu_popup(p, menu, cx));
        }
        if let Some(draft) = &self.draft {
            root = root.child(draft.dialog(
                p,
                f32::from(w.viewport_size().height) - forensic_ui::caption::height(w) < 490.,
                cx,
            ));
        }
        root
    }
}
impl Desktop {
    fn splitter(&self, p: Palette, which: usize, cx: &Context<Self>) -> Stateful<Div> {
        div()
            .w(px(5.))
            .h_full()
            .flex_shrink_0()
            .cursor_col_resize()
            .id(("split", which))
            .hover(move |s| s.bg(rgb(p.accent)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                    if e.click_count == 2 {
                        s.splits[which] = None;
                        cx.notify();
                    } else {
                        s.resizing = Some(which);
                    }
                }),
            )
    }
    fn pager(&self, p: Palette, cx: &Context<Self>) -> Div {
        let v = self.view();
        let q = &v.query;
        let mut d = row()
            .h(px(TAB_HEIGHT))
            .flex_shrink_0()
            .border_t_1()
            .border_color(rgb(p.rule))
            .px(px(12.))
            .gap(px(10.))
            .child(label(
                forensic_locale::ui_format!(
                    "{}–{} / {}건",
                    "{}–{} / {}",
                    if v.len() == 0 { 0 } else { q.start + 1 },
                    q.start + v.len(),
                    v.count()
                ),
                12.,
                p.muted,
            ))
            .child(spacer());
        let mut next = q.clone();
        next.start = 0;
        next.limit = match q.limit {
            200 => 50,
            50 => 100,
            _ => 200,
        };
        d = d.child(p.link(
            &forensic_locale::ui_format!("페이지당 {}건", "{} per page", q.limit),
            Cmd::Run(Op::Query(next)),
            cx,
        ));
        for (prev, name) in [(true, "chevron-left"), (false, "chevron-right")] {
            let mut next = q.clone();
            if prev && q.start > 0 || !prev && q.start + q.limit < v.count() {
                next.start = if prev {
                    q.start.saturating_sub(q.limit)
                } else {
                    q.start + q.limit
                };
                d = d.child(p.button(name, "", false, Cmd::Run(Op::Query(next)), cx));
            } else {
                d = d.child(
                    row()
                        .size(px(COMMAND_HEIGHT))
                        .justify_center()
                        .child(icon(name, p.muted).opacity(0.4)),
                );
            }
        }
        d
    }
}
