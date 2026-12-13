use super::*;
use forensic_locale::tr;
use view_logic::Origin;

impl Desktop {
    pub(crate) fn evidence_window(
        mut case: Case,
        hidden: bool,
        cx: &mut App,
    ) -> Result<(AnyWindowHandle, Entity<Self>)> {
        anyhow::ensure!(
            case.view.tab == Tab::Hex && case.view.evidence.is_some(),
            tr(
                "Hex에서 원본을 먼저 선택하세요.",
                "Select a source under Hex first."
            )
        );
        // The child owns its cursor. No navigation back into the parent's query stack.
        case.view.parent = None;
        case.view.return_to = None;
        case.view.mft_return = None;
        let bounds = Bounds::centered(None, size(px(900.), px(746.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(820.), px(500.))),
            focus: !hidden,
            show: !hidden,
            ..forensic_ui::caption::options()
        };
        gpui_kit::open_window(options, cx, move |w, cx| {
            cx.new(|cx| Desktop::create(Product::Ntfs, vec![], Some(case), w, cx))
        })
    }

    pub(crate) fn evidence_key(&mut self, k: &Keystroke, w: &mut Window, cx: &mut Context<Self>) {
        let cmd = match k.key.as_str() {
            "escape" if base::TextSelection::has_selection(w, cx) => {
                base::TextSelection::clear(w, cx);
                cx.stop_propagation();
                return;
            }
            "escape" => Cmd::Quit,
            "g" if k.modifiers.control => Cmd::FocusJump,
            "c" if k.modifiers.control && !self.jump.read(cx).focus_handle(cx).is_focused(w) => {
                let picked = base::TextSelection::selected_text(w, cx);
                Cmd::Copy(if picked.is_empty() {
                    self.view().evidence.as_ref().unwrap().hex()
                } else {
                    picked
                })
            }
            "tab" => {
                if k.modifiers.shift {
                    w.focus_prev(cx);
                } else {
                    w.focus_next(cx);
                }
                cx.stop_propagation();
                return;
            }
            _ => return,
        };
        self.command(cmd, w, cx);
        cx.stop_propagation();
    }

    pub(super) fn evidence_workspace(&self, p: Palette, width: f32, cx: &Context<Self>) -> Div {
        let case = self.case.as_ref().unwrap();
        let v = &case.view;
        let e = v.evidence.as_ref().unwrap();
        let sha = match &e.origin {
            Origin::Mft { sha256, .. } | Origin::Source { sha256 } => sha256.as_str(),
            _ => "",
        };
        let source = case.info.sources.iter().find(|s| s.sha256 == sha);
        let file = if let Some(r) = v.mft_row() {
            r.name().to_owned()
        } else if matches!(e.origin, Origin::Mft { .. }) {
            tr(
                "$MFT  ·  상위 폴더의 이름 속성",
                "$MFT  ·  Parent folder name attribute",
            )
            .to_owned()
        } else {
            v.record().map(|r| r.name().to_owned()).unwrap_or_default()
        };
        let mut body = col()
            .gap(px(8.))
            .flex_shrink_0()
            .child(self.hex(p, width - 64., cx));
        if let Some(s) = source {
            body = body
                .child(p.rule())
                .child(p.field(tr("원본 경로", "Source path"), s.path.to_string_lossy(), cx))
                .child(p.digest(0, sha, width < 860., cx));
        }
        discovery::shell(self, p, cx)
            .child(
                row()
                    .h(px(42.))
                    .gap(px(12.))
                    .flex_shrink_0()
                    .child(bold(tr("원본 Hex", "Source hex"), 15., p.ink))
                    .child(spacer().child(crate::readout::Readout {
                        id: "evidence-name",
                        text: file,
                        color: p.ink,
                        accent: p.accent,
                    }))
                    .when(self.message == tr("복사했습니다.", "Copied."), |s| {
                        s.child(label(&self.message, 12., p.accent))
                    })
                    .child(icon("lock", p.muted))
                    .child(label(tr("읽기 전용", "Read only"), 12., p.muted)),
            )
            .child(
                p.panel().flex_1().min_h_0().child(
                    col()
                        .id("independent-hex")
                        .flex_1()
                        .min_h_0()
                        .p(px(PANEL_INSET))
                        .track_scroll(&self.details)
                        .overflow_y_scroll()
                        .child(body)
                        .vertical_scrollbar(&self.details),
                ),
            )
    }
}
