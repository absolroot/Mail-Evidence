use super::*;
use forensic_locale::tr;
use view_logic::{MftRow, reference};

impl Desktop {
    pub(super) fn snapshot(&self, p: Palette, width: f32, cx: &Context<Self>) -> Div {
        let v = self.view();
        let page = v.mft.as_ref().unwrap();
        let q = &v.query;
        let right = self.splits[0]
            .unwrap_or(width * 0.38)
            .clamp(344., (width - 430.).max(344.));
        let wide = width - right > 656.;
        let mut header = p.strip();
        for (name, key, n) in [
            (
                if self.full_paths {
                    tr("수집 시점 경로", "Path at collection")
                } else {
                    tr("파일 이름", "File name")
                },
                "name",
                0.,
            ),
            (tr("이름 형식", "Namespace"), "", 90.),
            (tr("할당 상태", "Allocation"), "use", 84.),
            (tr("FILE 위치", "FILE offset"), "pos", 108.),
        ] {
            if key.is_empty() && !wide {
                continue;
            }
            let mut next = q.clone();
            next.order(key);
            let mark = if !key.is_empty() && q.sort.starts_with(key) {
                if q.sort.ends_with('+') {
                    "  ↑"
                } else {
                    "  ↓"
                }
            } else {
                ""
            };
            let cell = label(format!("{name}{mark}"), 12., p.muted);
            let cell = if n == 0. {
                cell.flex_1()
            } else {
                cell.w(px(n)).flex_shrink_0()
            };
            if key.is_empty() {
                header = header.child(cell);
            } else {
                header = header.child(click(
                    if key == "pos" {
                        cell.text_right()
                    } else {
                        cell
                    },
                    key,
                    Cmd::Run(Op::Query(next)),
                    cx,
                ));
            }
        }
        let mut rows = col()
            .id("mft-rows")
            .flex_1()
            .overflow_y_scroll()
            .track_scroll(&self.list);
        if page.rows.is_empty() {
            rows = rows.child(p.no_results(tr("항목이", "entries"), !q.text.is_empty(), cx));
        }
        for (i, r) in page.rows.iter().enumerate() {
            let path = if self.full_paths && !r.path.is_empty() {
                &r.path
            } else {
                r.name()
            };
            let tooltip = if let Some(note) = &r.note {
                format!("{path} · {note}")
            } else {
                path.to_owned()
            };
            let entry = p
                .entry(v.selected == Some(i))
                .h(px(if self.compact { ROW_DENSE } else { ROW_NORMAL }))
                .child(
                    row()
                        .gap(px(7.))
                        .flex_1()
                        .when(r.name.is_some(), |d| {
                            d.child(shell_icons::shell_icon(r.name(), r.directory, false))
                        })
                        .child(label(path, 13., p.ink))
                        .when(r.note.is_some() || !r.complete, |d| {
                            d.child(icon("triangle-alert", p.orange).flex_shrink_0())
                        }),
                )
                .when(wide, |d| {
                    d.child(label(r.scope(), 12., p.muted).w(px(90.)).flex_shrink_0())
                })
                .child(
                    label(r.status(), 13., if r.in_use { p.ink } else { p.orange })
                        .w(px(84.))
                        .flex_shrink_0(),
                )
                .child(
                    mono(format!("0x{:X}", r.pos), 12., p.ink)
                        .w(px(108.))
                        .text_right()
                        .flex_shrink_0(),
                );
            rows = rows.child(
                click(entry, ("mft", i), Cmd::Run(Op::Select(i)), cx).tooltip(move |w, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(tooltip.clone()).build(w, cx)
                }),
            );
        }
        let left = col()
            .flex_1()
            .child(
                row()
                    .px(px(12.))
                    .gap(px(12.))
                    .h(px(TOOLBAR_HEIGHT))
                    .flex_shrink_0()
                    .justify_between()
                    .child(p.search(&self.input, cx))
                    .when(v.count() != 0, |s| {
                        s.child(p.button(
                            "download",
                            tr("검색 결과 CSV 저장", "Export results CSV"),
                            false,
                            Cmd::Save(false),
                            cx,
                        ))
                    }),
            )
            .child(
                row()
                    .px(px(12.))
                    .gap(px(10.))
                    .h(px(36.))
                    .flex_shrink_0()
                    .child(bold(
                        forensic_locale::ui_format!("검색 결과  {}건", "Results  {}", v.count()),
                        15.,
                        p.ink,
                    ))
                    .child(spacer())
                    .child(label(
                        tr("이름 속성별 표시", "By name attribute"),
                        12.,
                        p.muted,
                    )),
            )
            .child(header)
            .child(rows.vertical_scrollbar(&self.list))
            .child(self.pager(p, cx));
        let mut detail = col().w(px(right)).flex_shrink_0();
        if let Some(r) = v.mft_row() {
            detail = detail.child(self.mft_detail(r, p, right, cx));
        } else {
            detail = detail.child(
                label(
                    tr("선택한 MFT 항목이 없습니다.", "No MFT entry selected."),
                    13.,
                    p.muted,
                )
                .m(px(PANEL_INSET)),
            );
        }
        p.panel()
            .flex_row()
            .flex_1()
            .child(left)
            .child(self.splitter(p, 0, cx))
            .child(detail)
    }

    fn mft_detail(&self, r: &MftRow, p: Palette, width: f32, cx: &Context<Self>) -> Div {
        let v = self.view();
        let head = row()
            .px(px(PANEL_INSET))
            .py(px(12.))
            .gap(px(10.))
            .flex_shrink_0()
            .when(r.name.is_some(), |d| {
                d.child(shell_icons::shell_icon(r.name(), r.directory, true))
            })
            .child(col().flex_1().child(bold(r.name(), 18., p.ink)).child(mono(
                format!("FRN  {}", reference(&r.id)),
                12.,
                p.muted,
            )))
            .when(r.name.is_some(), |s| {
                s.child(
                    p.button("copy", "", false, Cmd::Copy(r.path.clone()), cx)
                        .aria_label(tr("경로 복사", "Copy path")),
                )
            });
        let mut tabs = row().h(px(TAB_HEIGHT)).flex_shrink_0().px(px(4.));
        for (title, tab) in [
            (tr("개요", "Overview"), Tab::Overview),
            (tr("레코드 상세", "Record fields"), Tab::Fields),
            ("Hex", Tab::Hex),
            ("JSON", Tab::Json),
        ] {
            tabs = tabs.child(p.tab(title, v.tab == tab, Cmd::Run(Op::Tab(tab)), cx));
        }
        let mut pane = col().flex_1().child(head).child(tabs).child(p.rule());
        if v.tab == Tab::Json
            && let Some(doc) = &self.json
        {
            return pane.child(
                col()
                    .flex_1()
                    .px(px(PANEL_INSET))
                    .pb(px(PANEL_INSET))
                    .child(
                        row()
                            .h(px(44.))
                            .gap(px(8.))
                            .flex_shrink_0()
                            .child(mono(
                                format!("$MFT  /  0x{:X}", r.pos + r.attr.unwrap_or(0) as u64),
                                13.,
                                p.ink,
                            ))
                            .when(width > 395., |s| {
                                s.child(label(tr("읽기 전용", "Read only"), 12., p.muted))
                            })
                            .child(spacer())
                            .child(p.link(
                                tr("JSON 전체 복사", "Copy all JSON"),
                                Cmd::Copy(doc.text.to_string()),
                                cx,
                            )),
                    )
                    .child(doc.render(p.0)),
            );
        }
        let mut content = col()
            .id("mft-detail")
            .overflow_y_scroll()
            .track_scroll(&self.details)
            .flex_1()
            .p(px(PANEL_INSET));
        let offset = r
            .attr
            .map(|a| format!("0x{:X}", r.pos + a as u64))
            .unwrap_or_else(|| tr("속성 없음", "No attribute").into());
        let parent = r
            .parent
            .as_deref()
            .map(reference)
            .unwrap_or_else(|| tr("속성 없음", "No attribute").into());
        match v.tab {
            Tab::Hex => content = content.child(self.hex(p, width - 2. * PANEL_INSET, cx)),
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
                for (key, val) in [
                    ("FileReference", reference(&r.id)),
                    ("ParentReference", parent),
                    ("FileName", r.name().to_owned()),
                    (
                        "Namespace",
                        r.namespace
                            .map(|n| n.to_string())
                            .unwrap_or_else(|| tr("속성 없음", "No attribute").into()),
                    ),
                    ("InUse", r.in_use.to_string()),
                    ("Directory", r.directory.to_string()),
                    ("LinkCount", r.links.to_string()),
                    ("NamesComplete", r.complete.to_string()),
                    ("Base FILE", format!("0x{:X}", r.base)),
                    ("FILE", format!("0x{:X}", r.pos)),
                    ("$FILE_NAME", offset),
                ] {
                    content = content.child(p.table_field(key, val, cx));
                }
            }
            _ => {
                content = content
                    .child(p.field(
                        tr("수집 시점 경로", "Path at collection"),
                        if r.path.is_empty() {
                            tr("확인 불가", "Unavailable")
                        } else {
                            &r.path
                        },
                        cx,
                    ))
                    .child(p.field(tr("상위 폴더 FRN", "Parent FRN"), parent, cx))
                    .child(p.field(tr("이름 형식", "Namespace"), r.scope(), cx))
                    .child(p.field(
                        tr("항목 종류", "Entry type"),
                        if r.directory {
                            tr("폴더", "Folder")
                        } else {
                            tr("파일", "File")
                        },
                        cx,
                    ))
                    .child(p.field(tr("할당 상태", "Allocation"), r.status(), cx))
                    .child(p.field(tr("하드 링크 수", "Hard links"), r.links.to_string(), cx))
                    .child(p.rule().my(px(8.)))
                    .child(p.field(
                        tr("$MFT 내 FILE", "FILE in $MFT"),
                        format!("0x{:X}", r.pos),
                        cx,
                    ))
                    .child(p.field("$FILE_NAME", offset, cx))
                    .child(row().mt(px(8.)).child(p.button(
                        "file-text",
                        if r.attr.is_some() {
                            tr("이름 속성 Hex 열기", "Name attribute hex")
                        } else {
                            tr("FILE 서명 Hex 열기", "FILE signature hex")
                        },
                        false,
                        Cmd::Run(Op::Jump(r.pos + r.attr.unwrap_or(0) as u64, 4)),
                        cx,
                    )));
                if !r.complete {
                    content = content.child(p.validation(tr(
                        "이 항목의 이름 속성을 모두 확인하지 못했습니다.",
                        "Some name attributes could not be read.",
                    )));
                }
                if let Some(note) = &r.note {
                    content = content.child(p.validation(note));
                }
            }
        }
        pane.child(content.vertical_scrollbar(&self.details))
    }
}
