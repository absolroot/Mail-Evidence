use super::*;
use forensic_locale::tr;
use view_logic::MessageDetail;

pub(super) fn limitations(codes: &str) -> String {
    let names = codes
        .split(',')
        .map(|k| kind(k.trim()))
        .collect::<Vec<_>>()
        .join(", ");
    forensic_locale::ui_format!("판독하지 못한 항목  {names}", "Could not check  {names}")
}

fn kind(code: &str) -> &str {
    match code {
        "AttachmentBoundaryMismatch" => tr("첨부 구조 불일치", "Structure mismatch"),
        "HeaderMismatch" => tr("헤더 서명 불일치", "Header signature mismatch"),
        "StructureMismatch" => tr("내부 구조 불일치", "Structure mismatch"),
        "MissingEnd" => tr("종료 구조 누락", "Missing end marker"),
        "TrailingBytes" => tr("종료 지점 뒤 추가 데이터", "Trailing data"),
        "DuplicateHeader" => tr("중복 헤더", "Duplicate headers"),
        "LinkDomainMismatch" => tr("링크 도메인 불일치", "Link domain mismatch"),
        "ReplyDomainMismatch" => tr("회신 도메인 불일치", "Reply domain mismatch"),
        "ReceivedTimeReversal" => tr("수신 시각 역전", "Time inversion"),
        "DisguisedAttachmentName" => tr("첨부 파일명 확인 필요", "Review attachment name"),
        "AttachmentPeMismatch" => tr("첨부 형식 불일치", "Type mismatch"),
        "ReplyAddressChanged" => tr("회신 주소 변경", "Reply address change"),
        other => other,
    }
}

