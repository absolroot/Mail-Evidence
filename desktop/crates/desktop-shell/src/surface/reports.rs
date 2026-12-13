use super::*;
use crate::model::Report;
use forensic_locale::tr;
use gpui_kit::component::tooltip::Tooltip;
use view_logic::PROBLEM_PAGE;

pub(crate) struct Guide {
    pub(crate) topic: usize,
    scroll: ScrollHandle,
    previous: Option<FocusHandle>,
}
impl Desktop {
    pub(crate) fn report_index(&self) -> usize {
        let Some(c) = &self.case else { return 0 };
        if let Some(report) = &c.view.report {
            return report.source;
        }
        if let Some(message) = c.view.message() {
            return c
                .info
                .sources
                .iter()
                .position(|s| s.id == message.source)
                .unwrap_or(0);
        }
        usize::from(c.view.mft_return.is_some())
    }
    pub(super) fn source_report(
        &self,
        report: &Report,
        p: Palette,
        width: f32,
        cx: &Context<Self>,
    ) -> Div {
        let case = self.case.as_ref().unwrap();
        let mail = self.product == Product::Mail;
        let info = &case.info;
        let idx = report.source;
        let current = &info.sources[idx];
        let mut sources = col()
            .id("report-sources")
            .overflow_y_scroll()
            .track_scroll(&self.list)
            .flex_1()
            .gap(px(3.))
            .p(px(8.));
        for (i, item) in info.sources.iter().enumerate() {
            let name = item
                .path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            let tip = item.path.display().to_string();
            sources = sources.child(
                click(
                    p.entry(i == idx)
                        .h(px(36.))
                        .rounded(px(4.))
                        .child(file_icon(&name))
                        .child(label(name, 13., p.ink).flex_1())
                        .when(item.issues > 0, |s| {
                            s.child(label(item.issues.to_string(), 12., p.orange))
                        }),
                    ("report-source", i),
                    Cmd::Run(Op::Report(i, 0)),
                    cx,
                )
                .role(Role::Button)
                .aria_label(tip.clone())
                .focusable()
                .tab_index(0)
                .focus_visible(move |s| s.bg(rgb(p.sel)))
                .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx)),
            );
        }
        let left = col()
            .w(px(if width < 960. { 211. } else { 260. }))
            .h_full()
            .flex_shrink_0()
            .border_r_1()
            .border_color(rgb(p.rule))
            .child(row().h(px(50.)).px(px(16.)).flex_shrink_0().child(bold(
                forensic_locale::ui_format!(
                    "연결한 원본  {}개",
                    "Linked sources  {}",
                    info.sources.len()
                ),
                15.,
                p.ink,
            )))
            .child(p.rule())
            .child(sources.vertical_scrollbar(&self.list));
        let mut body = col()
            .id(("report-body", idx))
            .flex_1()
            .track_scroll(&self.details)
            .overflow_y_scroll()
            .px(px(PANEL_INSET))
            .pb(px(14.))
            .child(
                row()
                    .gap(px(12.))
                    .h(px(50.))
                    .flex_shrink_0()
                    .child(bold(&current.format, 16., p.ink).flex_1())
                    .child(p.link(tr("자료 설명", "About sources"), Cmd::Guide(1), cx)),
            )
            .child(p.rule())
            .child(p.field(tr("경로", "Path"), current.path.display().to_string(), cx))
            .child(p.field(
                tr("파일 크기", "File size"),
                forensic_locale::ui_format!("{} 바이트", "{} bytes", current.length),
                cx,
            ))
            .child(p.digest(idx, &current.sha256, width < 1030., cx))
            .child(p.field(
                if mail {
                    tr("읽은 메일", "Messages read")
                } else if idx == 0 && !current.format.contains("$MFT") {
                    tr("변경 기록", "Records")
                } else {
                    tr("기본 MFT 항목", "Base MFT entries")
                },
                forensic_locale::ui_format!("{}건", "{} rows", current.rows),
                cx,
            ))
            .child(p.field(tr("엔진 버전", "Engine version"), &current.engine, cx))
            .child(p.field(
                if mail {
                    tr("구분 기준", "Grouping")
                } else {
                    tr("색인 정보", "Index details")
                },
                &*current.rule,
                cx,
            ))
            .child(p.rule().my(px(8.)));
        if let Some((plan, reused)) = &case.index_run {
            let mode = if info.sources.len() == 1 {
                tr("단일 원본", "Single source")
            } else if plan.parallel() {
                tr("병렬", "Parallel")
            } else {
                tr("순차", "Sequential")
            };
            body = body
                .child(p.field(
                    tr("처리 방식", "Method"),
                    format!(
                        "{mode}  ·  {}",
                        if *reused {
                            tr("색인 재사용", "Reused index")
                        } else {
                            tr("새 색인 생성", "New index")
                        }
                    ),
                    cx,
                ))
                .child(p.field(
                    tr("임시 색인 폴더", "Index folder"),
                    plan.folder.as_ref().map_or_else(
                        || tr("Windows 임시 폴더", "Windows temp folder").into(),
                        |d| d.display().to_string(),
                    ),
                    cx,
                ))
                .child(p.rule().my(px(8.)));
        }
        if let Some(origin) = &current.image_origin {
            body = body
                .child(bold(tr("디스크 이미지", "Disk image"), 15., p.ink).my(px(6.)))
                .child(p.field(
                    tr("이미지", "Image"),
                    origin.image_path.display().to_string(),
                    cx,
                ))
                .child(p.field(
                    tr("볼륨 위치", "Volume offset"),
                    forensic_locale::ui_format!(
                        "0x{:X} 바이트",
                        "0x{:X} bytes",
                        origin.volume_offset
                    ),
                    cx,
                ))
                .child(p.field(
                    tr("볼륨 내 경로", "Volume path"),
                    origin.file_path.display().to_string(),
                    cx,
                ))
                .child(p.field(
                    tr("파일 참조", "File reference"),
                    origin.file_reference.clone(),
                    cx,
                ))
                .child(p.field(
                    tr("추출 기록", "Extraction log"),
                    origin.manifest_path.display().to_string(),
                    cx,
                ))
                .child(p.rule().my(px(8.)));
        }
        let n = current.issues;
        let mut heading = row().h(px(34.)).flex_shrink_0().gap(px(12.)).child(bold(
            forensic_locale::ui_format!("판독 문제  {n}건", "Read issues  {n}"),
            15.,
            if n > 0 { p.orange } else { p.ink },
        ));
        if mail && n > 0 {
            heading = heading.child(label(
                forensic_locale::ui_format!(
                    "파일 관련 {}건   ·   메시지 관련 {}건",
                    "Files {}   ·   Messages {}",
                    current.file_issues,
                    n.saturating_sub(current.file_issues)
                ),
                12.,
                p.muted,
            ));
        }
        if n > PROBLEM_PAGE {
            let end = report.start + report.problems.len();
            heading = heading
                .child(spacer())
                .child(label(format!("{}–{end}", report.start + 1), 12., p.muted))
                .when(report.start > 0, |s| {
                    s.child(p.link(
                        tr("이전", "Previous"),
                        Cmd::Run(Op::Report(idx, report.start.saturating_sub(PROBLEM_PAGE))),
                        cx,
                    ))
                })
                .when(end < n, |s| {
                    s.child(p.link(tr("다음", "Next"), Cmd::Run(Op::Report(idx, end)), cx))
                });
        }
        body = body.child(heading);
        for (i, item) in report.problems.iter().enumerate() {
            let mut section = col().id(("issue", i)).flex_shrink_0().pb(px(8.)).child(
                p.detail_header()
                    .mx(px(-PANEL_INSET))
                    .child(bold(&item.code, 13., p.ink).flex_1())
                    .when(item.can_open, |s| {
                        s.child(p.link(
                            tr("메일 열기", "Open message"),
                            Cmd::Run(Op::IssueMail(i)),
                            cx,
                        ))
                    }),
            );
            if !item.detail.is_empty() {
                section = section.child(
                    div()
                        .w_full()
                        .min_w_0()
                        .whitespace_normal()
                        .py(px(6.))
                        .line_height(px(20.))
                        .child(base::SelectableText::new(
                            "read-problem",
                            item.detail.clone(),
                        )),
                );
            }
            if let Some(field) = &item.field {
                section = section.child(p.field(tr("항목", "Item"), field, cx));
            }
            if let Some(node) = item.folder {
                section = section.child(p.field(
                    tr("폴더 NID", "Folder NID"),
                    format!("0x{node:08X}"),
                    cx,
                ));
            }
            if let Some(id) = &item.record_id {
                section = section.child(p.field(tr("메일 식별자", "Message ID"), id, cx));
            }
            if let Some(range) = &item.range {
                let mut text = format!("0x{:X}", range.offset);
                if range.length != 0 {
                    text.push_str(&forensic_locale::ui_format!(
                        "   ·   {} 바이트",
                        "   ·   {} bytes",
                        range.length
                    ));
                }
                section = section.child(p.field(tr("원본 위치", "Source offset"), text, cx));
            }
            body = body.child(section);
        }
        p.panel()
            .flex_row()
            .flex_1()
            .child(left)
            .child(body.vertical_scrollbar(&self.details))
    }
    pub(crate) fn show_guide(
        &mut self,
        topic: Option<usize>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(topic) = topic {
            let previous = self.guide.take().map(|g| g.previous).unwrap_or_else(|| {
                [&self.input, &self.usn, &self.jump]
                    .into_iter()
                    .map(|i| i.read(cx).focus_handle(cx))
                    .find(|f| f.is_focused(w))
            });
            self.guide = Some(Guide {
                topic,
                previous,
                scroll: ScrollHandle::new(),
            });
            w.focus(&self.focus, cx);
        } else if let Some(g) = self.guide.take() {
            w.focus(g.previous.as_ref().unwrap_or(&self.focus), cx);
        }
        cx.notify();
    }
    pub(crate) fn guide_key(&mut self, k: &Keystroke, w: &mut Window, cx: &mut Context<Self>) {
        let current = self.guide.as_ref().unwrap().topic;
        match k.key.as_str() {
            "escape" | "f1" => self.show_guide(None, w, cx),
            "up" => self.show_guide(Some(current.saturating_sub(1)), w, cx),
            "down" => self.show_guide(Some((current + 1).min(topics().len() - 1)), w, cx),
            "tab" if k.modifiers.shift => w.focus_prev(cx),
            "tab" => w.focus_next(cx),
            _ => return,
        }
        cx.stop_propagation()
    }
}

