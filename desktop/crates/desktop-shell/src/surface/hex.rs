use super::*;
use forensic_locale::tr;
use gpui_kit::component::{Sizable, input::Input, tooltip::Tooltip};
fn first_visible(cursor: usize, length: usize, cols: usize, rows: usize) -> usize {
    let row = cursor / cols;
    let end = cursor.saturating_add(length).div_ceil(cols);
    // Keep the entire selected field in the grid when it fits, even near EOF.
    row.saturating_sub(4).max(end.saturating_sub(rows).min(row)) * cols
}
impl Desktop {
    pub(super) fn byte_grid(
        &self,
        e: &view_logic::Evidence,
        p: Palette,
        width: f32,
        cx: &Context<Self>,
    ) -> (Div, usize, usize, usize) {
        let addr = if e.base.saturating_add(e.bytes.len() as u64) > u32::MAX as u64 {
            125.
        } else {
            84.
        };
        let remaining = width - addr - 36.;
        let cols = if remaining >= 480. {
            16
        } else if remaining >= 240. {
            8
        } else {
            4
        };
        let rows = if self.logs.is_some() {
            e.bytes.len().div_ceil(cols).max(1)
        } else if width < 490. {
            7
        } else {
            10
        };
        let first = first_visible(e.cursor, e.length, cols, rows);
        let last = (first + cols * rows).min(e.bytes.len());
        let mut grid = col()
            .bg(rgb(p.tint))
            .border_1()
            .border_color(rgb(p.rule))
            .rounded(px(6.))
            .p(px(9.))
            .flex_shrink_0();
        let show_ascii = remaining >= (cols * 30) as f32;
        let mut header = row()
            .h(px(24.))
            .child(mono("Offset", 12., p.muted).w(px(addr)));
        for i in 0..cols {
            header = header.child(
                mono(format!("{i:02X}"), 12., p.muted)
                    .w(px(22.))
                    .text_center(),
            );
        }
        if show_ascii {
            header = header.child(mono("ASCII", 12., p.muted).ml(px(12.)));
        }
        grid = grid.child(header).child(p.rule());
        for line in (first..last).step_by(cols) {
            let mut r = row()
                .h(px(23.))
                .child(mono(format!("{:08X}", e.base + line as u64), 12., p.muted).w(px(addr)));
            let mut chars = row().ml(px(12.));
            for offset in line..line + cols {
                if let Some(b) = e.bytes.get(offset) {
                    let selected = (e.cursor..e.cursor + e.length).contains(&offset);
                    let active = e.cursor == offset;
                    let color = if active {
                        p.on
                    } else if selected {
                        p.accent
                    } else {
                        p.ink
                    };
                    let bg = if active {
                        p.accent
                    } else if selected {
                        p.sel
                    } else {
                        p.tint
                    };
                    let cell = mono(format!("{b:02X}"), 12., color)
                        .w(px(22.))
                        .text_center()
                        .bg(rgb(bg))
                        .hover(move |s| s.bg(rgb(p.raised)).text_color(rgb(p.accent)));
                    r = r.child(click(cell, ("hex", offset), Cmd::Byte(offset), cx));
                    let character = mono(
                        if b.is_ascii_graphic() || *b == 32 {
                            *b as char
                        } else {
                            '.'
                        },
                        12.,
                        color,
                    )
                    .w(px(8.))
                    .bg(rgb(bg));
                    chars = chars.child(click(character, ("char", offset), Cmd::Byte(offset), cx));
                } else {
                    r = r.child(div().w(px(22.)));
                }
            }
            if show_ascii {
                r = r.child(chars);
            }
            grid = grid.child(r);
        }
        (grid, first, last, cols)
    }

