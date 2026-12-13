use super::*;
use crate::readout::Readout;
use forensic_locale::tr;
use view_logic::ChangePair;

impl Desktop {
    pub(super) fn comparison(
        &self,
        pair: &ChangePair,
        p: Palette,
        width: f32,
        cx: &Context<Self>,
    ) -> Div {
        let v = self.view();
        let (index, side) = v.active;
        let field = &pair.fields[index];
        let titles = [tr("변경 전", "Before"), tr("변경 후", "After")];
        if v.tab == Tab::Hex {
            return p.panel().flex_1().child(
                col()
                    .id("side-evidence")
                    .overflow_y_scroll()
                    .track_scroll(&self.details)
                    .flex_1()
                    .p(px(16.))
                    .gap(px(12.))
                    .child(
                        row()
                            .gap(px(16.))
                            .child(p.link(
                                tr("←  비교 표로 돌아가기", "←  Back to comparison"),
                                Cmd::Run(Op::Back),
                                cx,
                            ))
                            .child(
                                bold(
                                    format!(
                                        "{}   ·   USN {}   ·   {}",
                                        titles[side],
                                        pair.records[side].usn,
                                        pair.records[side].name()
                                    ),
                                    15.,
                                    p.ink,
                                )
                                .flex_1(),
                            ),
                    )
                    .child(self.hex(p, width - 60., cx))
                    .vertical_scrollbar(&self.details),
            );
        }
        let mut sides = row().gap(px(12.)).items_start().flex_shrink_0();
        for (i, r) in pair.records.iter().enumerate() {
            let mut body = col()
                .id(("change-side", i))
                .gap(px(3.))
                .flex_1()
                .p(px(12.))
                .rounded(px(6.))
                .bg(rgb(p.band))
                .child(
                    row()
                        .gap(px(10.))
                        .child(bold(titles[i], 14., p.ink))
                        .child(mono(format!("USN {}", r.usn), 12., p.muted))
                        .child(spacer())
                        .child(label(format!("{} UTC", r.date()), 12., p.muted)),
                )
                .child(p.field(tr("경로", "Path"), r.path(), cx))
                .child(
                    p.field(
                        tr("경로 근거", "Path basis"),
                        std::iter::once(r.resolved.basis.to_string())
                            .chain(r.resolved.notes.iter().map(ToString::to_string))
                            .collect::<Vec<_>>()
                            .join("  ·  "),
                        cx,
                    ),
                )
                .child(p.rule());
            if let Some(e) = pair.selected(index, i) {
                let n = if width >= 1120. { 16 } else { 8 };
                let mut bytes = col().h(px(61.)).gap(px(1.)).pt(px(3.)).flex_shrink_0();
                for (line, chunk) in e.selected().chunks(n).take(3).enumerate() {
                    let text = chunk
                        .iter()
                        .map(|b| format!("{b:02X}"))
                        .collect::<Vec<_>>()
                        .join(" ");
                    bytes = bytes.child(
                        row()
                            .gap(px(10.))
                            .child(
                                mono(
                                    format!("{:08X}", e.offset() + (line * n) as u64),
                                    12.,
                                    p.muted,
                                )
                                .w(px(92.)),
                            )
                            .child(mono(text, 12., p.accent)),
                    );
                }
                body = body
                    .child(
                        row()
                            .gap(px(8.))
                            .h(px(28.))
                            .child(bold(
                                forensic_locale::ui_format!(
                                    "$J   ·   {} 바이트",
                                    "$J   ·   {} bytes",
                                    e.length
                                ),
                                13.,
                                p.ink,
                            ))
                            .when(e.length > 3 * n, |s| {
                                s.child(label(
                                    forensic_locale::ui_format!(
                                        "앞 {}바이트",
                                        "First {} bytes",
                                        3 * n
                                    ),
                                    12.,
                                    p.muted,
                                ))
                            })
                            .child(spacer())
                            .child(p.link(
                                if i == 0 {
                                    tr("변경 전 원본 열기", "Open earlier source")
                                } else {
                                    tr("변경 후 원본 열기", "Open later source")
                                },
                                Cmd::Run(Op::OpenSide(i)),
                                cx,
                            )),
                    )
                    .child(bytes);
            } else {
                body = body.child(label(
                    tr(
                        "이 원본에 확인 가능한 필드 범위가 없습니다.",
                        "No known field ranges in this source.",
                    ),
                    13.,
                    p.muted,
                ));
            }
            sides = sides.child(body);
        }
        let field_width = if width < 970. { 188. } else { 223. };
        let mut fields = col()
            .id("comparison-fields")
            .flex_1()
            .track_scroll(&self.list)
            .overflow_y_scroll();
        for (i, f) in pair.fields.iter().enumerate() {
            let selected = index == i;
            let mut entry = p
                .entry(selected)
                .h(px(if self.compact { ROW_DENSE } else { ROW_NORMAL }))
                .child(label(f.key, 13., p.ink).w(px(field_width)).flex_shrink_0());
            for (id, value) in ["old", "new"].into_iter().zip(&f.values) {
                entry = entry.child(
                    spacer().child(Readout {
                        id,
                        text: value
                            .clone()
                            .unwrap_or_else(|| tr("필드 없음", "Missing field").into()),
                        color: if value.is_none() { p.muted } else { p.ink },
                        accent: p.accent,
                    }),
                );
            }
            let (text, color) = match f.equal {
                Some(true) => (tr("동일", "Same"), p.muted),
                Some(false) => (tr("변경", "Changed"), p.accent),
                None => (tr("미확인", "Unknown"), p.orange),
            };
            entry = entry.child(bold(text, 12., color).w(px(60.)).flex_shrink_0());
            fields = fields.child(click(
                entry,
                ("compare-field", i),
                Cmd::Run(Op::CompareField(i)),
                cx,
            ));
        }
        p.panel()
            .flex_1()
            .child(
                row()
                    .h(px(44.))
                    .px(px(16.))
                    .gap(px(12.))
                    .flex_shrink_0()
                    .child(bold(field.key, 16., p.ink))
                    .child(label(
                        tr("필드별 원본 바이트 비교", "Compare source bytes by field"),
                        12.,
                        p.muted,
                    ))
                    .child(spacer())
                    .child(label(
                        tr(
                            "↑ ↓  필드 선택      ← →  원본 열기",
                            "↑ ↓  Select field      ← →  Open source",
                        ),
                        12.,
                        p.muted,
                    )),
            )
            .child(sides.mx(px(12.)).mb(px(12.)))
            .child(
                p.strip()
                    .child(
                        label(tr("필드", "Field"), 12., p.muted)
                            .w(px(field_width))
                            .flex_shrink_0(),
                    )
                    .child(label(tr("변경 전", "Before"), 12., p.muted).flex_1())
                    .child(label(tr("변경 후", "After"), 12., p.muted).flex_1())
                    .child(
                        label(tr("비교", "Compare"), 12., p.muted)
                            .w(px(60.))
                            .flex_shrink_0(),
                    ),
            )
            .child(fields.vertical_scrollbar(&self.list))
    }
}
