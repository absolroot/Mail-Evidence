use super::*;
use forensic_locale::tr;
use gpui_kit::component::tooltip::Tooltip;
use view_logic::InvestigationKey;

const PAGE: usize = 50;
impl Desktop {
    pub(super) fn observation_list(&self, p: Palette, cx: &Context<Self>) -> Div {
        let v = self.view();
        let rows = v
            .observations
            .as_deref()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let start = v.observation_start;
        let end = rows.len().min(start + PAGE);
        let mut heading = row()
            .gap(px(10.))
            .h(px(34.))
            .flex_shrink_0()
            .child(bold(
                forensic_locale::ui_format!("조사 단서  {}건", "Indicators  {}", rows.len()),
                14.,
                p.ink,
            ))
            .child(spacer());
        if rows.len() > PAGE {
            heading = heading.child(label(
                forensic_locale::ui_format!("{}–{}건", "{}–{}", start + 1, end),
                12.,
                p.muted,
            ));
            if start > 0 {
                heading = heading.child(p.button(
                    "chevron-left",
                    "",
                    false,
                    Cmd::Run(Op::ObservationPage(start - PAGE)),
                    cx,
                ));
            }
            if end < rows.len() {
                heading = heading.child(p.button(
                    "chevron-right",
                    "",
                    false,
                    Cmd::Run(Op::ObservationPage(end)),
                    cx,
                ));
            }
        }
        let mut body = col().flex_shrink_0().child(heading);
        if let Some(detail) = &v.detail
            && !matches!(detail.unavailable.as_str(), "" | "None")
        {
            body = body.child(p.validation(&super::mail::limitations(&detail.unavailable)));
            if rows.is_empty() {
                return body;
            }
        }
        if rows.is_empty() {
            return body.child(label(
                tr("확인된 단서가 없습니다.", "No indicators."),
                13.,
                p.muted,
            ));
        }
        let mut table = p.detail_table().child(
            p.detail_header()
                .child(
                    label(tr("출처", "Source"), 12., p.muted).w(px(FIELD_LABEL + FIELD_GAP - 10.)),
                )
                .child(label(tr("관측한 값", "Observed value"), 12., p.muted).flex_1())
                .child(label(
                    tr("원본  /  검색", "Source  /  Search"),
                    12.,
                    p.muted,
                )),
        );
        for (i, o) in rows.iter().enumerate().take(end).skip(start) {
            let hash = o.key.as_ref().filter(|key| key.kind == "AttachmentSha256");
            let (label_text, value) = if let Some(key) = hash {
                (
                    tr("첨부 파일", "Attachments"),
                    o.value
                        .strip_suffix(&key.value)
                        .and_then(|s| s.strip_suffix(" · "))
                        .unwrap_or(&o.value),
                )
            } else {
                (o.field.as_str(), o.value.as_str())
            };
            let mut line = row()
                .gap(px(8.))
                .h(px(36.))
                .child(spacer().child(p.field_at("observation", i, label_text, value, cx)));
            if let Some(span) = &o.range {
                line = line.child(p.link(
                    &format!("0x{:X}", span.offset),
                    Cmd::Run(Op::Original(span.offset, span.length.min(65536) as usize)),
                    cx,
                ));
            } else if let Some(id) = &o.related {
                line = line.child(p.link(
                    tr("관련 메일", "Related mail"),
                    Cmd::Run(Op::Trace(InvestigationKey {
                        kind: "RecordId".into(),
                        value: id.clone(),
                    })),
                    cx,
                ));
            }
            if let Some(key) = &o.key {
                let tip = forensic_locale::ui_format!(
                    "{} 일치 검색  ·  {}",
                    "Find matching {}  ·  {}",
                    key.label(),
                    key.value
                );
                line = line.child(
                    p.button("search", "", false, Cmd::Run(Op::Trace(key.clone())), cx)
                        .aria_label(tip.clone())
                        .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx)),
                );
            } else {
                line = line.child(div().w(px(30.)).flex_shrink_0());
            }
            let mut item = col()
                .id(("clue", i))
                .px(px(PANEL_INSET))
                .flex_shrink_0()
                .child(line);
            if let Some(key) = hash {
                item = item.child(p.digest(i, &key.value, true, cx).mb(px(6.)));
            }
            if let Some(raw) = &o.raw_value
                && raw != &o.value
            {
                item = item.child(p.field_at(
                    "raw-clue",
                    i,
                    tr("기록된 원문", "Raw text"),
                    raw.as_str(),
                    cx,
                ));
            }
            if let Some(note) = &o.source_note {
                item = item.child(p.field_at(
                    "clue-origin",
                    i,
                    tr("근거", "Evidence"),
                    note.as_str(),
                    cx,
                ));
            }
            table = table.child(item).child(p.rule());
        }
        body.child(table)
    }
}
