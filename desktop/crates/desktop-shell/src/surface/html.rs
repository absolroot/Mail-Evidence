use super::*;
use forensic_locale::tr;
use view_logic::{HtmlPreview, InvestigationKey};

impl Desktop {
    pub(super) fn html_body(
        &self,
        html: &HtmlPreview,
        total: usize,
        p: Palette,
        cx: &Context<Self>,
    ) -> Div {
        let mut head = row()
            .gap(px(8.))
            .h(px(34.))
            .flex_shrink_0()
            .child(p.link(
                tr("←  텍스트 본문", "←  Plain text"),
                Cmd::Run(Op::Html(None)),
                cx,
            ))
            .child(p.button(
                "external-link",
                tr("HTML 창 열기", "Open HTML"),
                false,
                Cmd::Run(Op::HtmlWindow),
                cx,
            ))
            .child(spacer())
            .child(label(format!("HTML  ·  {}", html.part_path), 12., p.muted));
        if total > 1 {
            if html.index > 0 {
                head = head.child(p.button(
                    "chevron-left",
                    "",
                    false,
                    Cmd::Run(Op::Html(Some(html.index - 1))),
                    cx,
                ));
            }
            head = head.child(label(format!("{} / {}", html.index + 1, total), 12., p.ink));
            if html.index + 1 < total {
                head = head.child(p.button(
                    "chevron-right",
                    "",
                    false,
                    Cmd::Run(Op::Html(Some(html.index + 1))),
                    cx,
                ));
            }
        }
        let mut body = col()
            .flex_shrink_0()
            .gap(px(10.))
            .child(head)
            .child(p.rule());
        let mut restrictions = vec![tr("외부 연결 차단", "Offline").to_string()];
        if html.images > 0 {
            restrictions.push(forensic_locale::ui_format!(
                "이미지 {}개 숨김",
                "Images hidden ({})",
                html.images
            ));
        }
        if html.active {
            restrictions.push(tr("실행 요소 제외", "Active content excluded").into());
        }
        body = body.child(label(restrictions.join("   ·   "), 12., p.muted));
        if html.limited {
            body = body.child(p.validation(tr(
                "HTML을 모두 표시하지 못했습니다. 텍스트 본문과 원문에서 대조하세요.",
                "HTML is incomplete. Check the plain text and source.",
            )));
        }
        if html.blocks.is_empty() && !html.limited {
            body = body.child(label(
                tr("표시할 본문 텍스트가 없습니다.", "No text to display."),
                13.,
                p.muted,
            ));
        }
        for (i, b) in html.blocks.iter().enumerate() {
            let text = div()
                .id(("html-block", i))
                .w_full()
                .min_w_0()
                .whitespace_normal()
                .flex_shrink_0()
                .text_size(px(14.))
                .line_height(px(22.))
                .when(b.style == "heading", |s| {
                    s.text_size(px(18.))
                        .line_height(px(26.))
                        .font_weight(FontWeight::SEMIBOLD)
                })
                .when(b.style == "quote", |s| {
                    s.border_l_2()
                        .border_color(rgb(p.rule))
                        .pl(px(10.))
                        .text_color(rgb(p.muted))
                })
                .child(base::SelectableText::new(
                    "body",
                    if b.style == "item" {
                        format!("•  {}", b.text)
                    } else {
                        b.text.clone()
                    },
                ));
            body = body.child(text);
        }
        if html.link_count > 0 {
            body = body.child(p.rule().mt(px(4.))).child(
                row()
                    .gap(px(8.))
                    .child(icon("triangle-alert", p.orange))
                    .child(bold(
                        forensic_locale::ui_format!(
                            "외부 링크  {}개",
                            "External links  {}",
                            html.link_count
                        ),
                        14.,
                        p.ink,
                    ))
                    .child(spacer())
                    .child(label(
                        tr(
                            "표시 문구와 목적지를 대조하세요.",
                            "Compare the label and target.",
                        ),
                        12.,
                        p.muted,
                    )),
            );
        }
        for (i, link) in html.links.iter().enumerate() {
            let mut block = col()
                .id(("html-target", i))
                .gap(px(6.))
                .flex_shrink_0()
                .p(px(12.))
                .rounded(px(6.))
                .bg(rgb(p.bg))
                .child(
                    row()
                        .gap(px(8.))
                        .child(bold(&link.host, 14., p.ink).flex_1())
                        .child(label(
                            forensic_locale::ui_format!(
                                "HTML  {}행 {}열",
                                "HTML  line {}, col {}",
                                link.line,
                                link.column
                            ),
                            12.,
                            p.muted,
                        )),
                );
            if link.domain_mismatch {
                block = block.child(label(
                    tr(
                        "표시한 주소와 실제 목적지의 도메인이 다릅니다.",
                        "Displayed and target domains differ.",
                    ),
                    13.,
                    p.orange,
                ));
            } else if link.domain_comparison_unavailable {
                block = block.child(label(
                    tr(
                        "도메인 일치 여부를 확인할 수 없습니다.",
                        "Cannot verify domain match.",
                    ),
                    13.,
                    p.orange,
                ));
            }
            for (id, title, value) in [
                ("display", tr("표시 문구", "Link text"), &link.display),
                ("target", tr("목적지 주소", "Target URL"), &link.target),
            ] {
                block = block.child(
                    row()
                        .items_start()
                        .gap(px(10.))
                        .child(label(title, 13., p.muted).w(px(80.)).flex_shrink_0())
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .line_height(px(20.))
                                .whitespace_normal()
                                .child(base::SelectableText::new(
                                    id,
                                    if value.is_empty() {
                                        tr("(없음)", "(none)").into()
                                    } else {
                                        value.clone()
                                    },
                                )),
                        ),
                );
            }
            block = block.child(
                row()
                    .gap(px(14.))
                    .child(spacer())
                    .child(p.link(
                        tr("주소 복사", "Copy URL"),
                        Cmd::Copy(link.target.clone()),
                        cx,
                    ))
                    .child(p.link(
                        tr("같은 URL 검색", "Find same URL"),
                        Cmd::Run(Op::Trace(InvestigationKey {
                            kind: "Url".into(),
                            value: link.key.clone(),
                        })),
                        cx,
                    )),
            );
            body = body.child(block);
        }
        if html.link_count > html.links.len() {
            body = body.child(label(
                tr(
                    "처음 64개만 표시합니다. 조사 단서에서 전체 목록을 확인하세요.",
                    "Showing the first 64. See Indicators for the full list.",
                ),
                13.,
                p.muted,
            ));
        }
        body
    }
}
