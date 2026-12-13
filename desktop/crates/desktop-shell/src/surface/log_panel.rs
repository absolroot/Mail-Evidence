use super::*;
use crate::log_tool::{Inspect, Inspect::*, LogTool, Report};
use forensic_locale::tr;
use gpui_kit::component::input::Input;
use view_logic::{Analysis::*, LOG_LIMIT};
fn run(a: Inspect) -> Cmd {
    Cmd::Logs(a)
}

impl Desktop {
    pub(super) fn log_panel(&self, t: &LogTool, p: Palette, width: f32, cx: &Context<Self>) -> Div {
        let busy = self.busy.is_some();
        let mut nav = row().h(px(WORKSPACE_HEIGHT)).flex_shrink_0();
        for kind in [
            Transactions,
            JournalTime,
            JournalFragments,
            LogPages,
            Tracker,
        ] {
            nav = nav.child(p.tab(kind.title(), kind == t.kind, run(Mode(kind)), cx));
        }
        nav = nav.child(spacer()).child(p.link(
            if self.settings {
                tr("설정으로 돌아가기", "Back to settings")
            } else {
                tr("조사 화면으로 돌아가기", "Back to case")
            },
            run(Back),
            cx,
        ));
        let intake = intake::path_line(
            p,
            if t.kind == Transactions {
                tr("$LogFile 경로", "$LogFile path")
            } else if t.kind == JournalTime {
                tr("$J 경로", "$J path")
            } else if t.kind == Tracker {
                tr("결과 경로", "Result path")
            } else {
                tr("검사할 원본", "Source file")
            },
            &t.path,
            busy,
            cx,
        )
        .child(p.button(
            "file",
            tr("파일 선택", "Select files"),
            false,
            run(Choose),
            cx,
        ))
        .when(!busy, |s| {
            s.child(p.button(
                "search",
                if t.kind == Tracker {
                    tr("결과 열기", "Open results")
                } else {
                    tr("분석 시작", "Analyze")
                },
                true,
                run(Run),
                cx,
            ))
        })
        .when(busy && !self.saving, |s| {
            s.child(p.button("x", tr("중단", "Stop"), false, run(Cancel), cx))
        });
        let mut panel = p
            .panel()
            .flex_1()
            .min_h_0()
            .child(intake.mx(px(PANEL_INSET)).my(px(7.)))
            .child(p.rule());
        if !self.message.is_empty() {
            panel =
                panel
                    .child(row().px(px(PANEL_INSET)).h(px(32.)).flex_shrink_0().child(
                        spacer().child(crate::readout::Readout {
                            id: "log-state",
                            text: self.message.clone(),
                            color: if t.error { p.orange } else { p.accent },
                            accent: p.accent,
                        }),
                    ))
                    .child(p.rule());
        }
        if let Some(r) = t.current() {
            let sources = t
                .reports
                .iter()
                .enumerate()
                .filter(|(_, s)| s.index.kind == t.kind)
                .collect::<Vec<_>>();
            let mut controls = row()
                .gap(px(10.))
                .px(px(PANEL_INSET))
                .h(px(43.))
                .flex_shrink_0()
                .child(p.button(
                    "list",
                    &forensic_locale::ui_format!("분석한 원본  {}", "Source  {}", sources.len()),
                    false,
                    run(Source(usize::MAX)),
                    cx,
                ))
                .child(spacer().child(crate::readout::Readout {
                    id: "source-file",
                    text: r.index.path.to_string_lossy().into_owned(),
                    color: p.ink,
                    accent: p.accent,
                }));
            if t.kind == Transactions {
                controls = controls
                    .child(p.tab(
                        &forensic_locale::ui_format!("기록  {}", "Records  {}", r.index.total),
                        !r.query.headers,
                        run(Headers(false)),
                        cx,
                    ))
                    .child(p.tab(
                        &forensic_locale::ui_format!(
                            "시각 후보  {}",
                            "Timestamps  {}",
                            r.index.header_count
                        ),
                        r.query.headers,
                        run(Headers(true)),
                        cx,
                    ));
            }
            if t.kind == LogPages {
                controls = controls
                    .child(p.tab(
                        &forensic_locale::ui_format!("페이지  {}", "Pages  {}", r.index.total),
                        !r.query.headers,
                        run(Headers(false)),
                        cx,
                    ))
                    .child(p.tab(
                        &forensic_locale::ui_format!(
                            "헤더 후보  {}",
                            "Headers  {}",
                            r.index.header_count
                        ),
                        r.query.headers,
                        run(Headers(true)),
                        cx,
                    ));
            }
            if let Some(table) = r.index.tables.get(r.query.table) {
                controls = controls
                    .child(p.button("list", tr("테이블", "Tables"), false, run(Picker(1)), cx))
                    .child(label(&table.name, 13., p.ink).max_w(px(if width < 980. {
                        98.
                    } else {
                        190.
                    })))
                    .child(p.button("list", tr("표시 열", "Columns"), false, run(Picker(2)), cx));
            }
            controls = controls.child(p.link(tr("원본 정보", "Source details"), run(Info), cx));
            panel = panel.child(controls).child(p.rule());
            if t.picker != 0
                && let Some(table) = r.index.tables.get(r.query.table)
            {
                let choose_table = t.picker == 1;
                let choices: Vec<_> = if choose_table {
                    r.index.tables.iter().map(|t| &t.name).collect()
                } else {
                    table.labels.iter().collect()
                };
                let mut popup = col()
                    .id("result-columns")
                    .overflow_y_scroll()
                    .flex_1()
                    .min_h_0();
                let active = if choose_table {
                    r.query.table
                } else {
                    r.query.column
                };
                for (i, name) in choices.into_iter().enumerate() {
                    popup = popup.child(
                        click(
                            p.entry(active == i)
                                .h(px(36.))
                                .child(label(name, 13., p.ink).flex_1()),
                            ("tracker-choice", i),
                            run(if choose_table { Table(i) } else { Column(i) }),
                            cx,
                        )
                        .focusable()
                        .tab_index(0),
                    );
                }
                panel = panel.child(popup);
            } else if t.selecting {
                let mut list = col()
                    .id("log-indexes")
                    .overflow_y_scroll()
                    .flex_1()
                    .min_h_0();
                for (i, s) in sources {
                    list = list.child(
                        click(
                            p.entry(t.active == Some(i))
                                .h(px(40.))
                                .child(label(s.index.path.to_string_lossy(), 13., p.ink).flex_1())
                                .child(label(
                                    if t.kind == Tracker {
                                        forensic_locale::ui_format!(
                                            "테이블 {}개",
                                            "Tables ({})",
                                            s.index.tables.len()
                                        )
                                    } else {
                                        forensic_locale::ui_format!(
                                            "{}건",
                                            "{} rows",
                                            s.index.total
                                        )
                                    },
                                    13.,
                                    p.muted,
                                )),
                            ("pick-index", i),
                            run(Source(i)),
                            cx,
                        )
                        .focusable()
                        .tab_index(0),
                    );
                }
                panel = panel.child(list);
            } else {
                let right = ((width - 26.) * 0.46).max(350.);
                panel = panel.child(
                    row()
                        .flex_1()
                        .min_h_0()
                        .child(self.log_list(t, r, p, cx))
                        .child(self.log_detail(r, p, right, cx)),
                );
            }
        } else {
            let (heading, hint) = match t.kind {
                Tracker => (
                    tr("Tracker 결과 열기", "Open Tracker results"),
                    tr(
                        "단일 SQLite DB 또는 UTF-8 CSV·TSV를 선택하세요. 시각과 경로는 결과 파일에 저장된 값입니다. 원본 위치와 바이트를 대조할 때는 추출한 로그를 여세요.",
                        "Select a SQLite database or UTF-8 CSV or TSV file. Times and paths are stored values. Open the extracted log to compare source bytes and offsets.",
                    ),
                ),
                Transactions => (
                    tr("NTFS 트랜잭션 로그", "NTFS transaction log"),
                    tr(
                        "볼륨 루트에서 추출한 $LogFile을 선택하세요. LSN과 원본 위치, Redo와 Undo 작업을 대조할 수 있습니다.",
                        "Select $LogFile from the volume root. Compare LSNs, offsets, redo and undo actions.",
                    ),
                ),
                JournalTime => (
                    tr("USN 기록 시각 비교", "Compare USN times"),
                    tr(
                        "추출한 $J에서 같은 구간에 연속으로 기록된 두 항목을 비교합니다. USN이 증가했지만 시각이 60초 이상 앞당겨진 경우를 찾습니다.",
                        "Compare adjacent records in each $J segment. Flags a time reversal of at least 60 seconds as USN increases.",
                    ),
                ),
                JournalFragments => (
                    tr("USN 기록 후보 찾기", "Find USN candidates"),
                    tr(
                        "추출한 파일이나 디스크 이미지에서 USN 기록의 흔적을 찾습니다. 카빙 후보의 위치는 선택한 파일 시작점 기준입니다.",
                        "Search an extracted file or disk image for USN records. Offsets start at the beginning of the selected file.",
                    ),
                ),
                LogPages => (
                    tr("로그 페이지 후보 찾기", "Find log pages"),
                    tr(
                        "원본에서 RCRD 페이지를 찾습니다. 페이지의 갱신 시퀀스가 일치할 때만 헤더 후보를 표시합니다.",
                        "Find RCRD pages in the source. Header candidates require a matching update sequence.",
                    ),
                ),
            };
            panel = panel.child(p.notice("info", heading, hint));
        }
        discovery::shell(self, p, cx).child(nav).child(panel)
    }
    fn log_list(&self, t: &LogTool, r: &Report, p: Palette, cx: &Context<Self>) -> Div {
        let (title, key) = t.kind.columns(r.query.headers);
        let table = r.index.tables.get(r.query.table);
        let arrow = match r.query.order {
            1 => " ↑",
            -1 => " ↓",
            _ => "",
        };
        let order = format!(
            "{}{}",
            if table.is_some() {
                tr("행", "Row")
            } else {
                tr("위치", "Offset")
            },
            if r.query.by_value { "" } else { arrow }
        );
        let tail = if table.is_some() { 82. } else { 134. };
        let header = p.strip().child(p.link(&order, run(Sort), cx).w(px(92.)));
        let header = if let Some(t) = table {
            let name = format!(
                "{}{}",
                t.labels[r.query.column],
                if r.query.by_value { arrow } else { "" }
            );
            header.child(
                p.link(&name, run(SortValue), cx)
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden(),
            )
        } else {
            header.child(label(title, 12., p.muted).flex_1())
        }
        .child(label(key, 12., p.muted).w(px(tail)).text_right());
        let mut body = col()
            .id("log-rows")
            .flex_1()
            .min_h_0()
            .track_scroll(&r.list)
            .overflow_y_scroll();
        if r.page.rows.is_empty() {
            body = body.child(p.notice(
                "search",
                tr("일치하는 기록이 없습니다.", "No matching records."),
                "",
            ));
        }
        for (i, entry) in r.page.rows.iter().enumerate() {
            let line = p
                .entry(i == r.row)
                .h(px(if self.compact { ROW_DENSE } else { ROW_NORMAL }))
                .child(
                    mono(
                        if table.is_some() {
                            entry.at.to_string()
                        } else {
                            format!("0x{:X}", entry.at)
                        },
                        12.,
                        p.muted,
                    )
                    .w(px(92.)),
                )
                .child(
                    row()
                        .flex_1()
                        .min_w_0()
                        .gap(px(6.))
                        .when_some(entry.directory, |s, folder| {
                            s.child(shell_icons::shell_icon(&entry.title, folder, false))
                        })
                        .child(label(&entry.title, 13., p.ink).flex_1()),
                )
                .child(mono(&entry.key, 12., p.ink).w(px(tail)).text_right());
            body = body.child(
                click(line, ("log-row", i), run(Select(i)), cx)
                    .role(Role::Button)
                    .aria_label(format!("{} {}", entry.title, entry.key))
                    .focusable()
                    .tab_index(0),
            );
        }
        let start = r.query.start;
        let total = r.page.total;
        let end = start + r.page.rows.len();
        let mut foot = row()
            .px(px(12.))
            .gap(px(10.))
            .h(px(39.))
            .flex_shrink_0()
            .child(label(
                if total > 0 {
                    forensic_locale::ui_format!(
                        "{}–{end} / {total}건",
                        "{}–{end} / {total}",
                        start + 1
                    )
                } else {
                    tr("0건", "0 rows").into()
                },
                12.,
                p.muted,
            ))
            .child(spacer());
        if start > 0 {
            foot = foot.child(p.button(
                "chevron-left",
                "",
                false,
                run(Page(start.saturating_sub(LOG_LIMIT))),
                cx,
            ));
        }
        if end < total {
            foot = foot.child(p.button("chevron-right", "", false, run(Page(end)), cx));
        }
        col()
            .h_full()
            .flex_1()
            .min_w_0()
            .child(
                row()
                    .gap(px(8.))
                    .px(px(12.))
                    .h(px(48.))
                    .flex_shrink_0()
                    .child(
                        spacer().child(
                            Input::new(&t.search)
                                .aria_label(tr("기록 검색", "Search records"))
                                .cleanable(true),
                        ),
                    )
                    .child(p.button("search", tr("검색", "Search"), false, run(Filter), cx))
                    .when(total > 0, |s| {
                        s.child(p.link(
                            tr("검색 결과 CSV 저장", "Export results CSV"),
                            run(Export),
                            cx,
                        ))
                    }),
            )
            .child(header)
            .child(body.vertical_scrollbar(&r.list))
            .child(p.rule())
            .child(foot)
    }

