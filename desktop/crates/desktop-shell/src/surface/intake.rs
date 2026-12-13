use super::*;
use forensic_locale::tr;
use gpui_kit::component::{input::Input, tooltip::Tooltip};

pub(super) fn path_line(
    p: Palette,
    title: &'static str,
    input: &Entity<InputState>,
    busy: bool,
    cx: &App,
) -> Div {
    let full = input.read(cx).value().to_string();
    row()
        .flex_shrink_0()
        .h(px(38.))
        .gap(px(FIELD_GAP))
        .child(
            label(title, 13., p.muted)
                .w(px(FIELD_LABEL))
                .flex_shrink_0(),
        )
        .child(
            spacer()
                .id(("path-box", input.entity_id()))
                .when(!full.is_empty(), move |s| {
                    s.tooltip(move |w, cx| Tooltip::new(full.clone()).max_w(px(560.)).build(w, cx))
                })
                .child(
                    Input::new(input)
                        .aria_label(title)
                        .disabled(busy)
                        .cleanable(!busy),
                ),
        )
}

impl Desktop {
    pub(super) fn index_options(&self, p: Palette, cx: &Context<Self>) -> Div {
        use view_logic::IndexMode::*;
        let plan = self.index_plan(cx);
        let mut modes = row()
            .h(px(44.))
            .flex_shrink_0()
            .child(label(tr("색인 방식", "Index mode"), 13., p.muted).w(px(124.)));
        for (mode, name) in [
            (Auto, tr("자동", "Auto")),
            (Sequential, tr("순차", "Sequential")),
            (Parallel, tr("병렬", "Parallel")),
        ] {
            modes = modes.child(p.tab(
                name,
                plan.mode == mode,
                Cmd::Index(IndexAction::Mode(mode)),
                cx,
            ));
        }
        let mut body = col()
            .px(px(20.))
            .gap(px(12.))
            .id("index-options")
            .overflow_y_scroll()
            .flex_1()
            .child(modes)
            .child(p.rule())
            .child(
                label(
                    if plan.parallel() {
                        tr(
                            "$J와 $MFT를 함께 열 때 두 색인을 동시에 만듭니다.",
                            "Build both indexes at once when opening $J and $MFT together.",
                        )
                    } else {
                        tr(
                            "$J를 먼저 읽은 뒤 $MFT 색인을 만듭니다.",
                            "Read $J first, then index $MFT.",
                        )
                    },
                    13.,
                    p.muted,
                )
                .h(px(22.))
                .flex_shrink_0(),
            )
            .child(
                row()
                    .gap(px(10.))
                    .h(px(40.))
                    .flex_shrink_0()
                    .child(
                        path_line(
                            p,
                            tr("임시 색인 폴더", "Index folder"),
                            &self.index_folder,
                            false,
                            cx,
                        )
                        .flex_1()
                        .min_w_0(),
                    )
                    .child(p.button(
                        "folder-open",
                        tr("폴더 선택", "Browse"),
                        false,
                        Cmd::Index(IndexAction::Folder),
                        cx,
                    )),
            );
        if !self.message.is_empty() {
            body = body.child(p.validation(&self.message));
        }
        body = body
            .child(p.check(
                tr("현재 조사와 같은 원본이면 색인 재사용", "Reuse index for identical open sources"),
                self.index_reuse,
                Cmd::Index(IndexAction::Reuse),
                cx,
            ))
            .child(p.notice(
                "info",
                tr("색인 보관 범위", "Index lifetime"),
                tr("경로, 크기, SHA-256과 설정을 대조합니다. 조사를 닫으면 임시 색인이 삭제됩니다.", "Checks paths, sizes, SHA-256 and settings. Closing the case removes temporary indexes."),
            ))
            .child(p.rule());
        if let Some(case) = &self.case
            && let Some((last, reused)) = &case.index_run
        {
            let mode = if case.info.sources.len() == 1 {
                tr("단일 원본", "Single source")
            } else if last.parallel() {
                tr("병렬", "Parallel")
            } else {
                tr("순차", "Sequential")
            };
            body = body
                .child(bold(tr("현재 조사", "Current case"), 15., p.ink))
                .child(p.field(
                    tr("색인", "Index"),
                    format!(
                        "{}  ·  {mode}",
                        if *reused {
                            tr("재사용", "Reused")
                        } else {
                            tr("새로 생성", "New")
                        }
                    ),
                    cx,
                ));
            for (i, source) in case.info.sources.iter().enumerate() {
                body = body.child(p.field_at(
                    "index-input",
                    i,
                    if source.format.contains("MFT") {
                        tr("$MFT 경로", "$MFT path")
                    } else {
                        tr("$J 경로", "$J path")
                    },
                    source.path.display().to_string(),
                    cx,
                ));
            }
        }
        discovery::shell(self, p, cx)
            .child(
                row()
                    .h(px(WORKSPACE_HEIGHT))
                    .gap(px(12.))
                    .child(p.button(
                        "arrow-left",
                        tr("취소", "Cancel"),
                        false,
                        Cmd::Index(IndexAction::Close),
                        cx,
                    ))
                    .child(bold(tr("색인 옵션", "Index options"), 15., p.ink))
                    .child(spacer())
                    .child(label(tr("Esc  취소", "Esc  Cancel"), 12., p.muted)),
            )
            .child(
                p.panel().flex_1().child(body).child(p.rule()).child(
                    row()
                        .px(px(20.))
                        .h(px(54.))
                        .flex_shrink_0()
                        .child(label(
                            tr("다음 분석부터 적용됩니다.", "Applies to the next analysis."),
                            13.,
                            p.muted,
                        ))
                        .child(spacer())
                        .child(p.button(
                            "check",
                            tr("적용", "Apply"),
                            true,
                            Cmd::Index(IndexAction::Apply),
                            cx,
                        )),
                ),
            )
    }
    pub(super) fn intake(&self, p: Palette, width: f32, height: f32, cx: &Context<Self>) -> Div {
        let mail = self.product == Product::Mail;
        let working = self.busy.is_some();
        let compact = height < 530. || (height < 600. && mail);
        let header_height = if compact { 46. } else { 56. };
        let n = self
            .paths
            .iter()
            .filter(|p| !p.as_os_str().is_empty())
            .count();
        let standalone =
            !mail && self.paths.first().is_some_and(|p| p.as_os_str().is_empty()) && n == 1;
        let mut sources = col()
            .id("inputs")
            .flex_1()
            .overflow_y_scroll()
            .track_scroll(&self.sources);
        for (i, editor) in self.editors.iter().enumerate() {
            let path = self.paths.get(i).filter(|v| !v.as_os_str().is_empty());
            let linked = !mail && i == 1;
            let caption = if mail {
                tr("메일 경로", "Mail path")
            } else if linked {
                tr("$MFT 경로", "$MFT path")
            } else {
                tr("$J 경로", "$J path")
            };
            let mut item = col().flex_shrink_0().py(px(if compact { 1. } else { 7. }));
            if let Some(path) = path {
                let raw = path.to_string_lossy();
                let name = std::path::Path::new(locations::pasted(&raw))
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy();
                let found = self.discovered.contains(path);
                let kind = if self.origins.contains_key(path) {
                    tr("디스크 이미지에서 추출", "Extracted from image")
                } else if found {
                    tr("폴더에서 찾음", "Found in folder")
                } else if standalone {
                    tr("단독 조사", "Standalone")
                } else if linked {
                    tr("연결한 원본", "Linked sources")
                } else {
                    tr("직접 지정", "Manual")
                };
                item = item.child(
                    row()
                        .gap(px(8.))
                        .h(px(if compact { 25. } else { 29. }))
                        .flex_shrink_0()
                        .child(file_icon(locations::pasted(&raw)))
                        .child(bold(name.as_ref(), 14., p.ink).flex_1())
                        .child(
                            label(kind, 12., if found { p.accent } else { p.muted })
                                .flex_shrink_0(),
                        )
                        .when(!working, |r| {
                            r.child(
                                click(
                                    row()
                                        .h(px(25.))
                                        .px(px(6.))
                                        .justify_center()
                                        .rounded(px(4.))
                                        .hover(move |s| s.bg(rgb(p.hover)))
                                        .child(label(tr("제외", "Remove"), 12., p.muted)),
                                    ("remove", i),
                                    Cmd::Remove(i),
                                    cx,
                                )
                                .role(Role::Button)
                                .aria_label(forensic_locale::ui_format!(
                                    "{name} 목록에서 제외",
                                    "Remove {name} from list"
                                ))
                                .focusable()
                                .tab_index(0)
                                .focus_visible(move |s| s.bg(rgb(p.sel)))
                                .tooltip(|w, cx| {
                                    Tooltip::new(tr("목록에서 제외", "Remove from list"))
                                        .build(w, cx)
                                }),
                            )
                        }),
                );
            } else {
                let section = if mail {
                    tr("메일 원본", "Mail source")
                } else if linked {
                    tr("마스터 파일 테이블", "Master file table")
                } else {
                    if standalone {
                        tr("변경 저널 · 선택 사항", "Journal · optional")
                    } else {
                        tr("변경 저널", "Change journal")
                    }
                };
                item = item.child(
                    row()
                        .h(px(if compact { 25. } else { 29. }))
                        .flex_shrink_0()
                        .child(bold(section, 14., p.ink))
                        .child(spacer())
                        .when(mail && self.editors.len() > 1 && !working, |s| {
                            s.child(p.link(
                                tr("목록에서 제외", "Remove from list"),
                                Cmd::Remove(i),
                                cx,
                            ))
                        }),
                );
            }
            let mut line = path_line(p, caption, &editor.input, working, cx);
            if linked {
                line = line.child(
                    p.button("file", "", false, Cmd::ChooseMft, cx)
                        .aria_label(tr("$MFT 파일 선택", "Select $MFT file"))
                        .tooltip(|w, cx| {
                            Tooltip::new(tr("$MFT 파일 선택", "Select $MFT file")).build(w, cx)
                        }),
                );
            } else if !mail {
                line = line.child(
                    p.button("file", "", false, Cmd::Choose(false), cx)
                        .aria_label(tr("변경 저널 선택", "Select journal"))
                        .tooltip(|w, cx| {
                            Tooltip::new(tr("변경 저널 선택", "Select journal")).build(w, cx)
                        }),
                );
            }
            item = item.child(line);
            if let Some(path) = path
                && let Some(o) = self.origins.get(path)
            {
                item = item
                    .child(p.field_at(
                        "input-image-path",
                        i,
                        tr("볼륨 내 경로", "Volume path"),
                        o.file_path.display().to_string(),
                        cx,
                    ))
                    .child(p.field_at(
                        "input-image-id",
                        i,
                        tr("파일 참조", "File reference"),
                        o.file_reference.clone(),
                        cx,
                    ));
            }
            if !self.changed_sources
                && !working
                && let Some(path) = path
                && let Some(source) = self.case.as_ref().and_then(|c| {
                    c.info
                        .sources
                        .iter()
                        .find(|s| s.selected_path.as_ref().unwrap_or(&s.path) == path)
                })
            {
                item = item.child(p.digest(i, &source.sha256, width < 1000., cx));
            }
            if linked && path.is_some() && !standalone {
                item = item.child(p.validation(
                    tr("같은 볼륨에서 수집한 자료인지 확인하세요. 폴더 이름은 수집 시점의 값입니다.", "Check that both files came from the same volume. Folder names reflect collection time."),
                ));
            }
            sources = sources
                .child(item.id(("source-editor", i)))
                .when(i + 1 < self.editors.len(), |d| d.child(p.rule()));
        }
        if n == 0 {
            sources = sources.child(
                label(
                    if mail {
                        tr(
                            "EML, MBOX, MSG, PST, OST 파일을 여러 개 선택할 수 있습니다.",
                            "Select one or more EML, MBOX, MSG, PST or OST files.",
                        )
                    } else {
                        tr(
                            "$J와 $MFT는 각각 열거나 함께 분석할 수 있습니다.",
                            "Open $J and $MFT separately or together.",
                        )
                    },
                    13.,
                    p.muted,
                )
                .mt(px(12.))
                .flex_shrink_0(),
            );
        }
        let mut foot = row()
            .h(px(if compact { 44. } else { 54. }))
            .gap(px(10.))
            .flex_shrink_0();
        if working {
            foot = foot
                .child(icon("activity", p.accent))
                .child(bold(
                    tr("자료를 분석하고 있습니다.", "Analyzing sources."),
                    14.,
                    p.ink,
                ))
                .child(spacer())
                .child(p.button(
                    "x",
                    tr("분석 취소", "Cancel analysis"),
                    false,
                    Cmd::Cancel,
                    cx,
                ));
        } else {
            foot = foot
                .child(p.link(
                    if self.show_source_help {
                        tr("자료 위치 접기", "Hide locations")
                    } else {
                        tr("자료 위치 보기", "Show locations")
                    },
                    Cmd::SourceHelp,
                    cx,
                ))
                .child(spacer());
            if self.case.is_some() {
                foot = foot.child(p.button(
                    "arrow-left",
                    tr("조사 화면으로", "Return to case"),
                    false,
                    Cmd::Resume,
                    cx,
                ));
            }
            if n > 0 {
                foot = foot.child(p.button(
                    "check",
                    if standalone {
                        tr("$MFT 분석", "Analyze $MFT")
                    } else {
                        tr("분석 시작", "Analyze")
                    },
                    true,
                    Cmd::Open,
                    cx,
                ));
            }
        }
        let mut main = col()
            .flex_1()
            .px(px(20.))
            .child(
                row()
                    .h(px(header_height))
                    .gap(px(8.))
                    .flex_shrink_0()
                    .child(bold(
                        if mail {
                            forensic_locale::ui_format!("분석할 자료  {n}개", "Sources  ({n})")
                        } else {
                            tr("분석할 자료", "Sources").to_owned()
                        },
                        18.,
                        p.ink,
                    ))
                    .child(spacer())
                    .when(mail && !working, |s| {
                        s.child(p.link(tr("경로 추가", "Add path"), Cmd::AddPath, cx))
                    })
                    .child(p.button(
                        "file",
                        tr("파일 선택", "Select files"),
                        n == 0,
                        Cmd::Choose(false),
                        cx,
                    ))
                    .child(p.button(
                        "folder-open",
                        tr("폴더에서 찾기", "Find in folder"),
                        false,
                        Cmd::Choose(true),
                        cx,
                    ))
                    .when(working, |s| s.opacity(0.55)),
            )
            .child(p.rule())
            .child(sources.vertical_scrollbar(&self.sources));
        if !self.message.is_empty() && !self.status_note() {
            main = main.child(
                col()
                    .max_h(px(76.))
                    .id("input-error")
                    .overflow_y_scroll()
                    .flex_shrink_0()
                    .child(p.validation(&self.message)),
            );
        }
        main = main.child(p.rule()).child(
            path_line(
                p,
                tr("기본 저장 폴더", "Export folder"),
                &self.output,
                working,
                cx,
            )
            .child(p.button("folder-open", "", false, Cmd::ChooseOutput, cx))
            .my(px(if compact { 1. } else { 5. })),
        );
        if self.show_source_help {
            let message = if mail {
                tr(
                    "메일 앱에서 내보낸 파일이나 Outlook의 PST·OST를 선택하세요.",
                    "Select exported messages or Outlook PST and OST files.",
                )
            } else {
                tr(
                    r"변경 저널은 \$Extend\$UsnJrnl:$J, $MFT는 볼륨 루트에 있습니다.",
                    r"The journal is at \$Extend\$UsnJrnl:$J. Find $MFT at the volume root.",
                )
            };
            main = main.child(
                row()
                    .gap(px(8.))
                    .px(px(10.))
                    .py(px(if compact { 5. } else { 8. }))
                    .mb(px(4.))
                    .flex_shrink_0()
                    .bg(rgb(p.tint))
                    .rounded(px(5.))
                    .child(icon("info", p.muted))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(13.))
                            .line_height(px(19.))
                            .text_color(rgb(p.muted))
                            .child(message),
                    ),
            );
        }
        main = main.child(p.rule()).child(foot);
        let side = col()
            .w(px(if width < 1000. { 172. } else { 198. }))
            .flex_shrink_0()
            .h_full()
            .border_r_1()
            .border_color(rgb(p.rule))
            .child(
                row()
                    .px(px(16.))
                    .h(px(header_height))
                    .flex_shrink_0()
                    .child(bold(tr("화면 표시", "Display"), 16., p.ink)),
            )
            .child(p.rule())
            .child(div().h(px(10.)).flex_shrink_0())
            .child(
                col()
                    .px(px(12.))
                    .gap(px(6.))
                    .child(p.theme_selector(self.dark, cx))
                    .child(p.check(
                        tr("좁은 행 간격", "Compact rows"),
                        self.compact,
                        Cmd::Density,
                        cx,
                    ))
                    .when(!mail, |s| {
                        s.child(p.check(
                            tr("전체 경로 표시", "Full paths"),
                            self.full_paths,
                            Cmd::Paths,
                            cx,
                        ))
                    })
                    .when(self.allowed, |s| {
                        s.child(p.check(
                            tr("화면 전환 효과", "Transitions"),
                            self.effects,
                            Cmd::Motion,
                            cx,
                        ))
                    })
                    .when(!self.allowed, |s| {
                        s.child(
                            label(
                                tr("Windows 전환 효과 꺼짐", "Windows effects off"),
                                12.,
                                p.muted,
                            )
                            .m(px(4.)),
                        )
                    }),
            );
        let side = side
            .child(row().px(px(12.)).mt(px(8.)).child(p.button(
                "languages",
                forensic_locale::LANGUAGES[forensic_locale::current()].1,
                false,
                Cmd::Menu(3),
                cx,
            )))
            .when(mail, |s| {
                s.child(p.rule().my(px(10.)))
                    .child(row().px(px(12.)).child(p.button(
                        "file",
                        tr("디스크 이미지", "Disk image"),
                        false,
                        Cmd::Discover(crate::discovery::Find::Image),
                        cx,
                    )))
            })
            .when(!mail, |s| {
                s.child(p.rule().my(px(10.)))
                    .child(row().px(px(12.)).child(p.button(
                        "file-text",
                        tr("로그 분석·카빙", "Logs and carving"),
                        false,
                        Cmd::Logs(log_tool::Inspect::Start),
                        cx,
                    )))
                    .child(row().px(px(12.)).mt(px(6.)).child(p.button(
                        "folder-open",
                        tr("색인 옵션", "Index options"),
                        false,
                        Cmd::Index(IndexAction::Show),
                        cx,
                    )))
            });
        let side = side.child(row().px(px(12.)).mt(px(8.)).child(p.button(
            "external-link",
            tr("기존 앱 열기", "Open Classic"),
            false,
            Cmd::Classic(false),
            cx,
        )));
        p.panel().flex_row().flex_1().child(side).child(main)
    }
}