fn topics() -> [&'static str; 5] {
    [
        tr("조사 시작", "Start investigation"),
        tr("자료 설명", "About sources"),
        tr("검색과 필터", "Search and filters"),
        tr("근거와 원본", "Evidence and sources"),
        tr("저장과 복사", "Save and copy"),
    ]
}
type Topic = Vec<(&'static str, &'static str)>;
fn topic(index: usize, mail: bool) -> Topic {
    match (index, mail) {
        (0, _) => vec![
            (
                "Ctrl+L",
                tr(
                    "원본 경로를 입력합니다. 설정의 기본 저장 폴더는 현재 실행에서만 유지됩니다.",
                    "Enter a source path. The default export folder applies to this session.",
                ),
            ),
            (
                "Ctrl+O",
                tr(
                    "파일을 선택합니다. 폴더를 살펴보려면 Ctrl+Shift+O를 누릅니다. 선택한 자료를 확인한 뒤 분석 시작을 누릅니다.",
                    "Select files or press Ctrl+Shift+O to scan a folder. Review sources and choose Analyze.",
                ),
            ),
            (
                "Ctrl+I",
                tr(
                    "분석이 끝난 원본별로 SHA-256과 판독 문제를 확인합니다. 설정의 다음 입력을 수정해도 조사 중인 파일은 바뀌지 않습니다.",
                    "Check SHA-256 and read issues for each file. Editing paths in Settings leaves the open case unchanged.",
                ),
            ),
            (
                "F10",
                tr(
                    "오른쪽 위 추가 명령을 엽니다. Alt+F로 자료, Alt+E로 검색과 복사, Alt+V로 화면 명령을 엽니다.",
                    "Open More commands at the top right. Alt+F opens Sources, Alt+E opens Find & copy, Alt+V opens View.",
                ),
            ),
            (
                "Esc",
                tr(
                    "원본이나 관련 기록을 닫고 직전 조사로 돌아갑니다. 자료를 닫으려면 Ctrl+W를 누릅니다.",
                    "Close evidence or related records to return. Ctrl+W closes the case.",
                ),
            ),
        ],
        (1, false) => vec![
            (
                "$J",
                tr(
                    "추출한 $Extend\\$UsnJrnl:$J에는 파일 변경 기록이 남습니다. USN은 변경 순서를 나타냅니다. 원본의 위치는 추출한 $J 시작점부터 센 바이트입니다.",
                    "The extracted $Extend\\$UsnJrnl:$J contains file changes. USN indicates order. Offsets count bytes from the start of the extracted $J.",
                ),
            ),
            (
                "$MFT",
                tr(
                    "$MFT만 열면 이름 속성별로 조사합니다. $J와 함께 열면 같은 볼륨의 상위 폴더를 추정합니다. 수집 당시 이름과 사건 당시 이름은 다를 수 있습니다.",
                    "Open $MFT alone to inspect name attributes. With $J it helps infer parent folders on the same volume. Names at collection may differ from event names.",
                ),
            ),
            (
                tr("경로 근거", "Path basis"),
                tr(
                    "목록의 경로 근거와 개요에서 기록 당시의 이름, 추정한 경로, 확인할 수 없는 상위 폴더를 구분합니다. $MFT 위치는 $J와 다른 파일을 기준으로 합니다.",
                    "Check Path basis and Overview for recorded names, inferred paths and unknown parents. $MFT and $J use separate file offsets.",
                ),
            ),
            (
                tr("시각", "Time"),
                tr(
                    "조사 화면은 UTC를 사용합니다. 레코드에 시각이 없으면 주변 기록은 같은 연속 구간에서 USN 순으로 찾습니다.",
                    "The case uses UTC. For records without a timestamp, nearby records follow USN order in the same segment.",
                ),
            ),
        ],
        (1, true) => vec![
            (
                "Ctrl+Shift+O",
                tr(
                    "검색할 폴더를 입력하거나 Outlook 저장 위치를 선택합니다. 찾기를 누른 뒤 필요한 파일만 체크해 추가합니다.",
                    "Enter a folder or select an Outlook location. Choose Find and add the checked files.",
                ),
            ),
            (
                tr("일부 판독", "Partial results"),
                tr(
                    "열지 못한 파일과 판독 문제가 있는 원본을 구분합니다. 기존 조사를 유지하거나 원본 선택을 수정할 수 있습니다.",
                    "Check which sources failed to open and which have read issues. Keep the current case or edit the selection.",
                ),
            ),
            (
                "EML · MBOX",
                tr(
                    "원문 헤더와 메시지 위치는 선택한 원본 파일 시작점부터 센 바이트입니다. 반복된 헤더는 각각의 위치를 확인합니다.",
                    "Header and message offsets are in bytes from the start of the selected file. Repeated headers have individual offsets.",
                ),
            ),
            (
                "MSG · PST · OST",
                tr(
                    "전송 헤더와 속성 안의 위치는 해당 속성의 시작을 기준으로 합니다. 저장 파일 전체에서의 물리적 위치와 구분합니다.",
                    "Transport headers and property offsets start at the property boundary. Physical file offsets have a different origin.",
                ),
            ),
            (
                tr("메일 폴더", "Mail folder"),
                tr(
                    "폴더 NID는 선택한 원본 안에서 사용합니다. 상위 폴더에서 하위 폴더 포함을 켜야 그 아래 메일까지 검색합니다.",
                    "Folder NIDs are local to the selected source. Enable Include subfolders to search child folders.",
                ),
            ),
            (
                tr("판독 문제", "Read issues"),
                tr(
                    "읽지 못한 구간에는 검색에 잡히지 않는 메일이 있을 수 있습니다. 표시하는 문제 수는 누락 메일 수와 다릅니다.",
                    "Unreadable regions may contain unsearchable mail. Issue counts do not measure missing messages.",
                ),
            ),
        ],
        (2, _) => vec![
            (
                "Ctrl+F",
                tr(
                    "현재 목록에서 검색합니다. 검색어를 입력한 뒤 Enter를 누릅니다.",
                    "Type a query and press Enter to search the current list.",
                ),
            ),
            (
                "Ctrl+Shift+F",
                tr(
                    "고급 검색에서 검색 범위와 기간을 정합니다. 시각을 함께 입력할 때 UTC 시차를 확인합니다.",
                    "Choose scope and dates under Advanced search. Check the UTC offset when entering times.",
                ),
            ),
            (
                tr("페이지", "Pages"),
                tr(
                    "목록 아래에서 페이지 크기를 바꿉니다. 정렬 가능한 열은 오름차순, 내림차순, 기본 순서로 전환할 수 있습니다.",
                    "Set page size below the list. Sortable columns cycle through ascending, descending and original order.",
                ),
            ),
        ],
        (3, false) => vec![
            (
                "Ctrl+Shift+G",
                tr(
                    "Hex에서 선택한 바이트를 별도 창으로 엽니다. 새 창에서 위치를 옮겨도 원래 선택은 바뀌지 않습니다. Esc로 닫습니다.",
                    "Open selected bytes in a separate window. Moving there preserves the original selection. Esc closes it.",
                ),
            ),
            (
                "Enter",
                tr(
                    "선택한 파일의 이력을 엽니다. 활동 하나에 원본이 여러 건이면 좌우 방향키로 각각의 이름과 USN을 선택합니다.",
                    "Open the selected file history. Use left and right to inspect each name and USN for events with multiple records.",
                ),
            ),
            (
                "Ctrl+Shift+R",
                tr(
                    "이전 이름과 새 이름 기록이 모두 있는 활동을 비교합니다. 위아래 방향키로 필드를 바꾸고 좌우 방향키로 원본을 엽니다.",
                    "Compare events with both old and new names. Use up and down to select fields, left and right to open sources.",
                ),
            ),
            (
                "Ctrl+R",
                tr(
                    "기준 기록 앞뒤를 살펴봅니다. 시간 범위의 시작은 포함하고 종료는 제외합니다. 기준으로 돌아가려면 상단의 USN을 누릅니다.",
                    "Check nearby records. The time range includes the start and excludes the end. Click the USN at the top to return.",
                ),
            ),
            (
                "Ctrl+G",
                tr(
                    "Hex 화면에서 위치와 길이를 입력합니다. 0x985C+34는 0x985C부터 34바이트를 선택합니다.",
                    "Enter offset and length in Hex. For example, 0x985C+34 selects 34 bytes from 0x985C.",
                ),
            ),
        ],
        (3, true) => vec![
            (
                tr("조사 단서", "Indicators"),
                tr(
                    "주소, 호스트, URL, 첨부 SHA-256과 ID가 같은 메일을 현재 조사 자료 전체에서 찾습니다. Esc로 이전 메일로 돌아갑니다.",
                    "Find messages with matching addresses, hosts, URLs, attachment SHA-256 hashes or IDs across the case. Esc returns to the previous message.",
                ),
            ),
            (
                tr("HTML 본문", "HTML body"),
                tr(
                    "외부 서버에 연결하지 않고 제목과 문단, 링크의 표시 문구와 목적지를 확인합니다. 원문에서 위치를 대조하세요.",
                    "Inspect headings, paragraphs, link text and targets offline. Compare positions in the source.",
                ),
            ),
            (
                "Ctrl+B",
                tr(
                    "현재 메일의 북마크를 추가하거나 해제합니다. 북마크 탭은 현재 조사 자료에 있는 메일만 표시합니다.",
                    "Toggle the selected bookmark. Bookmarks shows messages in open sources only.",
                ),
            ),
            (
                tr("메일 정보", "Message details"),
                tr(
                    "반복 헤더와 속성 옆의 위치를 눌러 해당 원문을 확인합니다. Date에는 기록된 시차가 남습니다.",
                    "Click offsets for repeated headers and properties to see their source. Date keeps the recorded offset.",
                ),
            ),
            (
                "Ctrl+R",
                tr(
                    "대화에서 같은 발신자가 30일 이내 보낸 메일의 회신 주소를 비교합니다. 후속 메일의 참조 헤더는 그 메일에서 확인합니다.",
                    "Compare reply addresses from the same sender within 30 days. Check references in each later message.",
                ),
            ),
            (
                tr("첨부 파일", "Attachments"),
                tr(
                    "첨부 파일의 위치는 디코딩된 데이터의 시작점을 기준으로 합니다. 이상 징후는 해당 항목의 원문과 함께 검토합니다.",
                    "Attachment offsets start at the decoded data. Review findings alongside their original values.",
                ),
            ),
        ],
        (_, false) => vec![
            (
                "Ctrl+S",
                tr(
                    "검색 결과를 CSV로 저장합니다. 주변 기록에서는 현재 지정한 범위만 저장합니다.",
                    "Export results as CSV. Nearby exports only the current range.",
                ),
            ),
            (
                "Ctrl+Shift+S",
                tr(
                    "현재 파일의 이력을 CSV로 저장합니다.",
                    "Save the current file history as CSV.",
                ),
            ),
            (
                "Ctrl+C",
                tr(
                    "선택한 텍스트나 Hex의 선택 바이트를 복사합니다. 파일 목록에서는 전체 경로를 복사합니다.",
                    "Copy selected text or bytes. In a file list, copy the full path.",
                ),
            ),
        ],
        (_, true) => vec![
            (
                tr("일괄 저장", "Export"),
                tr(
                    "모든 페이지의 검색 결과를 저장합니다. 유형에 맞는 형식을 선택하고 경로를 입력하세요. 새 폴더에서 파일 목록과 해시를 확인할 수 있습니다.",
                    "Export all pages. Choose a format and enter a folder path. Check the file list and hashes in the new folder.",
                ),
            ),
            (
                "Ctrl+S",
                tr(
                    "저장이 가능한 메일의 원문을 저장합니다.",
                    "Save the original message when available.",
                ),
            ),
            (
                "Ctrl+Shift+S",
                tr(
                    "선택한 첨부 파일의 데이터를 저장합니다.",
                    "Save the selected attachment.",
                ),
            ),
            (
                "Ctrl+C",
                tr(
                    "선택한 텍스트나 Hex의 선택 바이트를 복사합니다. 메일 목록에서는 제목을 복사합니다.",
                    "Copy selected text or bytes. In the message list, copy the subject.",
                ),
            ),
        ],
    }
}
impl Guide {
    pub(super) fn render(
        &self,
        state: &Desktop,
        p: Palette,
        width: f32,
        cx: &mut Context<Desktop>,
    ) -> Div {
        let mail = state.product == Product::Mail;
        let mut nav = col()
            .w(px(196.))
            .h_full()
            .border_r_1()
            .border_color(rgb(p.rule))
            .p(px(8.))
            .gap(px(4.))
            .flex_shrink_0();
        for (i, name) in topics().into_iter().enumerate() {
            nav = nav.child(
                click(
                    p.entry(i == self.topic)
                        .h(px(34.))
                        .rounded(px(4.))
                        .child(label(name, 14., p.ink)),
                    ("topic", i),
                    Cmd::Guide(i),
                    cx,
                )
                .role(Role::Button)
                .aria_label(name)
                .focusable()
                .tab_index(0)
                .focus_visible(move |s| s.bg(rgb(p.sel))),
            );
        }
        let mut content = col()
            .flex_1()
            .id("guide-content")
            .track_scroll(&self.scroll)
            .overflow_y_scroll()
            .p(px(20.))
            .gap(px(14.))
            .child(bold(topics()[self.topic], 19., p.ink))
            .child(p.rule());
        for (key, caption) in topic(self.topic, mail) {
            content = content.child(
                row()
                    .items_start()
                    .flex_shrink_0()
                    .gap(px(16.))
                    .w(px((width - 286.).min(880.)))
                    .child(bold(key, 13., p.accent).w(px(146.)).flex_shrink_0())
                    .child(
                        div()
                            .w(px((width - 286.).min(880.) - 162.))
                            .min_w_0()
                            .whitespace_normal()
                            .line_height(px(21.))
                            .child(caption),
                    ),
            );
        }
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
            .child(
                row()
                    .h(px(WORKSPACE_HEIGHT))
                    .gap(px(14.))
                    .child(p.button(
                        "arrow-left",
                        tr("돌아가기", "Back"),
                        false,
                        Cmd::HideGuide,
                        cx,
                    ))
                    .child(bold(
                        if mail {
                            tr("Mail Evidence 도움말", "Mail Evidence help")
                        } else {
                            tr("NTFS Tracer 도움말", "NTFS Tracer help")
                        },
                        15.,
                        p.ink,
                    ))
                    .child(spacer())
                    .child(label("Esc", 12., p.muted)),
            )
            .child(
                p.panel()
                    .flex_1()
                    .flex_row()
                    .child(nav)
                    .child(content.vertical_scrollbar(&self.scroll)),
            )
    }
}
