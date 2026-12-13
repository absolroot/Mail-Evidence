use super::*;
use BatchAction::*;
use forensic_locale::tr;

#[derive(Clone, Copy)]
pub(crate) enum BatchAction {
    Show,
    Selection(bool),
    Back,
    Focus,
    Choose,
    Kind(&'static str),
    Run,
    Reveal,
}
pub(crate) struct Batch {
    pub(crate) input: Entity<InputState>,
    kind: &'static str,
}

fn formats() -> [(&'static str, &'static str, &'static str); 4] {
    [
        (
            "csv",
            "CSV",
            tr(
                "검색 결과를 한 파일에 목록 순서대로 저장합니다.",
                "Save results in list order in a single file.",
            ),
        ),
        (
            "messages",
            tr("원본 메일", "Original mail"),
            tr(
                "메일마다 원본 바이트를 별도 파일로 저장합니다. 원본을 읽을 수 없는 메일이 있으면 저장하지 않습니다.",
                "Save each message as a separate file. Export stops if any source is unreadable.",
            ),
        ),
        (
            "pst",
            tr("PST 근거", "PST evidence"),
            tr(
                "결과가 모두 PST 메일일 때 메일 정보와 첨부 목록, 확인 가능한 전송 헤더를 저장합니다.",
                "For PST-only results, save message details, attachment lists and available transport headers.",
            ),
        ),
        (
            "ost",
            tr("OST 근거", "OST evidence"),
            tr(
                "결과가 모두 OST 메일일 때 메일 정보와 첨부 목록, 확인 가능한 전송 헤더를 저장합니다.",
                "For OST-only results, save message details, attachment lists and available transport headers.",
            ),
        ),
    ]
}

impl Desktop {
    pub(crate) fn manage_batch(
        &mut self,
        action: BatchAction,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(action, Show | Selection(_)) {
            if self.settings
                || self.product != Product::Mail
                || !self.case.as_ref().is_some_and(|c| {
                    c.view.messages.is_some()
                        && c.view.count() > 0
                        && match action {
                            Selection(true) => c.view.file().is_some(),
                            Selection(false) => c.view.message().is_some(),
                            _ => c.view.parent.is_none() || c.view.query.exact.is_some(),
                        }
                })
            {
                return;
            }
            let path = self
                .output_folder(cx)
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            self.batch = Some(Batch {
                input: cx.new(|cx| {
                    InputState::new(w, cx)
                        .placeholder(tr("저장할 폴더 경로", "Export folder path"))
                        .default_value(path)
                }),
                kind: match action {
                    Selection(true) => "attachment",
                    Selection(false) => "one-csv",
                    _ => "csv",
                },
            });
            self.message.clear();
            w.focus(&self.focus, cx);
            return;
        }
        let Some(state) = &mut self.batch else { return };
        let result = self.case.as_ref().and_then(|c| c.view.exported.as_ref());
        if result.is_some() && !matches!(action, Back | Reveal) {
            return;
        }
        self.message.clear();
        match action {
            Back => {
                self.batch = None;
                if let Some(case) = &mut self.case {
                    case.view.exported = None;
                }
                w.focus(&self.focus, cx);
            }
            Reveal => {
                if let Some(r) = result {
                    cx.reveal_path(&r.package_directory.join("manifest.json"));
                }
            }
            Focus => state.input.update(cx, |i, cx| {
                i.focus(w, cx);
                i.select_all(w, cx);
            }),
            Kind(kind) => state.kind = kind,
            Choose | Run => {
                let folder = PathBuf::from(locations::pasted(&state.input.read(cx).value()));
                if matches!(action, Run) {
                    let kind = state.kind;
                    self.work(Some(Op::ExportResults(folder, kind)), w, cx);
                } else {
                    let mut dialog = rfd::FileDialog::new()
                        .set_parent(&*w)
                        .set_title(tr("검색 결과를 저장할 폴더 선택", "Choose export folder"));
                    if folder.is_dir() {
                        dialog = dialog.set_directory(folder);
                    }
                    if let Some(path) = dialog.pick_folder() {
                        state.input.update(cx, |i, cx| {
                            i.set_value(path.to_string_lossy().into_owned(), w, cx)
                        });
                    }
                }
            }
            Show | Selection(_) => {}
        }
    }

    pub(super) fn render_batch(&self, form: &Batch, p: Palette, cx: &Context<Self>) -> Div {
        let v = self.view();
        let q = &v.query;
        let busy = self.busy.is_some();
        let single = form.kind.starts_with("one-") || form.kind == "attachment";
        let message = v.message();
        let attachment = form.kind == "attachment";
        let options = if attachment {
            vec![(
                "attachment",
                tr("첨부 파일", "Attachment"),
                tr(
                    "첨부 파일과 SHA-256 검증 기록을 저장합니다.",
                    "Save attachment bytes and SHA-256 manifest.",
                ),
            )]
        } else if single {
            let mut rows = vec![(
                "one-csv",
                "CSV",
                tr(
                    "선택한 메일의 정보만 저장합니다.",
                    "Save only the selected message details.",
                ),
            )];
            if let Some(m) = message {
                let index = match m.format.as_str() {
                    "Pst" => Some(2),
                    "Ost" => Some(3),
                    _ if m.can_read_message => Some(1),
                    _ => None,
                };
                if let Some(i) = index {
                    rows.push((
                        "one-message",
                        formats()[i].1,
                        tr(
                            "선택한 메일의 근거와 검증 기록을 저장합니다.",
                            "Save selected message evidence and manifest.",
                        ),
                    ));
                }
            }
            rows
        } else {
            formats().to_vec()
        };
        let (.., name, description) = options
            .iter()
            .copied()
            .find(|f| f.0 == form.kind)
            .unwrap_or(formats()[0]);
        let mut main = col()
            .flex_shrink_0()
            .gap(px(12.))
            .child(
                row()
                    .h(px(40.))
                    .child(bold(
                        if v.exported.is_some() {
                            tr("저장과 검증을 마쳤습니다", "Saved and verified")
                        } else {
                            if attachment {
                                tr("첨부 근거 저장", "Export attachment evidence")
                            } else if single {
                                tr("선택한 메일 저장", "Export selected message")
                            } else {
                                tr("검색 결과 일괄 저장", "Export results")
                            }
                        },
                        20.,
                        p.ink,
                    ))
                    .child(spacer())
                    .child(bold(
                        forensic_locale::ui_format!(
                            "전체 {}건",
                            "{} total",
                            if single { 1 } else { v.count() }
                        ),
                        14.,
                        p.accent,
                    )),
            )
            .child(p.rule());
        let mut foot = row().h(px(50.)).flex_shrink_0().gap(px(12.));
        if !busy {
            foot = foot.child(p.link(
                tr("←  검색 결과로 돌아가기", "←  Back to results"),
                Cmd::Batch(Back),
                cx,
            ));
        }
        foot = foot.child(spacer());
        if let Some(r) = &v.exported {
            main = main
                .child(p.field(
                    tr("저장 형식", "Format"),
                    forensic_locale::ui_format!(
                        "{name}  ·  메일 {}건",
                        "{name}  ·  Messages ({})",
                        r.messages
                    ),
                    cx,
                ))
                .child(p.field(
                    tr("저장한 파일", "Saved files"),
                    forensic_locale::ui_format!(
                        "{}개 및 manifest.json",
                        "{} plus manifest.json",
                        r.files
                    ),
                    cx,
                ))
                .child(
                    row()
                        .gap(px(FIELD_GAP))
                        .items_start()
                        .child(
                            label(tr("저장 위치", "Location"), 13., p.muted)
                                .w(px(FIELD_LABEL))
                                .flex_shrink_0(),
                        )
                        .child(
                            col()
                                .flex_1()
                                .min_w_0()
                                .whitespace_normal()
                                .line_height(px(20.))
                                .child(base::SelectableText::new(
                                    "saved-parent",
                                    r.package_directory
                                        .parent()
                                        .unwrap_or(&r.package_directory)
                                        .to_string_lossy()
                                        .into_owned(),
                                ))
                                .child(base::SelectableText::new(
                                    "saved-leaf",
                                    r.package_directory
                                        .file_name()
                                        .unwrap_or_default()
                                        .to_string_lossy()
                                        .into_owned(),
                                )),
                        )
                        .child(
                            p.button(
                                "copy",
                                "",
                                false,
                                Cmd::Copy(r.package_directory.to_string_lossy().into_owned()),
                                cx,
                            )
                            .aria_label(tr("저장 폴더 전체 경로 복사", "Copy full folder path")),
                        ),
                )
                .child(p.field(tr("작업 ID", "Job ID"), &r.job_id, cx))
                .child(p.notice(
                    "check",
                    tr("파일 검증 완료", "Files verified"),
                    tr(
                        "저장 목록과 각 파일의 크기 및 SHA-256을 대조했습니다.",
                        "Checked each size and SHA-256 against the manifest.",
                    ),
                ));
            foot = foot.child(p.button(
                "folder-open",
                tr("저장 폴더 열기", "Open folder"),
                true,
                Cmd::Batch(Reveal),
                cx,
            ));
        } else {
            if single {
                if let Some(m) = message {
                    main = main.child(p.field(tr("제목", "Subject"), &m.name, cx));
                }
                if attachment && let Some(a) = v.file() {
                    main = main.child(p.field(tr("첨부 파일", "Attachment"), &a.name, cx));
                }
            } else {
                let scope = if let Some(key) = &q.exact {
                    forensic_locale::ui_format!("{} 일치", "{} match", key.label())
                } else if q.bookmarks {
                    tr("북마크", "Bookmarks").into()
                } else if q.anomalies {
                    tr("이상 징후가 있는 메일", "Flagged messages").into()
                } else {
                    tr("검색 결과", "Results").into()
                };
                main = main.child(p.field(
                    tr("저장 범위", "Scope"),
                    forensic_locale::ui_format!("{scope}  ·  모든 페이지", "{scope}  ·  All pages"),
                    cx,
                ));
                if let Some(key) = &q.exact {
                    main = main.child(p.field(tr("검색한 단서", "Indicator"), &key.value, cx));
                } else if !q.text.is_empty() {
                    main = main.child(p.field(tr("검색어", "Query"), &q.text, cx));
                }
                if let Some(source) = &q.source
                    && let Some(s) = self
                        .case
                        .as_ref()
                        .unwrap()
                        .info
                        .sources
                        .iter()
                        .find(|s| &s.id == source)
                {
                    main = main.child(p.field(tr("원본", "Source"), s.path.to_string_lossy(), cx));
                    if let Some(folder) = self
                        .case
                        .as_ref()
                        .unwrap()
                        .info
                        .folders
                        .iter()
                        .find(|f| f.source_id == s.id && Some(f.node_id) == q.folder)
                    {
                        main = main.child(p.field(
                            if q.include_children {
                                tr("하위 폴더 포함", "Include subfolders")
                            } else {
                                tr("선택 폴더만", "This folder only")
                            },
                            &folder.path,
                            cx,
                        ));
                    }
                }
                if q.conditions.active() {
                    main = main.child(p.field(
                        tr("적용한 조건", "Filters"),
                        criteria::description(q),
                        cx,
                    ));
                }
            }
            let choices = options
                .into_iter()
                .map(|(id, label, _)| p.tab(label, id == form.kind, Cmd::Batch(Kind(id)), cx));
            main=main.child(row().h(px(36.)).child(label(tr("저장 형식", "Format"),13.,p.muted).w(px(FIELD_LABEL))).children(choices))
                .child(label(description,13.,p.muted).ml(px(FIELD_LABEL+FIELD_GAP)))
                .child(p.rule())
                .child(row().gap(px(8.)).child(spacer().child(intake::path_line(p,tr("저장 폴더", "Export folder"),&form.input,busy,cx))).child(p.button("folder-open",tr("폴더 선택", "Browse"),false,Cmd::Batch(Choose),cx)))
                .child(label(tr("선택한 폴더 안에 새 하위 폴더를 만들고 파일 목록과 SHA-256을 manifest.json에 기록합니다.", "Creates a new subfolder and records the file list and SHA-256 hashes in manifest.json."),13.,p.muted).ml(px(FIELD_LABEL+FIELD_GAP)));
            if self.message == tr("복사했습니다.", "Copied.") {
                foot = foot.child(label(&self.message, 12., p.accent));
            } else if !self.message.is_empty() {
                main = main.child(p.validation(&self.message));
            }
            foot = if busy {
                foot.child(label(
                    tr(
                        "파일을 저장하고 검증하는 중입니다…",
                        "Saving and verifying files…",
                    ),
                    13.,
                    p.accent,
                ))
            } else {
                foot.child(p.button(
                    "download",
                    &forensic_locale::ui_format!("{name} 저장", "Save {name}"),
                    true,
                    Cmd::Batch(Run),
                    cx,
                ))
            };
        }
        discovery::shell(self, p, cx).pt(px(10.)).child(
            p.panel()
                .flex_1()
                .min_h_0()
                .px(px(20.))
                .pt(px(12.))
                .child(
                    col()
                        .id("batch-target")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .child(main),
                )
                .child(p.rule())
                .child(foot),
        )
    }
}
