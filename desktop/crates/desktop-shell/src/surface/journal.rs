use super::*;
use forensic_locale::tr;
use view_logic::{Record, reference};

fn reasons() -> [(u32, &'static str); 5] {
    [
        (0x100, tr("생성", "Create")),
        (0x200, tr("삭제", "Delete")),
        (0x3000, tr("이름 변경", "Rename")),
        (7, tr("데이터", "Data")),
        (0x80000000, tr("닫기", "Close")),
    ]
}
impl Desktop {
    pub(super) fn journal(&self, p: Palette, width: f32, cx: &Context<Self>) -> Div {
        let v = self.view();
        let hist = v.history.is_some();
        let right = if hist {
            (width * 0.52).clamp(380., 690.)
        } else {
            (width * 0.34).clamp(320., 470.)
        };
        let right = self.splits[usize::from(hist)]
            .unwrap_or(right)
            .clamp(if hist { 380. } else { 320. }, (width - 438.).max(380.));
        let wide = width - right >= 678.;
        let left = if hist {
            self.activities(p, cx)
        } else {
            self.records(p, wide, cx)
        };
        let mut detail = col()
            .flex_shrink_0()
            .w(px(right))
            .border_l_1()
            .border_color(rgb(p.rule));
        if let Some(r) = v.record() {
            detail = detail.child(self.record_detail(r, p, right, cx));
        } else {
            detail = detail.child(col().p(px(20.)).child(label(
                tr("선택한 기록이 없습니다.", "No record selected."),
                14.,
                p.muted,
            )));
        }
        p.panel()
            .flex_row()
            .flex_1()
            .child(left)
            .child(self.splitter(p, usize::from(hist), cx))
            .child(detail)
    }
    fn records(&self, p: Palette, wide: bool, cx: &Context<Self>) -> Div {
        let v = self.view();
        let page = v.nt.as_ref().unwrap();
        let q = &v.query;
        let mut toggle = q.clone();
        toggle.aliases = !q.aliases;
        toggle.start = 0;
        let has_results = v.count() > 0;
        let active = q.usn.is_some() || q.reasons != 0;
        let toolbar = row()
            .gap(px(10.))
            .px(px(12.))
            .h(px(TOOLBAR_HEIGHT))
            .flex_shrink_0()
            .child(
                p.search(&self.input, cx)
                    .min_w(px(if wide { 156. } else { 140. })),
            )
            .child(criteria::button(p, q, wide, cx))
            .child(p.check(
                tr("이전 이름 포함", "Prior names"),
                q.aliases,
                Cmd::Run(Op::Query(toggle)),
                cx,
            ))
            .when(wide, |s| {
                s.child(p.button(
                    "sliders-horizontal",
                    if q.usn.is_some() || q.reasons != 0 {
                        tr("필터 적용 중", "Filters on")
                    } else {
                        tr("필터", "Filters")
                    },
                    false,
                    Cmd::Filters,
                    cx,
                ))
            })
            .when(wide, |s| s.child(spacer()))
            .when(!wide, |s| {
                s.child(p.button(
                    "sliders-horizontal",
                    "",
                    q.usn.is_some() || q.reasons != 0,
                    Cmd::Filters,
                    cx,
                ))
            })
            .when(self.compact && wide && has_results, |d| {
                d.child(p.link(tr("CSV 저장", "Save CSV"), Cmd::Save(false), cx))
            })
            .child(p.button(
                "list",
                if !wide {
                    ""
                } else if self.compact {
                    tr("기본 간격", "Normal rows")
                } else {
                    tr("좁은 간격", "Compact")
                },
                false,
                Cmd::Density,
                cx,
            ));
        let summary = row()
            .px(px(12.))
            .h(px(37.))
            .flex_shrink_0()
            .gap(px(14.))
            .child(bold(
                forensic_locale::ui_format!(
                    "{}  {}건",
                    "{}  ({})",
                    if q.files {
                        tr("파일", "File")
                    } else {
                        tr("검색 결과", "Results")
                    },
                    v.count()
                ),
                15.,
                p.ink,
            ))
            .child(spacer())
            .when(has_results, |s| {
                s.child(p.link(
                    tr("검색 결과 CSV 저장", "Export results CSV"),
                    Cmd::Save(false),
                    cx,
                ))
            });
        let nearby = q.nearby;
        let mut header = p.strip().when(nearby.is_some(), |s| {
            s.child(div().w(px(40.)).flex_shrink_0())
        });
        for (name, key, width) in [
            (
                tr("기록 시각  (UTC)", "Time  (UTC)"),
                "date",
                if wide { 155. } else { 128. },
            ),
            (
                if self.full_paths {
                    tr("기록된 경로", "Recorded path")
                } else {
                    tr("파일 이름", "File name")
                },
                "name",
                0.,
            ),
            (tr("경로 근거", "Path basis"), "", 90.),
            (tr("변경 사유", "Reason"), "", 115.),
            ("USN", "usn", 76.),
        ] {
            if key.is_empty() && !wide {
                continue;
            }
            let sort = if q.sort == format!("{key}+") {
                "  ↑"
            } else if q.sort == format!("{key}-") {
                "  ↓"
            } else {
                ""
            };
            let d = label(format!("{name}{sort}"), 12., p.muted);
            let d = if width == 0. {
                d.flex_1()
            } else {
                d.w(px(width)).flex_shrink_0()
            };
            if key.is_empty() || nearby.is_some() {
                header = header.child(if key == "usn" { d.text_right() } else { d });
            } else {
                let mut next = q.clone();
                next.order(key);
                header = header.child(click(
                    if key == "usn" { d.text_right() } else { d },
                    key,
                    Cmd::Run(Op::Query(next)),
                    cx,
                ));
            }
        }
        let mut rows = col()
            .id("rows")
            .flex_1()
            .overflow_y_scroll()
            .track_scroll(&self.list);
        if page.rows.is_empty() {
            rows = rows.child(p.no_results(
                tr("기록이", "records"),
                active || q.conditions.active() || !q.text.is_empty(),
                cx,
            ));
        }
        for (i, r) in page.rows.iter().enumerate() {
            let selected = v.selected == Some(i);
            let mut entry = p
                .entry(selected)
                .h(px(if self.compact { ROW_DENSE } else { ROW_NORMAL }))
                .when_some(nearby, |s, range| {
                    s.child(
                        bold(
                            if r.pos == range.position {
                                tr("기준", "Reference")
                            } else {
                                ""
                            },
                            12.,
                            p.accent,
                        )
                        .w(px(40.))
                        .flex_shrink_0(),
                    )
                })
                .child(
                    label(
                        if r.stamp.is_some() {
                            r.date()
                        } else {
                            tr("시각 없음", "Time unknown").to_owned()
                        },
                        12.,
                        p.muted,
                    )
                    .w(px(if wide { 155. } else { 128. }))
                    .flex_shrink_0(),
                )
                .child(
                    row()
                        .gap(px(7.))
                        .flex_1()
                        .child(record_icon(r, false))
                        .child(label(
                            if self.full_paths {
                                r.path()
                            } else {
                                r.name().into()
                            },
                            13.,
                            p.ink,
                        )),
                );
            if wide {
                entry = entry
                    .child(label(&*r.resolved.basis, 12., p.muted).w(px(90.)))
                    .child(
                        label(
                            r.reason(),
                            13.,
                            if r.reason & 0x3000 != 0 {
                                p.accent
                            } else {
                                p.ink
                            },
                        )
                        .w(px(115.)),
                    );
            }
            entry = entry.child(mono(r.usn.to_string(), 12., p.ink).w(px(76.)).text_right());
            #[cfg(feature = "capture")]
            let entry = crate::capture::demo::target(entry, &Cmd::Run(Op::Select(i)));
            rows = rows.child(
                entry
                    .id(("record", i))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, e: &ClickEvent, w, cx| {
                        let action = if selected && e.click_count() == 2 {
                            if nearby.is_some() {
                                Op::Tab(Tab::Hex)
                            } else {
                                Op::History
                            }
                        } else {
                            Op::Select(i)
                        };
                        this.command(Cmd::Run(action), w, cx);
                    })),
            );
        }
        if let Some(range) = nearby {
            let anchor = v.parent.as_ref().and_then(|prev| prev.record()).unwrap();
            let timed = anchor.stamp.is_some();
            let mut options = row()
                .gap(px(6.))
                .h(px(48.))
                .px(px(12.))
                .flex_shrink_0()
                .child(label(
                    if timed {
                        tr("앞뒤 시간", "Time range")
                    } else {
                        tr("앞뒤 기록", "Records")
                    },
                    13.,
                    p.muted,
                ));
            for n in if timed { [1, 5, 30] } else { [5, 25, 100] } {
                let text = format!(
                    "{n}{}",
                    if timed {
                        tr("초", "s")
                    } else {
                        tr("건", "rows")
                    }
                );
                options = options.child(p.button(
                    "",
                    &text,
                    n == range.radius,
                    Cmd::Run(Op::Nearby(n)),
                    cx,
                ));
            }
            options = options.child(spacer()).child(p.link(
                &forensic_locale::ui_format!("기준 USN {}로 이동", "Go to USN {}", anchor.usn),
                Cmd::Run(Op::Nearby(range.radius)),
                cx,
            ));
            let mut heading = row()
                .gap(px(10.))
                .px(px(12.))
                .h(px(34.))
                .flex_shrink_0()
                .child(bold(
                    forensic_locale::ui_format!(
                        "기록 {}건   ·   파일 {}개",
                        "Records {}   ·   Files {}",
                        page.total,
                        page.distinct_files.unwrap_or(0)
                    ),
                    14.,
                    p.ink,
                ))
                .child(spacer())
                .child(p.link(
                    tr("주변 기록 CSV 저장", "Export nearby CSV"),
                    Cmd::Save(false),
                    cx,
                ));
            if wide {
                heading = heading.child(label(
                    if timed {
                        tr("시각순", "By time")
                    } else {
                        tr("USN 순", "By USN")
                    },
                    12.,
                    p.muted,
                ));
            }
            let basis = if timed {
                forensic_locale::ui_format!(
                    "기준 {} UTC    ·    시작 포함, 종료 제외",
                    "Reference {} UTC    ·    Start inclusive, end exclusive",
                    anchor.date()
                )
            } else {
                forensic_locale::ui_format!(
                    "시각 없음    ·    같은 구간 {}에서 USN 순으로 비교",
                    "No time    ·    By USN in segment {}",
                    anchor.segment
                )
            };
            return col()
                .flex_1()
                .child(options)
                .child(label(basis, 12., p.muted).px(px(12.)).flex_shrink_0())
                .child(heading)
                .child(header)
                .child(rows.vertical_scrollbar(&self.list))
                .child(self.pager(p, cx));
        }
        col()
            .flex_1()
            .child(toolbar)
            .when(q.conditions.active(), |s| {
                s.child(criteria::applied(p, q, cx))
            })
            .when(self.filters, |s| s.child(self.filters_panel(p, wide, cx)))
            .when(active && !self.filters, |s| {
                let mut reset = q.clone();
                reset.reasons = 0;
                reset.usn = None;
                reset.start = 0;
                let mut parts = Vec::new();
                if let Some(id) = q.usn {
                    parts.push(format!("USN {id}"));
                }
                for (mask, text) in reasons() {
                    if q.reasons & mask != 0 {
                        parts.push(text.into());
                    }
                }
                s.child(
                    row()
                        .px(px(12.))
                        .gap(px(8.))
                        .pb(px(4.))
                        .flex_shrink_0()
                        .child(icon("sliders-horizontal", p.accent))
                        .child(label(parts.join(" · "), 13., p.ink).flex_1())
                        .child(p.link(
                            tr("필터 해제", "Clear filters"),
                            Cmd::Run(Op::Query(reset)),
                            cx,
                        )),
                )
            })
            .when(!self.compact || !wide, |d| d.child(summary))
            .child(header)
            .child(rows.vertical_scrollbar(&self.list))
            .child(self.pager(p, cx))
    }
    fn filters_panel(&self, p: Palette, wide: bool, cx: &Context<Self>) -> Div {
        use gpui_kit::component::{Sizable, input::Input};
        let mut flags = row().gap(px(6.)).flex_shrink_0();
        for (mask, text) in reasons() {
            let mut next = self.view().query.clone();
            next.start = 0;
            next.reasons ^= mask;
            flags = flags.child(p.button(
                "",
                text,
                next.reasons & mask == 0,
                Cmd::Run(Op::Query(next)),
                cx,
            ));
        }
        let exact = row()
            .gap(px(6.))
            .flex_shrink_0()
            .child(
                row()
                    .w(px(145.))
                    .h(px(COMMAND_HEIGHT))
                    .border_1()
                    .border_color(rgb(p.rule))
                    .bg(rgb(p.tint))
                    .rounded(px(4.))
                    .px(px(6.))
                    .child(
                        Input::new(&self.usn)
                            .small()
                            .appearance(false)
                            .bordered(false),
                    ),
            )
            .child(p.button("", tr("적용", "Apply"), false, Cmd::Usn(false), cx))
            .child(p.button("x", "", false, Cmd::Usn(true), cx));
        let mut panel = if wide { row() } else { col() };
        panel = panel.gap(px(8.)).flex_shrink_0().child(exact).child(flags);
        col()
            .px(px(12.))
            .pb(px(8.))
            .flex_shrink_0()
            .opacity(0.82 + 0.18 * p.1.value(Cue::Filter))
            .child(panel)
            .when(self.invalid == Some(Invalid::Usn), |s| {
                s.child(p.validation(&self.message))
            })
    }
    fn activities(&self, p: Palette, cx: &Context<Self>) -> Div {
        let v = self.view();
        let h = v.history.as_ref().unwrap();
        let r = &v.nt.as_ref().unwrap().rows[v.selected.unwrap()];
        let head = col()
            .p(px(16.))
            .gap(px(12.))
            .flex_shrink_0()
            .child(
                row()
                    .child(p.link(
                        if v.query.nearby.is_some() {
                            tr("←  주변 기록으로 돌아가기", "←  Back to nearby records")
                        } else {
                            tr("←  검색 결과로 돌아가기", "←  Back to results")
                        },
                        Cmd::Run(Op::Back),
                        cx,
                    ))
                    .child(spacer())
                    .child(p.button(
                        "download",
                        tr("이력 CSV 저장", "History CSV"),
                        false,
                        Cmd::Save(true),
                        cx,
                    )),
            )
            .child(
                row().gap(px(12.)).child(record_icon(r, true)).child(
                    col()
                        .gap(px(4.))
                        .child(bold(r.name(), 20., p.ink))
                        .child(mono(format!("FRN   {}", reference(&r.file)), 12., p.muted)),
                ),
            )
            .child(p.rule())
            .child(label(
                forensic_locale::ui_format!(
                    "활동 {}건    /    원본 기록 {}건",
                    "Events {}    /    Records {}",
                    h.len(),
                    h.iter().map(|a| a.sources.len()).sum::<usize>()
                ),
                14.,
                p.ink,
            ));
        let mut rows = col()
            .id("activities")
            .flex_1()
            .overflow_y_scroll()
            .track_scroll(&self.history);
        for (i, a) in h.iter().enumerate() {
            let r = &a.sources[0];
            let mut names = col().flex_1().gap(px(6.));
            for s in &a.sources {
                names = names.child(label(s.path(), 13., p.ink));
            }
            rows = rows.child(click(
                p.entry(v.active.0 == i)
                    .py(px(9.))
                    .child(label(r.date(), 12., p.muted).w(px(137.)))
                    .child(label(a.label(), 13., p.ink).w(px(100.)))
                    .child(names),
                ("activity", i),
                Cmd::Run(Op::Activity(i, 0)),
                cx,
            ));
        }
        col()
            .flex_1()
            .child(head)
            .child(
                p.strip()
                    .child(label(tr("기록 시각  (UTC)", "Time  (UTC)"), 12., p.muted).w(px(137.)))
                    .child(label(tr("활동", "Event"), 12., p.muted).w(px(100.)))
                    .child(label(tr("기록된 경로", "Recorded path"), 12., p.muted)),
            )
            .child(rows.vertical_scrollbar(&self.history))
    }
    fn record_detail(&self, r: &Record, p: Palette, width: f32, cx: &Context<Self>) -> Div {
        let v = self.view();
        let mut head = col().py(px(PANEL_INSET)).gap(px(10.)).flex_shrink_0();
        if let Some(h) = &v.history {
            let a = &h[v.active.0];
            head = head.child(
                row()
                    .px(px(PANEL_INSET))
                    .child(bold(
                        forensic_locale::ui_format!("{}의 근거", "{} evidence", a.label()),
                        18.,
                        p.ink,
                    ))
                    .child(spacer())
                    .when(a.is_rename(), |s| {
                        s.child(
                            p.link(
                                tr("변경 전후 비교", "Compare changes"),
                                Cmd::Run(Op::Compare),
                                cx,
                            )
                            .mr(px(14.)),
                        )
                    })
                    .child(
                        p.link(tr("주변 기록", "Nearby"), Cmd::Run(Op::Nearby(0)), cx)
                            .tooltip(|w, cx| {
                                gpui_kit::component::tooltip::Tooltip::new(tr(
                                    "선택한 원본의 주변 기록 (Ctrl+R)",
                                    "Nearby records (Ctrl+R)",
                                ))
                                .build(w, cx)
                            }),
                    ),
            );
            let compact = width < 480.;
            let reason = if compact { 72. } else { 86. };
            let usn = if compact && a.sources.iter().all(|s| s.usn.to_string().len() <= 7) {
                52.
            } else {
                64.
            };
            let offset = if compact { 74. } else { 82. };
            let mut rows = col().child(
                p.detail_header()
                    .child(label(tr("변경 사유", "Reason"), 12., p.muted).w(px(reason)))
                    .child(label(tr("기록된 이름", "Recorded name"), 12., p.muted).flex_1())
                    .child(label("USN", 12., p.muted).w(px(usn)).text_right())
                    .child(
                        label(tr("$J 오프셋", "$J offset"), 12., p.muted)
                            .w(px(offset))
                            .text_right(),
                    ),
            );
            for (i, s) in a.sources.iter().enumerate() {
                let hint = format!(
                    "{} · {} · USN {} · $J 0x{:X}",
                    s.reason(),
                    s.name(),
                    s.usn,
                    s.pos
                );
                rows = rows.child(
                    click(
                        p.detail_row(v.active.1 == i)
                            .h(px(30.))
                            .child(label(s.reason(), 13., p.ink).w(px(reason)))
                            .child(label(s.name(), 13., p.ink).flex_1())
                            .child(mono(s.usn.to_string(), 12., p.ink).w(px(usn)).text_right())
                            .child(
                                mono(format!("0x{:X}", s.pos), 12., p.ink)
                                    .w(px(offset))
                                    .text_right(),
                            ),
                        ("source", i),
                        Cmd::Run(Op::Activity(v.active.0, i)),
                        cx,
                    )
                    .tooltip(move |w, cx| {
                        gpui_kit::component::tooltip::Tooltip::new(hint.clone()).build(w, cx)
                    }),
                );
            }
            head = head.child(rows);
        } else {
            head = head
                .px(px(PANEL_INSET))
                .child(
                    row()
                        .gap(px(10.))
                        .child(record_icon(r, true))
                        .child(
                            col()
                                .flex_1()
                                .gap(px(4.))
                                .child(bold(r.name(), 20., p.ink))
                                .child(
                                    row()
                                        .gap(px(10.))
                                        .child(mono(format!("USN {}", r.usn), 12., p.muted))
                                        .when(v.query.nearby.is_none(), |s| {
                                            s.child(
                                                p.link(
                                                    tr("주변 기록", "Nearby"),
                                                    Cmd::Run(Op::Nearby(0)),
                                                    cx,
                                                )
                                                .h(px(18.))
                                                .tooltip(|w, cx| {
                                                    gpui_kit::component::tooltip::Tooltip::new(tr(
                                                        "선택한 원본의 주변 기록 (Ctrl+R)",
                                                        "Nearby records (Ctrl+R)",
                                                    ))
                                                    .build(w, cx)
                                                }),
                                            )
                                        }),
                                ),
                        )
                        .child(p.button("copy", "", false, Cmd::Copy(r.path()), cx)),
                )
                .child(
                    row()
                        .gap(px(8.))
                        .child(p.button(
                            "file-clock",
                            tr("파일 이력 열기", "File history"),
                            true,
                            Cmd::Run(Op::History),
                            cx,
                        ))
                        .child(p.button(
                            "download",
                            tr("이력 CSV 저장", "History CSV"),
                            false,
                            Cmd::Save(true),
                            cx,
                        )),
                );
        }
        let mut tabs = row().h(px(TAB_HEIGHT)).flex_shrink_0().px(px(4.));
        for (text, tab) in [
            (tr("개요", "Overview"), Tab::Overview),
            (tr("레코드 상세", "Record fields"), Tab::Fields),
            ("Hex", Tab::Hex),
            ("JSON", Tab::Json),
        ] {
            tabs = tabs.child(p.tab(text, v.tab == tab, Cmd::Run(Op::Tab(tab)), cx));
        }
        let mut pane = col().flex_1().child(head).child(tabs).child(p.rule());
        if v.tab == Tab::Json
            && let Some(document) = &self.json
        {
            let header = row()
                .h(px(44.))
                .flex_shrink_0()
                .gap(px(8.))
                .child(mono(format!("$J  /  0x{:X}", r.pos), 13., p.ink))
                .when(width >= 370., |h| {
                    h.child(label(tr("읽기 전용", "Read only"), 12., p.muted))
                })
                .child(spacer())
                .child(p.link(
                    tr("JSON 전체 복사", "Copy all JSON"),
                    Cmd::Copy(document.text.to_string()),
                    cx,
                ));
            return pane.child(
                col()
                    .flex_1()
                    .px(px(PANEL_INSET))
                    .pb(px(PANEL_INSET))
                    .child(header)
                    .child(document.render(p.0)),
            );
        }
        let mut content = col()
            .id("record-detail")
            .overflow_y_scroll()
            .track_scroll(&self.details)
            .flex_1()
            .p(px(16.));
        match v.tab {
            Tab::Hex => {
                content = content.child(self.hex(p, width - 32., cx));
            }
            Tab::Fields => {
                pane = pane.child(
                    p.detail_header()
                        .child(
                            label(tr("필드", "Field"), 12., p.muted)
                                .w(px(FIELD_LABEL + FIELD_GAP - 10.)),
                        )
                        .child(label(tr("기록된 값", "Recorded value"), 12., p.muted)),
                );
                content = content.pt(px(2.));
                for (key, value) in [
                    ("MajorVersion", r.version.to_string()),
                    ("RecordLength", r.size.to_string()),
                    (
                        "TimeStamp",
                        r.stamp
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| tr("필드 없음", "Missing field").into()),
                    ),
                    ("FileName", r.name().to_owned()),
                    ("USN", r.usn.to_string()),
                    ("Reason", format!("0x{:08X}", r.reason)),
                    ("SourceInfo", format!("0x{:08X}", r.source)),
                    (
                        "SecurityId",
                        r.security
                            .map(|n| n.to_string())
                            .unwrap_or_else(|| tr("필드 없음", "Missing field").into()),
                    ),
                    (
                        "FileAttributes",
                        r.attr
                            .map(|n| format!("0x{n:08X}"))
                            .unwrap_or_else(|| tr("필드 없음", "Missing field").into()),
                    ),
                ] {
                    content = content.child(p.table_field(key, value, cx));
                }
            }
            _ => {
                content = content
                    .child(p.field(tr("기록 시각 (UTC)", "Time (UTC)"), r.date(), cx))
                    .child(p.field(tr("변경 사유", "Reason"), r.reason(), cx))
                    .child(p.field(tr("기록된 경로", "Recorded path"), r.path(), cx))
                    .child(p.field(tr("경로 근거", "Path basis"), &*r.resolved.basis, cx))
                    .children(r.resolved.snapshot.iter().enumerate().map(|(i, s)| {
                        p.link(
                            &forensic_locale::ui_format!(
                                "{}  ·  $MFT 속성 0x{:X}",
                                "{}  ·  $MFT attribute 0x{:X}",
                                s.name,
                                s.pos + s.attr_offset as u64
                            ),
                            Cmd::Run(Op::Mft(i)),
                            cx,
                        )
                    }))
                    .children(r.resolved.notes.iter().map(|s| {
                        div()
                            .text_color(rgb(p.orange))
                            .text_size(px(12.))
                            .child(s.to_string())
                            .flex_shrink_0()
                    }))
                    .child(p.rule().my(px(12.)))
                    .child(bold(tr("파일 참조 번호", "File reference"), 14., p.ink).mb(px(6.)))
                    .child(p.field(tr("파일", "File"), reference(&r.file), cx))
                    .child(p.field(tr("상위 폴더", "Parent folder"), reference(&r.parent), cx))
                    .child(
                        col()
                            .mt(px(16.))
                            .p(px(14.))
                            .rounded(px(6.))
                            .border_1()
                            .border_color(rgb(p.rule))
                            .bg(rgb(p.tint))
                            .flex_shrink_0()
                            .child(
                                row()
                                    .gap(px(8.))
                                    .child(icon("archive", p.accent))
                                    .child(bold(tr("원본 위치", "Source offset"), 14., p.ink)),
                            )
                            .child(p.field(
                                tr("$J 오프셋", "$J offset"),
                                format!("0x{:X}", r.pos),
                                cx,
                            ))
                            .child(p.field(
                                tr("레코드 길이", "Record size"),
                                forensic_locale::ui_format!("{} 바이트", "{} bytes", r.size),
                                cx,
                            ))
                            .child(p.link(
                                tr("Hex에서 레코드 열기", "Open record in Hex"),
                                Cmd::Run(Op::Inspect),
                                cx,
                            )),
                    );
            }
        }
        pane.child(content.vertical_scrollbar(&self.details))
    }
}