    fn log_detail(&self, r: &Report, p: Palette, width: f32, cx: &Context<Self>) -> Div {
        let ix = &r.index;
        let mut content = col()
            .id("log-detail")
            .flex_1()
            .min_h_0()
            .px(px(PANEL_INSET))
            .pb(px(12.))
            .track_scroll(&r.scroll)
            .overflow_y_scroll();
        let note = match ix.kind {
            Tracker => tr(
                "행 번호는 결과 파일의 기본 순서입니다. 시각과 경로는 Tracker가 저장한 값입니다. CSV에서 NULL과 빈 값은 같은 빈 칸으로 저장됩니다.",
                "Row numbers follow source order. Times and paths are from Tracker. CSV saves both NULL and empty values as blank cells.",
            ),
            Transactions if r.query.headers => tr(
                "이전과 이후 시각의 물리적 위치를 확인했습니다. 후보만으로 변경 원인은 알 수 없습니다.",
                "Both timestamps have source offsets. Candidates alone do not establish the cause.",
            ),
            Transactions => tr(
                "LSN은 로그의 순서 번호입니다. 시각은 UTC와 1970년부터 센 100ns 단위 값으로 표시합니다.",
                "LSN is the log sequence number. Times are in UTC and 100 ns units since 1970.",
            ),
            JournalTime => tr(
                "같은 구간에서 USN이 증가하고 시각이 60초 이상 앞당겨졌습니다. 변경 원인은 확인할 수 없습니다.",
                "Time moved back by at least 60 seconds as USN increased in one segment. Cause unknown.",
            ),
            JournalFragments => tr(
                "카빙 후보입니다. 기록 위치는 선택한 원본의 시작점 기준입니다.",
                "Carved candidate. The offset is relative to the start of the selected source.",
            ),
            LogPages => tr(
                "페이지와 헤더는 카빙 후보입니다. Hex에는 보정 전 바이트를 표시합니다.",
                "Carved page and header candidates. Hex shows bytes before fixup.",
            ),
        };
        let mut nav = row()
            .h(px(48.))
            .flex_shrink_0()
            .px(px(4.))
            .child(p.tab(
                tr("기록 상세", "Record details"),
                !r.info && !r.hex,
                run(Hex(false)),
                cx,
            ))
            .when(ix.kind != Tracker, |s| {
                s.child(p.tab("Hex", !r.info && r.hex, run(Hex(true)), cx))
            })
            .child(spacer());
        if ix.issues > 0 {
            nav = nav.child(
                p.link(
                    &forensic_locale::ui_format!(
                        "{} {}건",
                        "{} ({})",
                        match ix.kind {
                            Tracker => tr("결과", "Results"),
                            Transactions => tr("판독 경고", "Warnings"),
                            JournalTime | JournalFragments => tr("건너뛴 구간", "Skipped ranges"),
                            LogPages => tr("제외한 서명", "Skipped signatures"),
                        },
                        ix.issues
                    ),
                    run(Info),
                    cx,
                )
                .mr(px(12.)),
            );
        }
        if r.info {
            content = content
                .child(bold(tr("원본 정보", "Source details"), 16., p.ink).my(px(12.)))
                .child(
                    row()
                        .gap(px(8.))
                        .child(label(tr("경로", "Path"), 13., p.muted))
                        .child(spacer())
                        .child(
                            p.button(
                                "copy",
                                "",
                                false,
                                Cmd::Copy(ix.path.to_string_lossy().into_owned()),
                                cx,
                            )
                            .aria_label(tr("경로 전체 복사", "Copy path")),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .flex_shrink_0()
                        .whitespace_normal()
                        .line_height(px(20.))
                        .child(base::SelectableText::new(
                            "full-log-path",
                            ix.path.to_string_lossy().into_owned(),
                        )),
                )
                .child(p.field(
                    tr("크기", "Size"),
                    forensic_locale::ui_format!("{} 바이트", "{} bytes", ix.length),
                    cx,
                ))
                .when(ix.kind != Tracker, |s| {
                    s.child(p.field(
                        tr("색인 형식", "Index format"),
                        format!("{}  ·  v{}", ix.kind.title(), ix.version),
                        cx,
                    ))
                    .child(p.field(tr("판독 엔진", "Reader"), &ix.engine, cx))
                })
                .when(ix.kind == Tracker, |s| {
                    s.child(p.field(tr("형식", "Format"), &ix.engine, cx))
                        .child(p.field(tr("테이블", "Tables"), &ix.tables[r.query.table].name, cx))
                })
                .child(
                    row()
                        .h(px(30.))
                        .child(label("SHA-256", 13., p.muted))
                        .child(spacer())
                        .child(
                            p.button("copy", "", false, Cmd::Copy(ix.hash.clone()), cx)
                                .aria_label(tr("SHA-256 전체 값 복사", "Copy SHA-256")),
                        ),
                )
                .child(
                    col()
                        .flex_shrink_0()
                        .child(mono(&ix.hash[..32], 13., p.ink))
                        .child(mono(&ix.hash[32..], 13., p.ink)),
                );
            if !ix.warnings.is_empty() {
                content = content.child(p.rule().my(px(10.))).child(
                    bold(
                        forensic_locale::ui_format!(
                            "판독 경고  {} / {}건",
                            "Warnings  {} / {}",
                            ix.warnings.len(),
                            ix.issues
                        ),
                        14.,
                        p.ink,
                    )
                    .mb(px(5.)),
                );
                for (i, (offset, why)) in ix.warnings.iter().enumerate() {
                    content = content.child(p.field_at(
                        "log-warning",
                        i,
                        &format!("0x{offset:X}"),
                        why,
                        cx,
                    ));
                }
            } else if ix.kind == LogPages && ix.issues > 0 {
                content = content.child(label(
                    forensic_locale::ui_format!(
                        "페이지 구조가 맞지 않는 서명 {}건 제외",
                        "Skipped signatures with invalid page structure ({})",
                        ix.issues
                    ),
                    12.,
                    p.orange,
                ));
            }
        } else if ix.kind == Tracker
            && let Some(item) = r.page.rows.get(r.row)
        {
            let mut table = p.detail_table().child(
                p.detail_header()
                    .child(label(tr("필드", "Field"), 12., p.muted).w(px(103.)))
                    .child(label(tr("자료형", "Type"), 12., p.muted).w(px(72.)))
                    .child(label(tr("저장된 값", "Stored value"), 12., p.muted)),
            );
            for (i, (name, v)) in item.fields.iter().enumerate() {
                let kind = item.types[i];
                let group = format!("tracker-cell-{i}");
                let display = view_logic::tracker_display(kind, v);
                let field = row()
                    .id(("tracker-field", i))
                    .group(group.clone())
                    .px(px(PANEL_INSET))
                    .gap(px(10.))
                    .h(px(FIELD_HEIGHT))
                    .flex_shrink_0()
                    .child(
                        div()
                            .w(px(103.))
                            .flex_shrink_0()
                            .child(crate::readout::Readout {
                                id: "tracker-name",
                                text: name.clone(),
                                color: p.muted,
                                accent: p.accent,
                            }),
                    )
                    .child(mono(kind, 12., p.muted).w(px(72.)).flex_shrink_0())
                    .when(v.is_empty(), |s| {
                        s.child(label(&display, 13., p.muted).flex_1())
                    })
                    .when(!v.is_empty(), |s| {
                        s.child(spacer().child(crate::readout::Readout {
                            id: "tracker-value",
                            text: display.clone(),
                            color: p.ink,
                            accent: p.accent,
                        }))
                        .child(p.copy_value(
                            group.clone(),
                            name,
                            v.clone(),
                            cx,
                        ))
                    });
                table = table.child(field);
            }
            content = content.child(table);
        } else if let (Some(item), Some(e)) = (r.page.rows.get(r.row), &r.bytes) {
            if !r.spans.is_empty() {
                let mut spans = col().py(px(6.)).gap(px(3.)).flex_shrink_0();
                for (i, span) in r.spans.iter().enumerate() {
                    let usn = if ix.kind == JournalTime {
                        let key = if i == 0 { "EarlierUSN" } else { "USN" };
                        item.fields
                            .iter()
                            .find(|(k, _)| k == key)
                            .map(|(_, v)| format!(" USN {v}"))
                            .unwrap_or_default()
                    } else {
                        String::new()
                    };
                    let text = forensic_locale::ui_format!(
                        "{}{usn}  ·  0x{:X}  ·  {}바이트",
                        "{}{usn}  ·  0x{:X}  ·  {} bytes",
                        span.side,
                        span.bytes.base,
                        span.bytes.length
                    );
                    spans = spans.child(
                        row()
                            .id(("time-proof", i))
                            .child(p.link(&text, run(Time(i)), cx))
                            .child(spacer())
                            .when(r.hex && r.part == Some(i), |s| {
                                s.child(label(tr("선택", "Select"), 12., p.accent))
                            }),
                    );
                }
                if r.part.is_some() {
                    spans = spans.child(p.link(
                        if ix.kind == JournalTime {
                            tr("이후 USN 기록 열기", "Open later USN record")
                        } else {
                            tr("LSN 헤더 열기", "Open LSN header")
                        },
                        run(Time(usize::MAX)),
                        cx,
                    ));
                }
                content = content.child(spans);
            }
            if !r.hex {
                let mut table = p.detail_table().child(
                    p.detail_header()
                        .child(
                            label(tr("필드", "Field"), 12., p.muted)
                                .w(px(FIELD_LABEL + FIELD_GAP - 10.)),
                        )
                        .child(label(tr("기록된 값", "Recorded value"), 12., p.muted)),
                );
                for (i, (key, v)) in r.fields.iter().enumerate() {
                    table =
                        table.child(div().px(px(PANEL_INSET)).flex_shrink_0().child(p.field_at(
                            "log-field",
                            i,
                            key,
                            v,
                            cx,
                        )));
                }
                content = content.child(table);
            } else {
                let back = e.cursor;
                let mut line = row()
                    .gap(px(6.))
                    .h(px(39.))
                    .flex_shrink_0()
                    .child(mono(
                        format!("0x{:X}   {:02X}", e.offset(), e.bytes[back]),
                        13.,
                        p.accent,
                    ))
                    .child(p.button("copy", "", false, Cmd::Copy(e.hex()), cx))
                    .child(spacer());
                if r.offset > 0 {
                    line = line.child(p.button(
                        "chevron-left",
                        "",
                        false,
                        run(Block(r.offset.saturating_sub(64))),
                        cx,
                    ));
                }
                if r.part.is_none()
                    && r.offset + e.bytes.len() < item.size
                    && e.base + (e.bytes.len() as u64) < ix.length
                {
                    line = line.child(p.button(
                        "chevron-right",
                        "",
                        false,
                        run(Block(r.offset + e.bytes.len())),
                        cx,
                    ));
                }
                content = content
                    .child(line)
                    .child(self.byte_grid(e, p, width - 36., cx).0)
                    .child(p.field(
                        tr("기록 시작", "Record start"),
                        format!("0x{:X}", item.at),
                        cx,
                    ))
                    .child(p.field(
                        if r.part.is_some() {
                            tr("시각 조각 길이", "Time fragment")
                        } else if ix.kind == Transactions || r.query.headers {
                            tr("헤더 길이", "Header length")
                        } else {
                            tr("표시 대상", "Show")
                        },
                        forensic_locale::ui_format!(
                            "{} 바이트",
                            "{} bytes",
                            if r.part.is_some() {
                                e.bytes.len()
                            } else {
                                item.size
                            }
                        ),
                        cx,
                    ));
            }
        } else {
            content = content.child(
                label(
                    tr("선택한 기록이 없습니다.", "No record selected."),
                    13.,
                    p.muted,
                )
                .mt(px(12.)),
            );
        }
        if ix.kind != Tracker || r.info {
            content = content.child(p.rule().my(px(9.))).child(
                div()
                    .text_color(rgb(p.muted))
                    .text_size(px(12.))
                    .line_height(px(19.))
                    .flex_shrink_0()
                    .child(note),
            );
        }
        col()
            .h_full()
            .w(px(width))
            .flex_shrink_0()
            .border_l_1()
            .border_color(rgb(p.rule))
            .child(nav)
            .child(p.rule())
            .child(content.vertical_scrollbar(&r.scroll))
    }
}