impl Desktop {
    pub(super) fn mailbox_width(&self, width: f32) -> f32 {
        if width <= LIST_SPLIT || self.view().parent.is_some() {
            return 0.;
        }
        if self.case.as_ref().unwrap().info.folders.is_empty() {
            SIDEBAR
        } else {
            224.
        }
    }
    pub(super) fn mail(&self, p: Palette, width: f32, cx: &Context<Self>) -> Div {
        let v = self.view();
        let case = self.case.as_ref().unwrap();
        let q = &v.query;
        let page = v.messages.as_ref().unwrap();
        let scoped = v.parent.is_some();
        let folder_width = self.mailbox_width(width);
        let with_folders = folder_width > 0.;
        let mut root = p.panel().flex_row().flex_1();
        if with_folders {
            root = root.child(
                self.mailboxes(p, cx)
                    .w(px(folder_width))
                    .border_r_1()
                    .border_color(rgb(p.rule)),
            );
        }
        let available = width - if with_folders { folder_width } else { 0. };
        let list_width = self.splits[2]
            .unwrap_or_else(|| (width * 0.28).clamp(276., 370.))
            .clamp(260., (available - 508.).max(260.));
        let mut next = q.clone();
        next.order("date");
        let mut sidebar = col()
            .h_full()
            .w(px(list_width))
            .flex_shrink_0()
            .border_r_1()
            .border_color(rgb(p.rule))
            .child(
                row()
                    .h(px(TOOLBAR_HEIGHT))
                    .px(px(12.))
                    .gap(px(8.))
                    .flex_shrink_0()
                    .child(p.search(&self.input, cx))
                    .child(criteria::button(p, q, false, cx))
                    .child(p.button(
                        match q.sort.as_str() {
                            "date+" => "arrow-up",
                            "date-" => "arrow-down",
                            _ => "arrow-up-down",
                        },
                        "",
                        false,
                        Cmd::Run(Op::Query(next)),
                        cx,
                    )),
            )
            .child(
                row()
                    .px(px(12.))
                    .h(px(34.))
                    .flex_shrink_0()
                    .child(bold(
                        forensic_locale::ui_format!(
                            "{}  {}건",
                            "{}  ({})",
                            if q.bookmarks {
                                tr("북마크", "Bookmarks")
                            } else if q.anomalies {
                                tr("이상 징후가 있는 메일", "Flagged messages")
                            } else {
                                tr("검색 결과", "Results")
                            },
                            page.total
                        ),
                        14.,
                        p.ink,
                    ))
                    .child(spacer())
                    .when(page.total > 0, |s| {
                        s.child(p.link(
                            tr("일괄 저장", "Export"),
                            Cmd::Batch(BatchAction::Show),
                            cx,
                        ))
                    }),
            );
        if q.conditions.active() {
            sidebar = sidebar.child(criteria::applied(p, q, cx));
        }
        let picker = !scoped && !with_folders && self.choosing_folder;
        if !scoped && !with_folders {
            let caption = q
                .source
                .as_ref()
                .and_then(|id| case.info.sources.iter().find(|s| s.id == *id))
                .and_then(|s| s.path.file_name()?.to_str())
                .unwrap_or(tr("전체 자료", "All sources"));
            sidebar = sidebar.child(
                row()
                    .px(px(12.))
                    .gap(px(8.))
                    .h(px(36.))
                    .flex_shrink_0()
                    .child(label(caption, 13., p.ink).flex_1())
                    .child(p.link(tr("메일함 선택", "Select mailbox"), Cmd::ToggleFolders, cx)),
            );
        }
        if !scoped
            && let Some(folder) =
                case.info.folders.iter().find(|f| {
                    Some(f.node_id) == q.folder && q.source.as_ref() == Some(&f.source_id)
                })
        {
            let mut next = q.clone();
            next.start = 0;
            next.include_children = !next.include_children;
            sidebar = sidebar.child(
                col()
                    .px(px(12.))
                    .flex_shrink_0()
                    .child(
                        row()
                            .gap(px(6.))
                            .h(px(30.))
                            .child(icon("folder", p.muted))
                            .child(spacer().child(crate::readout::Readout {
                                id: "folder-path",
                                text: folder.path.clone(),
                                color: p.ink,
                                accent: p.accent,
                            }))
                            .child(p.button("copy", "", false, Cmd::Copy(folder.path.clone()), cx)),
                    )
                    .child(p.check(
                        tr("하위 폴더 포함", "Include subfolders"),
                        q.include_children,
                        Cmd::Run(Op::Query(next)),
                        cx,
                    )),
            );
        }
        if page.unavailable > 0 {
            sidebar = sidebar.child(
                label(
                    forensic_locale::ui_format!(
                        "판독 제한 {}건",
                        "Read issues ({})",
                        page.unavailable
                    ),
                    12.,
                    p.orange,
                )
                .mx(px(12.)),
            );
        }
        if let Some(key) = &q.exact {
            sidebar = col()
                .h_full()
                .w(px(list_width))
                .flex_shrink_0()
                .border_r_1()
                .border_color(rgb(p.rule))
                .child(
                    col()
                        .px(px(PANEL_INSET))
                        .py(px(10.))
                        .gap(px(2.))
                        .flex_shrink_0()
                        .child(
                            row()
                                .child(bold(
                                    forensic_locale::ui_format!(
                                        "{} 일치  {}건",
                                        "{} match  ({})",
                                        key.label(),
                                        page.total
                                    ),
                                    14.,
                                    p.ink,
                                ))
                                .child(spacer())
                                .child(
                                    p.button("copy", "", false, Cmd::Copy(key.value.clone()), cx)
                                        .aria_label(tr(
                                            "검색한 단서 복사",
                                            "Copy search indicator",
                                        )),
                                ),
                        )
                        .child(
                            if key.kind == "AttachmentSha256"
                                && key.value.len() == 64
                                && key.value.is_ascii()
                            {
                                col()
                                    .child(mono(&key.value[..32], 12., p.accent))
                                    .child(mono(&key.value[32..], 12., p.accent))
                            } else {
                                row()
                                    .h(px(26.))
                                    .child(spacer().child(crate::readout::Readout {
                                        id: "exact-value",
                                        text: key.value.clone(),
                                        color: p.accent,
                                        accent: p.accent,
                                    }))
                            },
                        )
                        .when(page.total > 0, |s| {
                            s.child(row().child(spacer()).child(p.link(
                                tr("일괄 저장", "Export"),
                                Cmd::Batch(BatchAction::Show),
                                cx,
                            )))
                        })
                        .when(page.unavailable > 0, |s| {
                            s.child(label(
                                forensic_locale::ui_format!(
                                    "판독 제한 {}건",
                                    "Read issues ({})",
                                    page.unavailable
                                ),
                                12.,
                                p.orange,
                            ))
                        }),
                )
                .child(p.rule());
        } else if scoped {
            let reported = v.parent.as_ref().and_then(|view| view.report.as_ref());
            let caption = reported
                .and_then(|r| case.info.sources[r.source].path.file_name()?.to_str())
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    forensic_locale::ui_format!(
                        "기준 메일 포함  {}건",
                        "Including reference  {}",
                        page.total
                    )
                });
            sidebar = col()
                .h_full()
                .w(px(list_width))
                .flex_shrink_0()
                .border_r_1()
                .border_color(rgb(p.rule))
                .child(
                    col()
                        .p(px(14.))
                        .gap(px(6.))
                        .flex_shrink_0()
                        .child(bold(caption, 14., p.ink))
                        .child(label(
                            if reported.is_some() {
                                tr("선택한 판독 문제  ·  UTC", "Selected issue  ·  UTC")
                            } else {
                                tr("보낸 시각 순  ·  UTC", "Sent time  ·  UTC")
                            },
                            12.,
                            p.muted,
                        )),
                )
                .child(p.rule());
        }
        let mut rows = col()
            .id("messages")
            .overflow_y_scroll()
            .track_scroll(&self.list)
            .flex_1();
        if page.rows.is_empty()
            && q.bookmarks
            && !q.conditions.active()
            && q.source.is_none()
            && q.text.is_empty()
        {
            rows = rows.child(p.notice(
                "bookmark",
                tr("북마크한 메일이 없습니다.", "No bookmarks."),
                tr(
                    "메일 제목 옆의 북마크 버튼이나 Ctrl+B로 추가하세요.",
                    "Use the bookmark button next to a subject or press Ctrl+B.",
                ),
            ));
        } else if page.rows.is_empty() {
            rows = rows.child(p.no_results(
                tr("메일이", "messages"),
                q.conditions.active() || q.source.is_some() || !q.text.is_empty(),
                cx,
            ));
        }
        for (i, m) in page.rows.iter().enumerate() {
            let selected = v.selected == Some(i);
            let mut info =
                row()
                    .gap(px(6.))
                    .child(label(m.format.to_ascii_uppercase(), 12., p.muted));
            if v.parent
                .as_ref()
                .and_then(|a| a.message())
                .is_some_and(|a| a.id == m.id)
            {
                info = info.child(bold(tr("기준 메일", "Reference mail"), 12., p.accent));
            }
            if m.pinned {
                info = info.child(icon("pin", p.accent));
            }
            if m.bookmarked {
                info = info.child(icon("bookmark-check", p.accent));
            }
            if m.count > 0 {
                info = info.child(icon("paperclip", p.muted)).child(label(
                    forensic_locale::ui_format!("첨부 {}", "Files {}", m.count),
                    12.,
                    p.muted,
                ));
            }
            if q.anomalies {
                info = info.child(icon("triangle-alert", p.orange)).child(label(
                    if selected
                        && v.detail
                            .as_ref()
                            .is_some_and(|d| !matches!(d.unavailable.as_str(), "" | "None"))
                    {
                        tr("판독 제한", "Incomplete").to_owned()
                    } else if selected {
                        forensic_locale::ui_format!(
                            "이상 징후 {}건",
                            "Findings ({})",
                            v.detail.as_ref().map_or(0, |d| d.findings.len())
                        )
                    } else {
                        tr("이상 징후", "Findings").into()
                    },
                    12.,
                    p.orange,
                ));
            }
            let entry = col()
                .flex_1()
                .gap(px(5.))
                .child(
                    row()
                        .gap(px(8.))
                        .child(label(&m.sender, 12., p.muted).flex_1())
                        .child(label(
                            m.date
                                .as_deref()
                                .and_then(|s| s.get(5..16))
                                .unwrap_or(tr("시각 미상", "Time unknown")),
                            12.,
                            p.muted,
                        )),
                )
                .child(bold(&m.name, 14., p.ink))
                .child(info);
            rows = rows.child(click(
                p.entry(selected)
                    .py(px(if self.compact { 4. } else { 12. }))
                    .border_b_1()
                    .child(entry),
                ("msg", i),
                Cmd::Run(Op::Select(i)),
                cx,
            ));
        }
        sidebar = if picker {
            col()
                .h_full()
                .w(px(list_width))
                .flex_shrink_0()
                .border_r_1()
                .border_color(rgb(p.rule))
                .child(
                    row()
                        .h(px(42.))
                        .px(px(12.))
                        .flex_shrink_0()
                        .child(p.link(
                            tr("←  메일 목록으로", "←  Messages"),
                            Cmd::ToggleFolders,
                            cx,
                        ))
                        .child(spacer())
                        .child(label("Esc", 12., p.muted)),
                )
                .child(p.rule())
                .child(self.mailboxes(p, cx).flex_1())
        } else {
            sidebar
                .child(rows.vertical_scrollbar(&self.list))
                .when(!scoped || q.exact.is_some(), |s| s.child(self.pager(p, cx)))
        };
        root = root.child(sidebar).child(self.splitter(p, 2, cx));
        let Some(m) = v.message() else {
            return root.child(
                label(
                    tr("선택한 메일이 없습니다.", "No message selected."),
                    15.,
                    p.muted,
                )
                .m(px(24.)),
            );
        };
        let detail = v.detail.as_ref().unwrap();
        let head = col()
            .px(px(PANEL_INSET))
            .pt(px(16.))
            .pb(px(8.))
            .gap(px(8.))
            .flex_shrink_0()
            .child(
                row()
                    .gap(px(10.))
                    .child(bold(&m.name, 20., p.ink).flex_1())
                    .when(!scoped, |s| {
                        let pin = if m.pinned {
                            tr("상단 고정 해제", "Unpin message")
                        } else {
                            tr("상단에 고정", "Pin message")
                        };
                        let s = s.child(
                            p.button(
                                if m.pinned { "pin-off" } else { "pin" },
                                "",
                                m.pinned,
                                Cmd::Run(Op::Pin),
                                cx,
                            )
                            .aria_label(pin)
                            .tooltip(move |w, cx| {
                                gpui_kit::component::tooltip::Tooltip::new(pin).build(w, cx)
                            }),
                        );
                        let mark = if m.bookmarked {
                            tr("북마크 해제", "Remove bookmark")
                        } else {
                            tr("북마크 추가", "Add bookmark")
                        };
                        s.child(
                            p.button(
                                if m.bookmarked {
                                    "bookmark-check"
                                } else {
                                    "bookmark"
                                },
                                "",
                                m.bookmarked,
                                Cmd::Run(Op::Bookmark),
                                cx,
                            )
                            .aria_label(mark)
                            .tooltip(move |w, cx| {
                                gpui_kit::component::tooltip::Tooltip::new(format!(
                                    "{mark} (Ctrl+B)"
                                ))
                                .build(w, cx)
                            }),
                        )
                    })
                    .child(p.button(
                        "folder-open",
                        tr("근거 저장", "Save evidence"),
                        false,
                        Cmd::Batch(BatchAction::Selection(false)),
                        cx,
                    ))
                    .when(m.can_read_message, |s| {
                        s.child(p.button(
                            "download",
                            tr("메일 저장", "Save mail"),
                            false,
                            Cmd::Save(false),
                            cx,
                        ))
                    }),
            )
            .child(
                row()
                    .gap(px(10.))
                    .child(label(&m.sender, 13., p.muted).flex_1())
                    .child(label(
                        format!(
                            "{} UTC",
                            m.date.as_deref().unwrap_or(tr("시각 미상", "Time unknown"))
                        ),
                        12.,
                        p.muted,
                    )),
            );
        let mut tabs = row().h(px(TAB_HEIGHT)).flex_shrink_0().px(px(4.));
        for (t, text) in [
            (Tab::Body, tr("본문", "Body").into()),
            (Tab::Headers, tr("메일 정보", "Details").into()),
            (
                Tab::Attachments,
                forensic_locale::ui_format!("첨부 파일  {}", "Files  {}", detail.attachments.len()),
            ),
            (
                Tab::Findings,
                if detail.unavailable != "None" && !detail.unavailable.is_empty() {
                    tr("이상 징후  !", "Findings  !").into()
                } else {
                    forensic_locale::ui_format!(
                        "이상 징후  {}",
                        "Findings  {}",
                        detail.findings.len()
                    )
                },
            ),
            (
                Tab::Conversation,
                forensic_locale::ui_format!("대화  {}", "Thread  {}", detail.related),
            ),
            (Tab::Clues, tr("조사 단서", "Indicators").into()),
            (Tab::Hex, tr("원문", "Source").into()),
        ] {
            let current = if v.tab == Tab::Hex
                && !matches!(
                    v.evidence.as_ref().map(|e| &e.origin),
                    Some(
                        view_logic::Origin::Source { .. }
                            | view_logic::Origin::Property { field: None, .. }
                    )
                ) {
                v.return_to.as_ref().map_or(v.tab, |r| r.0)
            } else {
                v.tab
            };
            let command = if t == Tab::Hex {
                let Some(span) = m.original.as_ref().filter(|s| s.length > 0) else {
                    continue;
                };
                if current == Tab::Hex {
                    Cmd::Run(Op::Jump(span.offset, 1))
                } else {
                    Cmd::Run(Op::Original(span.offset, 1))
                }
            } else {
                Cmd::Run(Op::Tab(t))
            };
            let pad = if available - list_width < 585. {
                6.
            } else if available - list_width < 660. {
                9.
            } else {
                12.
            };
            tabs = tabs.child(p.tab(&text, t == current, command, cx).px(px(pad)));
        }
        let mut content = col()
            .id("message-detail")
            .track_scroll(&self.details)
            .overflow_y_scroll()
            .flex_1()
            .px(px(PANEL_INSET))
            .pb(px(PANEL_INSET))
            .when(!matches!(v.tab, Tab::Attachments | Tab::Findings), |s| {
                s.pt(px(PANEL_INSET))
            })
            .gap(px(if v.tab == Tab::Headers { 0. } else { 10. }));
        match v.tab {
            Tab::Clues => content = content.child(self.observation_list(p, cx)),
            Tab::Headers => {
                content = content
                    .child(p.field(tr("받는 사람", "To"), &detail.to, cx))
                    .child(p.field("Date", &detail.date_raw, cx))
                    .child(p.field("Message-ID", &detail.message_id, cx))
                    .child(p.rule().my(px(8.)));
                if let Some(folder) = &m.folder_path {
                    content = content.child(p.field(tr("메일 폴더", "Mail folder"), folder, cx));
                }
                if let (Some(folder), Some(msg)) = (m.folder_nid, m.message_nid) {
                    content = content
                        .child(p.field("Folder NID", format!("0x{folder:08X}"), cx))
                        .child(p.field("Message NID", format!("0x{msg:08X}"), cx));
                }
                if !detail.stored.is_empty() {
                    content =
                        content.child(bold(tr("저장된 속성", "Properties"), 14., p.ink).my(px(8.)));
                    for (index, prop) in detail.stored.iter().enumerate() {
                        let mut line = row().gap(px(8.)).h(px(31.)).flex_shrink_0().child(
                            spacer().child(p.field_at(
                                "stored",
                                index,
                                &prop.name,
                                &prop.value,
                                cx,
                            )),
                        );
                        if let Some(tag) = &prop.locator
                            && prop.length.is_some_and(|n| n > 0)
                        {
                            line = line.child(click(
                                mono(tag, 12., p.accent).max_w(px(208.)),
                                ("prop", index),
                                Cmd::Run(Op::Property(index)),
                                cx,
                            ));
                        }
                        content = content.child(line);
                    }
                    content = content.child(p.rule());
                }
                if let Some(span) = &m.original
                    && span.length > 0
                {
                    let description = if let Some(tag) = &m.header_property {
                        forensic_locale::ui_format!(
                            "{} 전송 헤더 속성  {tag}  /  {} 바이트",
                            "{} transport header  {tag}  /  {} bytes",
                            m.format.to_ascii_uppercase(),
                            span.length
                        )
                    } else {
                        forensic_locale::ui_format!(
                            "{} 원본 열기    0x{:X}    /    {} 바이트",
                            "Open {} source    0x{:X}    /    {} bytes",
                            m.format.to_ascii_uppercase(),
                            span.offset,
                            span.length
                        )
                    };
                    content = content.child(p.link(
                        &description,
                        Cmd::Run(Op::Original(span.offset, 1)),
                        cx,
                    ));
                }
                if let Some(state) = m.header_state.as_deref().filter(|s| *s != "Present") {
                    content = content.child(label(
                        match state {
                            "Missing" => tr(
                                "전송 헤더 속성이 없습니다.",
                                "No transport header property.",
                            ),
                            "Empty" => tr("전송 헤더가 비어 있습니다.", "Transport headers empty."),
                            _ => tr(
                                "전송 헤더를 읽을 수 없습니다.",
                                "Transport headers unreadable.",
                            ),
                        },
                        13.,
                        p.orange,
                    ));
                }
                for (i, h) in detail.headers.iter().enumerate() {
                    let mut field = row()
                        .h(px(31.))
                        .gap(px(6.))
                        .flex_shrink_0()
                        .child(spacer().child(p.field_at("header", i, &h.name, &h.value, cx)));
                    if m.original.is_some()
                        && let Some(r) = &h.range
                        && r.length > 0
                    {
                        field = field.child(click(
                            mono(format!("0x{:X}", r.offset), 12., p.accent),
                            ("header", i),
                            Cmd::Run(Op::Original(r.offset, r.length.min(65536) as usize)),
                            cx,
                        ));
                    }
                    content = content.child(field);
                }
            }
            Tab::Attachments => {
                content =
                    content.child(self.attachments(detail, p, available - list_width < 720., cx))
            }
            Tab::Conversation => content = content.child(self.conversation(p, cx)),
            Tab::Findings => content = content.child(self.findings(detail, p, cx)),
            Tab::Hex => {
                content = content
                    .when(!scoped || v.return_to.is_some(), |s| {
                        s.child(p.link(
                            match v.return_to.as_ref().map(|r| r.0) {
                                Some(Tab::Attachments) => {
                                    tr("←  첨부 파일로 돌아가기", "←  Back to attachments")
                                }
                                Some(Tab::Findings) => {
                                    tr("←  이상 징후로 돌아가기", "←  Back to findings")
                                }
                                Some(Tab::Conversation) => {
                                    tr("←  대화로 돌아가기", "←  Back to thread")
                                }
                                Some(Tab::Body) => tr("←  본문으로 돌아가기", "←  Back to body"),
                                Some(Tab::Clues) => {
                                    tr("←  조사 단서로 돌아가기", "←  Back to indicators")
                                }

                                _ => tr("←  메일 정보로 돌아가기", "←  Back to message details"),
                            },
                            Cmd::Run(Op::Back),
                            cx,
                        ))
                    })
                    .child(self.hex(p, available - list_width - 60., cx));
            }
            Tab::Body if let Some(html) = &v.html => {
                content = content.child(self.html_body(html, detail.html_parts, p, cx));
            }
            _ => {
                content = content
                    .child(p.field(tr("받는 사람", "To"), &detail.to, cx))
                    .child(p.rule())
                    .when(detail.html_parts > 0, |s| {
                        s.child(
                            row()
                                .gap(px(10.))
                                .child(p.button(
                                    "file-text",
                                    tr("HTML 본문", "HTML body"),
                                    false,
                                    Cmd::Run(Op::Html(Some(0))),
                                    cx,
                                ))
                                .child(label(
                                    tr("링크와 이미지 차단", "Links and images blocked"),
                                    12.,
                                    p.muted,
                                )),
                        )
                    })
                    .when(detail.body.is_empty(), |s| {
                        s.child(
                            p.notice(
                                "mail",
                                tr("표시할 본문이 없습니다.", "No body available."),
                                tr(
                                    "메일 정보에서 원문과 속성을 확인하세요.",
                                    "Check source and properties under Details.",
                                ),
                            )
                            .px(px(0.)),
                        )
                    })
                    .when(!detail.body.is_empty(), |s| {
                        s.child(p.link(
                            tr("본문 복사", "Copy body"),
                            Cmd::Copy(detail.body.clone()),
                            cx,
                        ))
                    })
                    .child(
                        div()
                            .text_size(px(14.))
                            .line_height(px(23.))
                            .child(base::SelectableText::new("plain-body", detail.body.clone())),
                    )
            }
        }
        root.child(
            col()
                .flex_1()
                .h_full()
                .child(head)
                .child(tabs)
                .child(p.rule())
                .child(content.vertical_scrollbar(&self.details)),
        )
    }
    fn attachments(&self, d: &MessageDetail, p: Palette, wrap: bool, cx: &Context<Self>) -> Div {
        let v = self.view();
        let Some(a) = v.file() else {
            return p.notice(
                "paperclip",
                tr("첨부 파일이 없습니다.", "No attachments."),
                "",
            );
        };
        let mut table = col()
            .id("attachments")
            .max_h(px(168.))
            .overflow_y_scroll()
            .flex_shrink_0();
        for (i, a) in d.attachments.iter().enumerate() {
            table = table.child(click(
                p.detail_row(v.attachment == i)
                    .h(px(30.))
                    .child(file_icon(&a.name))
                    .child(label(&a.name, 13., p.ink).flex_1())
                    .child(mono(
                        a.size
                            .map(|x| x.to_string())
                            .unwrap_or_else(|| tr("미상", "Unknown").into()),
                        12.,
                        p.ink,
                    )),
                ("attachment", i),
                Cmd::Run(Op::Attachment(i)),
                cx,
            ));
        }
        let mut layout = col().gap(px(8.)).flex_shrink_0().child(
            p.detail_table()
                .child(
                    p.detail_header()
                        .child(label(tr("파일 이름", "File name"), 12., p.muted).ml(px(26.)))
                        .child(spacer())
                        .child(label(tr("크기 (바이트)", "Size (bytes)"), 12., p.muted)),
                )
                .child(table),
        );
        layout = layout.child(
            row()
                .gap(px(8.))
                .child(bold(&a.name, 15., p.ink).flex_1())
                .when(a.size != Some(0), |s| {
                    s.child(p.button(
                        "hexagon",
                        tr("첨부 Hex", "Attachment hex"),
                        false,
                        Cmd::Run(Op::Inspect),
                        cx,
                    ))
                })
                .child(p.button(
                    "folder-open",
                    tr("근거 저장", "Save evidence"),
                    false,
                    Cmd::Batch(BatchAction::Selection(true)),
                    cx,
                ))
                .child(p.button(
                    "download",
                    tr("첨부 저장", "Save attachment"),
                    true,
                    Cmd::Save(true),
                    cx,
                )),
        );
        if let (Some(image), Some(preview)) = (&self.image, &v.preview) {
            let caption = match preview.kind {
                1 => tr("첫 페이지", "First page"),
                2 => tr("첫 슬라이드", "First slide"),
                3 => tr("첫 워크시트 일부", "First worksheet excerpt"),
                _ => "",
            };
            if !caption.is_empty() {
                layout = layout.child(label(caption, 12., p.muted));
            }
            layout = layout.child(
                row()
                    .bg(rgb(p.tint))
                    .rounded(px(5.))
                    .w_full()
                    .when(caption.is_empty(), |s| s.h(px(225.)))
                    .when(!caption.is_empty(), |s| {
                        s.aspect_ratio(preview.width as f32 / preview.height as f32)
                            .max_h(px(1000.))
                    })
                    .flex_shrink_0()
                    .justify_center()
                    .child(
                        img(image.clone())
                            .size_full()
                            .object_fit(ObjectFit::Contain),
                    ),
            );
        }
        if let Some(text) = v.preview.as_ref().and_then(|v| v.text.as_ref()) {
            let mut title = if text.kind == 1 {
                tr("압축 파일 목록", "Archive contents").to_string()
            } else {
                format!(
                    "{} · {} B",
                    text.encoding_name.as_deref().unwrap_or("ASCII"),
                    text.bytes_shown
                )
            };
            if text.encrypted {
                title.push_str(tr(" · 암호 보호", " · Password protected"));
            }
            if text.truncated {
                title.push_str(tr(" · 일부만 표시", " · Partial preview"));
            }
            layout = layout.child(label(title, 12., p.muted)).child(
                div()
                    .id("attachment-text")
                    .max_h(px(280.))
                    .overflow_y_scroll()
                    .p(px(10.))
                    .rounded(px(5.))
                    .bg(rgb(p.tint))
                    .font_family("Consolas")
                    .text_size(px(13.))
                    .line_height(px(20.))
                    .whitespace_normal()
                    .child(base::SelectableText::new("preview-text", text.text.clone())),
            );
        }
        if let Some(issue) = &a.issue {
            layout = layout.child(p.validation(issue));
        }
        if !v.preview_issue.is_empty() && a.issue.as_ref() != Some(&v.preview_issue) {
            layout = layout.child(p.validation(&v.preview_issue));
        }
        layout = layout.child(p.field(tr("미디어 유형", "Media type"), &a.media_type, cx));
        if let Some(hash) = &a.sha256 {
            layout.child(p.digest(0, hash, wrap, cx))
        } else {
            layout.child(label(
                tr("SHA-256 값을 확인할 수 없습니다.", "SHA-256 unavailable."),
                13.,
                p.orange,
            ))
        }
    }
    fn findings(&self, d: &MessageDetail, p: Palette, cx: &Context<Self>) -> Div {
        let v = self.view();
        let mut table = p.detail_table().child(
            p.detail_header()
                .child(label(tr("판독 결과", "Result"), 12., p.muted).w(px(180.)))
                .child(label(tr("대상", "Target"), 12., p.muted).flex_1())
                .child(label(tr("크기 (바이트)", "Size (bytes)"), 12., p.muted)),
        );
        for (i, f) in d.findings.iter().enumerate() {
            let file = d
                .attachments
                .iter()
                .find(|a| Some(&a.id) == f.attachment.as_ref());
            let entry = p
                .detail_row(v.finding == i)
                .h(px(32.))
                .child(label(kind(&f.kind), 13., p.ink).w(px(180.)))
                .children(file.map(|a| file_icon(&a.name)))
                .child(label(file.map(|a| &a.name).unwrap_or(&f.value), 13., p.ink).flex_1())
                .child(mono(
                    file.and_then(|a| a.size)
                        .map(|s| s.to_string())
                        .unwrap_or_default(),
                    12.,
                    p.ink,
                ));
            table = table.child(click(entry, ("finding", i), Cmd::Run(Op::Finding(i)), cx));
        }
        let mut layout = col().gap(px(14.)).flex_shrink_0().child(table);
        let limited = !matches!(d.unavailable.as_str(), "" | "None");
        if limited {
            let warning = p.validation(&limitations(&d.unavailable));
            if d.findings.is_empty() {
                return col().pt(px(PANEL_INSET)).child(warning);
            }
            layout = layout.child(warning);
        }
        let Some(f) = v.finding() else {
            return p
                .notice(
                    "circle-check",
                    tr("확인된 이상 징후가 없습니다.", "No findings."),
                    "",
                )
                .px(px(0.));
        };
        layout = layout.child(p.rule());
        if f.kind == "ReplyAddressChanged" {
            layout = layout.child(p.link(
                tr(
                    "대화에서 회신 주소 비교",
                    "Compare reply addresses in thread",
                ),
                Cmd::Run(Op::Tab(Tab::Conversation)),
                cx,
            ));
        }
        if let Some(n) = &f.length_comparison {
            let mut facts = row().bg(rgb(p.band)).rounded(px(6.)).p(px(15.));
            for (i, (name, value)) in [
                (
                    tr("기록된 길이", "Stored length"),
                    forensic_locale::ui_format!("{} 바이트", "{} bytes", n.declared),
                ),
                (
                    tr("저장 가능한 최대 길이", "Maximum length"),
                    forensic_locale::ui_format!("{} 바이트", "{} bytes", n.available),
                ),
                (
                    tr("첨부 파일 내 오프셋", "Attachment offset"),
                    format!("0x{:X}", f.offset.unwrap()),
                ),
            ]
            .into_iter()
            .enumerate()
            {
                facts = facts.child(
                    col()
                        .flex_1()
                        .gap(px(7.))
                        .child(label(name, 12., p.muted))
                        .child(bold(value, 16., if i == 0 { p.orange } else { p.ink })),
                );
            }
            layout = layout
                .child(
                    row()
                        .gap(px(8.))
                        .child(icon("triangle-alert", p.orange))
                        .child(bold(
                            forensic_locale::ui_format!(
                                "{}에 기록된 길이가 남은 공간보다 큽니다.",
                                "Length in {} exceeds remaining space.",
                                n.chunk.as_deref().unwrap_or(tr("파일", "File"))
                            ),
                            15.,
                            p.ink,
                        )),
                )
                .child(facts);
        } else {
            let mut fields = col().flex_shrink_0();
            for (i, x) in f.fields.iter().enumerate() {
                let mut line = row()
                    .gap(px(6.))
                    .flex_shrink_0()
                    .child(spacer().child(p.field_at("finding", i, &x.name, &x.value, cx)));
                if let Some(range) = &x.range {
                    line = line.child(click(
                        mono(format!("0x{:X}", range.offset), 12., p.accent),
                        ("proof", i),
                        Cmd::Run(Op::Original(range.offset, range.length.min(65536) as usize)),
                        cx,
                    ));
                }
                fields = fields.child(line);
            }
            if let Some(t) = &f.expected {
                fields = fields.child(p.field(tr("기대값", "Expected"), t, cx));
            }
            if let Some(t) = &f.observed {
                fields = fields.child(p.field(tr("관측값", "Observed"), t, cx));
            }
            layout = layout.child(fields);
        }
        if let Some(e) = &v.evidence {
            let mut preview = col().bg(rgb(p.tint)).p(px(10.)).gap(px(2.)).rounded(px(6.));
            let start = e.cursor.saturating_sub(8);
            for pos in (start..(start + 24).min(e.bytes.len())).step_by(8) {
                let mut line = row().gap(px(3.)).child(
                    mono(format!("0x{:08X}", e.base + pos as u64), 12., p.muted).w(px(122.)),
                );
                for i in pos..(pos + 8).min(e.bytes.len()) {
                    let on = (e.cursor..e.cursor + e.length).contains(&i);
                    line = line.child(
                        mono(
                            format!("{:02X}", e.bytes[i]),
                            12.,
                            if on { p.accent } else { p.ink },
                        )
                        .text_center()
                        .w(px(24.))
                        .when(on, |s| s.bg(rgb(p.sel))),
                    );
                }
                preview = preview.child(line);
            }
            layout = layout
                .child(label(
                    forensic_locale::ui_format!(
                        "디코딩한 첨부 파일    /    {}",
                        "Decoded attachment    /    {}",
                        v.file().unwrap().name
                    ),
                    13.,
                    p.muted,
                ))
                .child(preview)
                .child(
                    row()
                        .gap(px(10.))
                        .child(p.link(
                            &forensic_locale::ui_format!("{}  복사", "Copy  {}", e.hex()),
                            Cmd::Copy(e.hex()),
                            cx,
                        ))
                        .child(spacer())
                        .child(p.button(
                            "hexagon",
                            tr("첨부 파일 Hex 열기", "Open attachment hex"),
                            true,
                            Cmd::Run(Op::Inspect),
                            cx,
                        )),
                );
        }
        layout
    }
}
