use super::*;
use crate::discovery::{Finder, PAGE};
use forensic_locale::tr;
use gpui_kit::component::{checkbox::Checkbox, tooltip::Tooltip};

pub(super) fn shell(state: &Desktop, p: Palette, cx: &Context<Desktop>) -> Div {
    col()
        .size_full()
        .bg(rgb(p.bg))
        .text_color(rgb(p.ink))
        .font_family("Segoe UI Variable Text")
        .text_size(px(13.))
        .px(px(12.))
        .pb(px(12.))
        .track_focus(&state.focus)
        .on_key_down(cx.listener(Desktop::key))
}
fn name(path: &std::path::Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
fn action(f: Find) -> Cmd {
    Cmd::Discover(f)
}
impl Desktop {
    pub(super) fn render_review(
        &self,
        case: &Case,
        p: Palette,
        width: f32,
        cx: &Context<Self>,
    ) -> Div {
        let info = &case.info;
        let empty = case.empty_mail();
        let title = if empty {
            tr("읽은 메일이 없습니다", "No messages read")
        } else if !info.skipped.is_empty() {
            tr(
                "일부 원본을 열지 못했습니다",
                "Some sources could not be opened",
            )
        } else {
            tr("판독 문제가 있습니다", "Read errors")
        };
        let mut body = col()
            .id("review-sources")
            .flex_1()
            .px(px(18.))
            .overflow_y_scroll()
            .track_scroll(&self.review_scroll);
        for (i, skipped) in info.skipped.iter().enumerate() {
            let path = skipped.path.display().to_string();
            let reason = skipped
                .reason
                .strip_prefix(&format!("{path}: "))
                .unwrap_or(&skipped.reason);
            body = body
                .child(
                    row()
                        .h(px(38.))
                        .gap(px(8.))
                        .flex_shrink_0()
                        .child(icon("triangle-alert", p.orange))
                        .child(bold(name(&skipped.path), 14., p.ink).flex_1())
                        .child(bold(tr("제외", "Remove"), 13., p.orange)),
                )
                .child(p.field_at("skipped", i, tr("경로", "Path"), path, cx))
                .when(skipped.code.as_deref() == Some("source-read"), |b| {
                    b.child(p.field_at(
                        "skipped",
                        i,
                        tr("사유", "Reason"),
                        tr(
                            "파일을 열 수 없습니다. 경로와 읽기 권한을 확인하세요.",
                            "Cannot open the file. Check the path and read permissions.",
                        ),
                        cx,
                    ))
                })
                .child(p.field_at(
                    "skipped",
                    i,
                    if skipped.code.as_deref() == Some("source-read") {
                        tr("오류 원문", "Original error")
                    } else {
                        tr("사유", "Reason")
                    },
                    reason,
                    cx,
                ))
                .child(p.rule());
        }
        for (i, s) in info.sources.iter().enumerate() {
            let filename = name(&s.path);
            body = body
                .child(
                    row()
                        .h(px(38.))
                        .gap(px(8.))
                        .flex_shrink_0()
                        .child(file_icon(&filename))
                        .child(bold(filename, 14., p.ink).flex_1())
                        .when(s.issues > 0, |r| {
                            r.child(label(
                                forensic_locale::ui_format!(
                                    "판독 문제 {}건",
                                    "Issues ({})",
                                    s.issues
                                ),
                                13.,
                                p.orange,
                            ))
                        })
                        .child(bold(
                            forensic_locale::ui_format!("메일 {}건", "Messages ({})", s.rows),
                            13.,
                            p.ink,
                        )),
                )
                .child(p.field_at(
                    "opened",
                    i,
                    tr("경로", "Path"),
                    s.path.display().to_string(),
                    cx,
                ));
            if let Some(why) = &s.first_issue {
                body = body.child(p.field_at("opened", i, tr("첫 문제", "First issue"), why, cx));
            }
            body = body
                .child(p.digest(i, &s.sha256, width < 840., cx))
                .child(p.rule());
        }
        let mut foot = row().h(px(58.)).flex_shrink_0().gap(px(10.)).px(px(18.));
        if self.case.is_some() {
            foot = foot.child(p.button(
                "arrow-left",
                tr("기존 조사 유지", "Keep current case"),
                false,
                Cmd::Review(Review::Resume),
                cx,
            ));
        }
        if !self.message.is_empty() {
            foot = foot.child(label(&self.message, 12., p.muted));
        }
        foot = foot.child(spacer()).child(p.button(
            "",
            tr("선택 수정", "Edit selection"),
            empty,
            Cmd::Review(Review::Edit),
            cx,
        ));
        if !empty {
            foot = foot.child(p.button(
                "check",
                tr("읽은 자료로 계속", "Use readable sources"),
                true,
                Cmd::Review(Review::Use),
                cx,
            ));
        }
        shell(self, p, cx)
            .child(
                row()
                    .h(px(WORKSPACE_HEIGHT))
                    .child(bold(tr("메일 열기", "Open message"), 15., p.ink))
                    .child(spacer())
                    .child(label(
                        tr("Esc  선택 수정", "Esc  Edit selection"),
                        12.,
                        p.muted,
                    )),
            )
            .child(
                p.panel()
                    .flex_1()
                    .child(
                        row()
                            .px(px(18.))
                            .gap(px(16.))
                            .h(px(54.))
                            .flex_shrink_0()
                            .child(bold(title, 18., p.ink))
                            .child(spacer())
                            .child(label(
                                forensic_locale::ui_format!(
                                    "열림 {}개   /   제외 {}개   /   메일 {}건",
                                    "Opened {}   /   Skipped {}   /   Messages {}",
                                    info.sources.len(),
                                    info.skipped.len(),
                                    info.total
                                ),
                                13.,
                                p.muted,
                            )),
                    )
                    .child(p.rule())
                    .child(body.vertical_scrollbar(&self.review_scroll))
                    .child(p.rule())
                    .child(foot),
            )
    }
    pub(super) fn render_finder(
        &self,
        f: &Finder,
        p: Palette,
        width: f32,
        cx: &Context<Self>,
    ) -> Div {
        let busy = self.busy.is_some();
        let outlook = f.outlook.is_some();
        let mut top = row()
            .h(px(48.))
            .flex_shrink_0()
            .px(px(12.))
            .gap(px(8.))
            .child(p.tab(
                tr("폴더 지정", "Folder"),
                !outlook && !f.image,
                action(Find::Local),
                cx,
            ))
            .child(p.tab(
                tr("Outlook 저장 위치", "Outlook locations"),
                outlook,
                action(Find::Outlook),
                cx,
            ))
            .child(p.tab(
                tr("디스크 이미지", "Disk image"),
                f.image,
                action(Find::Image),
                cx,
            ))
            .child(spacer());
        if busy {
            top = top
                .child(label(
                    if f.image {
                        tr("이미지 처리 중…", "Processing image…")
                    } else {
                        tr("위치를 확인하는 중…", "Checking locations…")
                    },
                    13.,
                    p.muted,
                ))
                .child(p.button("x", tr("취소", "Cancel"), false, Cmd::Cancel, cx));
        } else {
            if f.image {
                top = top.child(p.link(
                    tr("볼륨 전체 검색", "Scan volume"),
                    action(Find::Entire),
                    cx,
                ));
            }
            if !outlook && !f.image {
                top = top.child(p.check(
                    tr("하위 폴더 포함", "Include subfolders"),
                    f.recurse,
                    action(Find::Recurse),
                    cx,
                ));
            }
            if f.outlook.as_ref().is_none_or(|o| !o.targets.is_empty()) {
                top = top.child(p.button(
                    "search",
                    if f.image {
                        tr("기본 위치 검색", "Scan defaults")
                    } else {
                        tr("찾기", "Find")
                    },
                    true,
                    action(Find::Search),
                    cx,
                ));
            }
        }
        let mut panel = p.panel().flex_1().child(top).child(p.rule());
        if let Some(loc) = &f.outlook {
            if loc.targets.is_empty() {
                panel = panel.child(p.notice(
                    "folder-open",
                    tr(
                        "Outlook 저장 위치를 찾지 못했습니다.",
                        "No Outlook locations found.",
                    ),
                    tr(
                        "폴더 지정에서 직접 경로를 입력할 수 있습니다.",
                        "Enter a path under Folder.",
                    ),
                ));
            } else {
                let mut locations = col()
                    .id("outlook-scopes")
                    .max_h(px(112.))
                    .overflow_y_scroll()
                    .flex_shrink_0();
                for i in 0..=loc.targets.len() {
                    let (path, kind) = if i == 0 {
                        (
                            forensic_locale::ui_format!(
                                "모든 위치  ({}개)",
                                "All locations  ({})",
                                loc.targets.len()
                            ),
                            "PST · OST",
                        )
                    } else {
                        let target = &loc.targets[i - 1];
                        (
                            target.path.display().to_string(),
                            if target.is_file {
                                tr("파일", "File")
                            } else if target.recurse {
                                tr("하위 폴더 포함", "Include subfolders")
                            } else {
                                tr("이 폴더만", "This folder only")
                            },
                        )
                    };
                    let active = f.scope == i.checked_sub(1);
                    locations = locations.child(
                        click(
                            p.entry(active)
                                .h(px(32.))
                                .child(icon(
                                    if active { "check" } else { "folder-open" },
                                    if active { p.accent } else { p.muted },
                                ))
                                .child(label(&path, 13., p.ink).flex_1())
                                .child(label(kind, 12., p.muted)),
                            ("scope", i),
                            action(Find::Scope(i)),
                            cx,
                        )
                        .role(Role::Button)
                        .aria_label(path.clone())
                        .focusable()
                        .tab_index(0)
                        .focus_visible(move |s| s.bg(rgb(p.hover)))
                        .tooltip(move |w, cx| Tooltip::new(path.clone()).build(w, cx)),
                    );
                }
                panel = panel.child(locations);
            }
            if loc.has_new_outlook {
                panel = panel.child(row().px(px(16.)).h(px(28.)).child(label(
                    tr(
                        "새 Outlook의 클라우드 메일은 검색 대상에서 제외됩니다.",
                        "Cloud mail in new Outlook is excluded.",
                    ),
                    12.,
                    p.muted,
                )));
            }
        } else {
            panel = panel.child(
                row()
                    .px(px(16.))
                    .h(px(54.))
                    .flex_shrink_0()
                    .gap(px(12.))
                    .child(
                        intake::path_line(
                            p,
                            if f.image {
                                tr("이미지 경로", "Image path")
                            } else {
                                tr("검색 폴더", "Search folder")
                            },
                            &f.input,
                            busy,
                            cx,
                        )
                        .flex_1()
                        .min_w_0(),
                    )
                    .when(!busy, |r| {
                        r.child(p.button(
                            if f.image { "file" } else { "folder-open" },
                            if f.image {
                                tr("파일 선택", "Select files")
                            } else {
                                tr("폴더 선택", "Browse")
                            },
                            false,
                            action(Find::Browse),
                            cx,
                        ))
                    }),
            );
        }
        if f.image {
            if let Some(d) = &f.disk {
                let mut volumes = col()
                    .id("image-volumes")
                    .flex_shrink_0()
                    .max_h(px(76.))
                    .overflow_y_scroll();
                for (i, v) in d.volumes.iter().enumerate() {
                    let title = format!(
                        "{}   ·   {}   ·   0x{:X}   ·   {} MiB",
                        d.format,
                        v.label,
                        v.offset,
                        v.length / 1048576
                    );
                    volumes = volumes.child(
                        click(
                            p.entry(d.id == v.id)
                                .h(px(35.))
                                .child(label(title, 13., p.ink).flex_1())
                                .child(label(
                                    if d.id != v.id {
                                        tr("검색", "Search")
                                    } else if d.entire {
                                        tr("볼륨 전체", "Entire volume")
                                    } else {
                                        tr("기본 위치", "Default locations")
                                    },
                                    12.,
                                    p.muted,
                                )),
                            ("mail-volume", i),
                            action(Find::Volume(i)),
                            cx,
                        )
                        .focusable()
                        .tab_index(0),
                    );
                }
                panel = panel.child(volumes);
            }
            panel = panel.child(
                row()
                    .px(px(16.))
                    .gap(px(12.))
                    .h(px(50.))
                    .flex_shrink_0()
                    .child(
                        intake::path_line(
                            p,
                            tr("추출 폴더", "Extract to"),
                            &f.destination,
                            busy,
                            cx,
                        )
                        .flex_1()
                        .min_w_0(),
                    )
                    .when(!busy, |r| {
                        r.child(p.button(
                            "folder-open",
                            tr("폴더 선택", "Browse"),
                            false,
                            action(Find::Destination),
                            cx,
                        ))
                    }),
            );
            if !self.message.is_empty() && f.scan.is_some() {
                panel = panel.child(
                    div()
                        .px(px(16.))
                        .flex_shrink_0()
                        .child(p.validation(&self.message)),
                );
            }
        }
        let mut body = col()
            .id("scan-candidates")
            .flex_1()
            .overflow_y_scroll()
            .track_scroll(&f.scroll);
        let mut foot = row().h(px(54.)).flex_shrink_0().px(px(16.)).gap(px(12.));
        if !self.message.is_empty() && f.scan.is_none() {
            body = body.child(div().px(px(16.)).child(p.validation(&self.message)));
        }
        let size = if width < 960. { 203. } else { 280. };
        if let Some(scan) = &f.scan {
            let n = scan.hits.len();
            let end = (f.start + PAGE).min(n);
            if n > 0 {
                panel = panel.child(
                    p.strip()
                        .child(label(tr("선택", "Select"), 12., p.muted).w(px(58.)))
                        .child(label(tr("파일 이름", "File name"), 12., p.muted).w(px(size)))
                        .child(label(tr("확장자", "Extension"), 12., p.muted).w(px(64.)))
                        .child(
                            label(tr("크기 (바이트)", "Size (bytes)"), 12., p.muted)
                                .w(px(94.))
                                .text_right(),
                        )
                        .child(label(tr("전체 경로", "Full path"), 12., p.muted).ml(px(8.))),
                );
            }
            if !scan.issues.is_empty() {
                body = body.child(div().px(px(12.)).flex_shrink_0().child(p.validation(
                    if f.image {
                        tr(
                            "이미지 판독 중 확인할 항목이 있습니다.",
                            "Some image data needs review.",
                        )
                    } else {
                        tr(
                            "검색하지 못한 위치가 있습니다. 경로와 읽기 권한을 확인하세요.",
                            "Could not scan some locations. Check paths and permissions.",
                        )
                    },
                )));
            }
            for (i, issue) in scan.issues.iter().enumerate() {
                body = body.child(div().px(px(12.)).flex_shrink_0().child(p.field_at(
                    "failed-folder",
                    i,
                    tr("오류 원문", "Original error"),
                    issue,
                    cx,
                )));
            }
            if n == 0 && scan.issues.is_empty() {
                body = body.child(p.notice(
                    "search",
                    tr("메일 파일을 찾지 못했습니다.", "No mail files found."),
                    if f.image {
                        tr(
                            "기본 위치 외의 폴더는 볼륨 전체 검색으로 확인할 수 있습니다.",
                            "Scan the entire volume to include other locations.",
                        )
                    } else if outlook {
                        tr("다른 저장 위치를 확인하세요.", "Check other locations.")
                    } else {
                        tr(
                            "검색 폴더와 하위 폴더 포함 여부를 확인하세요.",
                            "Check the folder and subfolder setting.",
                        )
                    },
                ));
            }
            for (i, h) in scan.hits.iter().enumerate().take(end).skip(f.start) {
                let existing = f.existing.contains(&i);
                let checked = f.checked.contains(&i);
                let file = name(&h.path);
                let path = h.path.display().to_string();
                let kind = h
                    .path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.to_uppercase())
                    .unwrap_or_else(|| tr("확인 전", "Unchecked").into());
                let mut slot = row().w(px(58.)).flex_shrink_0();
                if existing {
                    slot = slot.child(label(tr("추가됨", "Added"), 12., p.muted));
                } else {
                    slot = slot.child(
                        Checkbox::new(("file-check", i))
                            .checked(checked)
                            .accessibility_label(file.clone())
                            .tab_stop(true)
                            .tab_index(0)
                            .on_change(cx.listener(move |s, _, w, cx| {
                                s.command(action(Find::Toggle(i)), w, cx)
                            })),
                    );
                }
                let file_cell = row()
                    .w(px(size))
                    .gap(px(8.))
                    .flex_shrink_0()
                    .child(file_icon(&file))
                    .child(label(&file, 13., p.ink).flex_1());
                let file_cell = if existing {
                    file_cell.into_any_element()
                } else {
                    click(
                        file_cell,
                        ("candidate-name", i),
                        action(Find::Toggle(i)),
                        cx,
                    )
                    .into_any_element()
                };
                let line = p
                    .entry(checked)
                    .h(px(34.))
                    .id(("candidate", i))
                    .group(format!("scan-{i}"))
                    .child(slot)
                    .child(file_cell)
                    .child(label(kind, 12., p.muted).w(px(64.)).flex_shrink_0())
                    .child(
                        label(
                            h.length.map_or_else(
                                || tr("확인 불가", "Unavailable").to_owned(),
                                |v| v.to_string(),
                            ),
                            13.,
                            p.ink,
                        )
                        .w(px(94.))
                        .flex_shrink_0()
                        .text_right(),
                    )
                    .child(spacer().ml(px(8.)).child(crate::readout::Readout {
                        id: "candidate-path",
                        text: path.clone(),
                        color: p.ink,
                        accent: p.accent,
                    }))
                    .child(
                        p.button("copy", "", false, Cmd::Copy(path.clone()), cx)
                            .aria_label(tr("메일 파일 경로 복사", "Copy mail path"))
                            .opacity(0.)
                            .group_hover(format!("scan-{i}"), |s| s.opacity(1.))
                            .focus_visible(|s| s.opacity(1.)),
                    )
                    .tooltip(move |w, cx| Tooltip::new(path.clone()).max_w(px(580.)).build(w, cx));
                body = body.child(line);
            }
            foot = foot.child(label(
                forensic_locale::ui_format!(
                    "후보 {n}개   /   선택 {}개",
                    "Found {n}   /   Selected {}",
                    f.checked.len()
                ),
                13.,
                p.ink,
            ));
            if n > f.existing.len() {
                foot = foot.child(p.link(
                    if f.checked.len() + f.existing.len() == n {
                        tr("전체 해제", "Clear all")
                    } else {
                        tr("전체 선택", "Select all")
                    },
                    action(Find::All),
                    cx,
                ));
            }
            if !self.message.is_empty() && !f.image {
                foot = foot.child(label(&self.message, 12., p.muted));
            }
            foot = foot.child(spacer());
            if n > PAGE {
                if f.start > 0 {
                    foot = foot.child(p.button(
                        "chevron-left",
                        tr("이전", "Previous"),
                        false,
                        action(Find::Page(f.start - PAGE)),
                        cx,
                    ));
                }
                foot = foot.child(label(format!("{}–{end}", f.start + 1), 12., p.muted));
                if end < n {
                    foot = foot.child(p.button(
                        "chevron-right",
                        tr("다음", "Next"),
                        false,
                        action(Find::Page(end)),
                        cx,
                    ));
                }
            }
            if !f.checked.is_empty() {
                foot = foot.child(p.button(
                    "check",
                    if f.image {
                        tr("선택한 파일 추출", "Extract selected")
                    } else {
                        tr("선택한 파일 추가", "Add selected")
                    },
                    true,
                    action(Find::Add),
                    cx,
                ));
            }
        } else {
            foot = foot.child(label(
                if outlook {
                    "PST · OST"
                } else {
                    tr("메일 파일과 메일 저장소", "Mail files and stores")
                },
                13.,
                p.muted,
            ));
            if !busy
                && self.message.is_empty()
                && f.outlook.as_ref().is_none_or(|o| !o.targets.is_empty())
            {
                body = body.child(p.notice(
                    "search",
                    if f.image{tr("NTFS 볼륨에서 메일 파일 찾기", "Find mail files on an NTFS volume")}else if outlook {
                        tr("Outlook 데이터 파일 찾기", "Find Outlook data files")
                    } else {
                        tr("폴더에서 메일 파일 찾기", "Find mail files in a folder")
                    },
                    if f.image{tr("기본 위치에서는 사용자별 Outlook 폴더, 바탕 화면과 다운로드 폴더를 검색합니다. 선택한 파일과 추출 기록은 새 폴더에 저장합니다.", "Defaults include Outlook, Desktop and Downloads for each user. Selected files and the extraction log go in a new folder.")}else{tr("찾은 파일 중 선택한 항목만 원본 목록에 추가됩니다.", "Only selected files are added as sources.")},
                ));
            }
        }
        shell(self, p, cx)
            .child(
                row()
                    .h(px(WORKSPACE_HEIGHT))
                    .gap(px(14.))
                    .when(!busy, |r| {
                        r.child(p.button(
                            "arrow-left",
                            tr("돌아가기", "Back"),
                            false,
                            action(Find::Close),
                            cx,
                        ))
                    })
                    .child(bold(tr("메일 파일 찾기", "Find mail files"), 15., p.ink))
                    .child(spacer())
                    .child(label(
                        if busy {
                            tr("Esc  취소", "Esc  Cancel")
                        } else {
                            tr("Esc  돌아가기", "Esc  Back")
                        },
                        12.,
                        p.muted,
                    )),
            )
            .child(
                panel
                    .child(p.rule())
                    .child(body.vertical_scrollbar(&f.scroll))
                    .child(p.rule())
                    .child(foot),
            )
    }
}
