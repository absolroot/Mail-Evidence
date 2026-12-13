use super::*;
use forensic_locale::tr;
use view_logic::Span;

fn status(code: &str, issue: &str) -> &'static str {
    match code {
        "Changed" => tr("회신 주소 변경", "Reply address change"),
        "Unchanged" => tr("회신 주소 동일", "Same reply address"),
        "Ambiguous" => tr(
            "비교할 이전 메일을 하나로 확정할 수 없습니다.",
            "Cannot identify a unique previous message.",
        ),
        "NoReference" => tr(
            "이전 메일을 참조하는 헤더가 없습니다.",
            "No header references a previous message.",
        ),
        "NoComparableMail" => tr(
            "30일 이내에 같은 발신자가 보낸 비교 대상이 없습니다.",
            "No message from the same sender within 30 days.",
        ),
        _ => match issue {
            "TransportHeaders" => tr(
                "전송 헤더를 읽을 수 없습니다.",
                "Transport headers unreadable.",
            ),
            "References" => tr(
                "참조 헤더에서 메시지 ID를 확인할 수 없습니다.",
                "No message ID in reference headers.",
            ),
            "Date" => tr("보낸 시각을 확정할 수 없습니다.", "Sent time uncertain."),
            "From" => tr("발신자를 확정할 수 없습니다.", "Sender uncertain."),
            "MissingReplyTo" => tr("Reply-To 헤더가 없습니다.", "No Reply-To header."),
            "ReplyTo" => tr(
                "회신 주소를 확정할 수 없습니다.",
                "Reply address uncertain.",
            ),
            _ => tr(
                "회신 주소를 비교할 수 없습니다.",
                "Cannot compare reply addresses.",
            ),
        },
    }
}

impl Desktop {
    pub(super) fn conversation(&self, p: Palette, cx: &Context<Self>) -> Div {
        let v = self.view();
        let Some(t) = v.thread.as_ref() else {
            return p.notice(
                "mail",
                tr("대화를 읽을 수 없습니다.", "Cannot read the conversation."),
                "",
            );
        };
        let filename = |id: &str| {
            t.members
                .iter()
                .find(|m| m.id == id)
                .and_then(|m| {
                    self.case
                        .as_ref()?
                        .info
                        .sources
                        .iter()
                        .find(|s| s.id == m.source)
                })
                .and_then(|s| s.path.file_name()?.to_str())
                .unwrap_or(tr("원본 미상", "Source unknown"))
        };
        let original = |owner: &str, span: &Span| {
            let at = span.offset;
            let length = span.length.min(65536) as usize;
            let action = if v.message().is_some_and(|m| m.id == owner) {
                Op::Original(at, length)
            } else {
                Op::Follow(owner.to_owned(), Some((at, length)))
            };
            p.link(
                &forensic_locale::ui_format!("원본  0x{at:X}", "Source  0x{at:X}"),
                Cmd::Run(action),
                cx,
            )
            .flex_shrink_0()
        };
        let mut content = col().flex_shrink_0().gap(px(8.)).child(
            row()
                .gap(px(10.))
                .h(px(26.))
                .child(
                    bold(
                        status(&t.status, &t.issue),
                        15.,
                        if t.status == "Changed" {
                            p.orange
                        } else {
                            p.ink
                        },
                    )
                    .flex_1(),
                )
                .when(t.comparable > 0, |s| {
                    s.child(label(
                        forensic_locale::ui_format!(
                            "비교 가능  {}건",
                            "Comparable  {}",
                            t.comparable
                        ),
                        12.,
                        p.muted,
                    ))
                }),
        );
        for (idx, (title, side)) in [
            (tr("이전", "Previous"), t.earlier.as_ref()),
            (tr("현재", "Current"), t.current.as_ref()),
        ]
        .into_iter()
        .enumerate()
        {
            let Some(side) = side else { continue };
            let mut group = col().id(("reply", idx)).flex_shrink_0().child(
                p.detail_header()
                    .mx(px(-PANEL_INSET))
                    .gap(px(10.))
                    .child(bold(title, 13., p.ink))
                    .child(label(filename(&side.id), 13., p.muted).flex_1())
                    .child(label(format!("{} UTC", side.date), 12., p.muted)),
            );
            for (i, f) in side.fields.iter().enumerate() {
                group = group.child(
                    row()
                        .id(("field", i))
                        .gap(px(6.))
                        .child(spacer().child(p.field_at("comparison", i, &f.name, &f.value, cx)))
                        .when_some(f.range.as_ref().filter(|r| r.length > 0), |s, r| {
                            s.child(original(&side.id, r))
                        }),
                );
            }
            content = content.child(group);
        }
        content = content.child(
            row()
                .mt(px(4.))
                .h(px(26.))
                .gap(px(10.))
                .child(bold(
                    forensic_locale::ui_format!("참조 근거  {}건", "References  {}", t.links.len()),
                    14.,
                    p.ink,
                ))
                .when(t.unresolved > 0, |s| {
                    s.child(label(
                        forensic_locale::ui_format!("미확인  {}건", "Unknown  {}", t.unresolved),
                        12.,
                        p.orange,
                    ))
                }),
        );
        if t.links.is_empty() {
            return content.child(p.notice(
                "mail",
                tr("연결된 메일이 없습니다.", "No linked messages."),
                tr(
                    "Message-ID, In-Reply-To, References를 기준으로 확인합니다.",
                    "Based on Message-ID, In-Reply-To and References.",
                ),
            ));
        }
        for (i, l) in t.links.iter().enumerate() {
            let mut head = row()
                .gap(px(8.))
                .h(px(26.))
                .child(bold(
                    if l.previous {
                        tr("이전 메일", "Earlier mail")
                    } else {
                        tr("후속 메일", "Later mail")
                    },
                    13.,
                    p.ink,
                ))
                .when(l.basis, |s| {
                    s.child(label(tr("비교 근거", "Basis"), 12., p.accent))
                })
                .when(l.candidate_count > 1, |s| {
                    s.child(label(
                        forensic_locale::ui_format!(
                            "동일 ID {}건",
                            "Same ID ({})",
                            l.candidate_count
                        ),
                        12.,
                        p.orange,
                    ))
                });
            head = if let Some(id) = &l.related {
                head.child(label(filename(id), 13., p.muted).flex_1())
                    .child(p.link(
                        tr("메일 열기", "Open message"),
                        Cmd::Run(Op::Follow(id.clone(), None)),
                        cx,
                    ))
            } else {
                head.child(label(
                    tr("열린 자료에서 찾지 못함", "Missing from open sources"),
                    12.,
                    p.orange,
                ))
            };
            content = content.child(
                col()
                    .id(("reference", i))
                    .px(px(8.))
                    .pt(px(6.))
                    .border_t_1()
                    .border_color(rgb(p.rule))
                    .child(head)
                    .child(
                        row()
                            .gap(px(6.))
                            .child(spacer().child(p.field_at(
                                "reference",
                                i,
                                &l.field,
                                &l.message_id,
                                cx,
                            )))
                            .when_some(l.range.as_ref().filter(|r| r.length > 0), |s, r| {
                                s.child(original(&l.owner, r))
                            }),
                    ),
            );
        }
        content
    }
}