    pub(super) fn hex(&self, p: Palette, width: f32, cx: &Context<Self>) -> Div {
        let v = self.view();
        let Some(e) = v.evidence.as_ref() else {
            return col().child(label(
                tr("표시할 바이트가 없습니다.", "No bytes to display."),
                13.,
                p.muted,
            ));
        };
        let (grid, first, last, cols) = self.byte_grid(e, p, width, cx);
        let raw = v
            .message()
            .filter(|_| matches!(e.origin, view_logic::Origin::Source { .. }));
        let mft = matches!(e.origin, view_logic::Origin::Mft { .. });
        let property = if let view_logic::Origin::Property {
            locator, length, ..
        } = &e.origin
        {
            Some((locator, *length))
        } else {
            None
        };
        let origin = if let Some((locator, _)) = property {
            forensic_locale::ui_format!(
                "{}  /  속성 내부  /  {locator}",
                "{}  /  Within property  /  {locator}",
                v.message().unwrap().format.to_ascii_uppercase()
            )
        } else if mft {
            format!("$MFT  /  FILE 0x{:X}", e.base)
        } else if let Some(m) = raw {
            let name = self
                .case
                .as_ref()
                .and_then(|c| c.info.sources.iter().find(|s| s.id == m.source))
                .and_then(|s| s.path.file_name()?.to_str())
                .unwrap_or(tr("원본", "Source"));
            forensic_locale::ui_format!(
                "{name}    /    {} 원본",
                "{name}    /    {} source",
                m.format.to_ascii_uppercase()
            )
        } else if let Some(r) = v.record() {
            if width < 410. {
                forensic_locale::ui_format!(
                    "$J  /  0x{:X}  /  {} 바이트",
                    "$J  /  0x{:X}  /  {} bytes",
                    e.base,
                    r.size
                )
            } else {
                forensic_locale::ui_format!(
                    "$J    /    0x{:X}    /    {} 바이트",
                    "$J    /    0x{:X}    /    {} bytes",
                    e.base,
                    r.size
                )
            }
        } else {
            forensic_locale::ui_format!(
                "디코딩한 첨부 파일    /    {}",
                "Decoded attachment    /    {}",
                v.file().map(|a| a.name.as_str()).unwrap_or_default()
            )
        };
        let (start, end) = if let Some((_, length)) = property {
            (0, length.saturating_sub(1))
        } else if mft {
            (e.base, e.base + e.bytes.len() as u64 - 1)
        } else if let Some(span) = raw.and_then(|m| m.original.as_ref()) {
            (span.offset, span.offset + span.length - 1)
        } else if let Some(r) = v.record() {
            (r.pos, r.pos + r.size as u64 - 1)
        } else {
            (
                0,
                v.file()
                    .and_then(|a| a.size)
                    .unwrap_or(e.base + e.bytes.len() as u64)
                    .saturating_sub(1),
            )
        };
        let mut navigation = row()
            .gap(px(6.))
            .h(px(32.))
            .flex_shrink_0()
            .child(
                row()
                    .flex_1()
                    .h(px(FIELD_HEIGHT))
                    .px(px(6.))
                    .bg(rgb(p.tint))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(rgb(p.rule))
                    .child(
                        Input::new(&self.jump)
                            .small()
                            .appearance(false)
                            .bordered(false),
                    ),
            )
            .child(p.button("", tr("이동", "Go"), false, Cmd::Jump, cx))
            .when(self.product == Product::Ntfs && !self.detached, |s| {
                s.child(p.button("external-link", "", false, Cmd::Detach, cx))
            });
        if first > 0 || e.base > start {
            navigation = navigation.child(
                p.button(
                    "chevron-left",
                    "",
                    false,
                    Cmd::Run(Op::Jump(
                        e.offset()
                            .saturating_sub((cols * if width < 490. { 3 } else { 6 }) as u64)
                            .max(start),
                        1,
                    )),
                    cx,
                ),
            );
        }
        if e.base + last as u64 <= end {
            navigation = navigation.child(p.button(
                "chevron-right",
                "",
                false,
                Cmd::Run(Op::Jump(e.base + last as u64, 1)),
                cx,
            ));
        }
        let out = col()
            .gap(px(8.))
            .flex_shrink_0()
            .child(
                row()
                    .gap(px(6.))
                    .child(
                        bold(&origin, 13., p.ink)
                            .flex_1()
                            .min_w_0()
                            .id("hex-source-title")
                            .tooltip(move |w, cx| {
                                Tooltip::new(origin.clone()).max_w(px(560.)).build(w, cx)
                            }),
                    )
                    .child(p.button(
                        "copy",
                        if width < 410. {
                            tr("선택 복사", "Copy bytes")
                        } else {
                            tr("선택 복사", "Copy selection")
                        },
                        false,
                        Cmd::Copy(e.hex()),
                        cx,
                    )),
            )
            .when(!self.detached && mft && v.mft_return.is_some(), |s| {
                s.child(p.link(
                    tr("←  저널 기록으로 돌아가기", "←  Back to journal"),
                    Cmd::Run(Op::Back),
                    cx,
                ))
                .child(label(
                    tr(
                        "$FILE_NAME 속성 시작  ·  디스크에 기록된 바이트",
                        "$FILE_NAME start  ·  Bytes on disk",
                    ),
                    12.,
                    p.muted,
                ))
            })
            .child(navigation)
            .when(self.invalid == Some(Invalid::Offset), |s| {
                s.child(p.validation(&self.message))
            })
            .child(label(
                forensic_locale::ui_format!(
                    "이동 범위  0x{start:X}–0x{end:X}     ·     Ctrl+G",
                    "Range  0x{start:X}–0x{end:X}     ·     Ctrl+G"
                ),
                12.,
                p.muted,
            ))
            .child(grid);
        let field = if mft {
            None
        } else {
            v.record().and_then(|r| r.field_at(e))
        };
        let mut facts = col().flex_shrink_0();
        let cursor = p.field(
            tr("커서 위치", "Cursor offset"),
            format!("0x{:X}", e.offset()),
            cx,
        );
        let byte = p.field(
            tr("커서 값", "Cursor byte"),
            format!("0x{:02X}", e.bytes[e.cursor]),
            cx,
        );
        let selection = p.field(
            tr("선택 범위", "Selection"),
            forensic_locale::ui_format!("{} 바이트", "{} bytes", e.length),
            cx,
        );
        let length = field.map(|(_, _, n)| {
            p.field(
                tr("필드 길이", "Field size"),
                forensic_locale::ui_format!("{n} 바이트", "{n} bytes"),
                cx,
            )
        });
        if width >= 560. {
            let pair = |first: Stateful<Div>, second: Option<Stateful<Div>>| {
                row()
                    .h(px(FIELD_HEIGHT))
                    .flex_shrink_0()
                    .gap(px(16.))
                    .child(spacer().child(first))
                    .child(spacer().children(second))
            };
            facts = facts
                .child(pair(cursor, Some(byte)))
                .child(pair(selection, length));
        } else {
            facts = facts
                .child(cursor)
                .child(byte)
                .child(selection)
                .children(length);
        }
        if let Some((field, at, n)) = field {
            facts = facts.child(p.field_link(
                tr("필드", "Field"),
                field,
                Cmd::Run(Op::Jump(at, n)),
                cx,
            ));
            if let Some(r) = v.record()
                && field == "FileName"
            {
                facts = facts.child(p.field(tr("해석값", "Value"), r.name(), cx));
            }
        } else if raw.is_none()
            && property.is_none()
            && v.message().is_some()
            && let Some(f) = v.finding()
            && f.attachment.as_ref() == v.file().map(|a| &a.id)
            && f.offset == Some(e.offset())
            && f.length_comparison.is_some()
            && let Ok(bytes) = e.selected().try_into()
        {
            facts = facts.child(p.field(
                tr("길이 (Big Endian)", "Length (big endian)"),
                forensic_locale::ui_format!("{} 바이트", "{} bytes", u32::from_be_bytes(bytes)),
                cx,
            ));
        }
        out.child(facts)
    }
}

#[cfg(test)]
mod tests {
    use super::first_visible;
    #[test]
    fn keep_the_name_and_cursor_visible() {
        assert_eq!(first_visible(60, 34, 16, 10), 0);
        assert_eq!(first_visible(60, 34, 8, 7), 40);
        for cols in [4, 8, 16] {
            for point in 0..128 {
                for length in [1, 4, 9, 32, 34, 45, 96, 8192] {
                    let base = first_visible(point, length, cols, 7);
                    assert!(base <= point && point < base + cols * 7);
                    if length + point % cols <= cols * 7 {
                        assert!(point + length <= base + cols * 7);
                    }
                }
            }
        }
    }
}
