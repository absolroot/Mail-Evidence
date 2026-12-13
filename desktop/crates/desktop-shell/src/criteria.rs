use super::{Arc, Cmd, Cue, Desktop, InputEvent, InputState, Op, Product, Result, widgets};
use chrono::{Datelike, Days, Local, Months, NaiveDate};
use forensic_locale::tr;
use gpui_kit::component::{Sizable, input::Input, tooltip::Tooltip};
use gpui_kit::*;
use view_logic::{
    Boundary, Conditions, Query, mail_fields, offset_text, parse_offset, reference_number,
};
use widgets::*;
fn clues() -> [&'static str; 8] {
    [
        tr("중복 헤더", "Duplicate headers"),
        tr("회신 도메인 불일치", "Reply domain mismatch"),
        tr("수신 시각 역전", "Time inversion"),
        tr("링크 도메인 불일치", "Link domain mismatch"),
        tr("첨부 이름 위장", "Disguised name"),
        tr("첨부 형식 불일치", "Type mismatch"),
        tr("회신 주소 변경", "Reply address change"),
        tr("첨부 구조 불일치", "Structure mismatch"),
    ]
}
#[derive(Clone, Copy)]
pub(super) enum Change {
    Open,
    Reset,
    Cancel,
    Apply,
    Scope(usize),
    Has(Option<bool>),
    Clue(u8),
    Findings(bool),
    Calendar(usize),
    Month(i32),
    Pick(usize, NaiveDate),
    Clear(usize),
}
use Change::*;
fn cmd(c: Change) -> Cmd {
    Cmd::Criteria(c)
}
pub(super) fn button(p: Palette, q: &Query, wide: bool, cx: &Context<Desktop>) -> Stateful<Div> {
    p.button(
        "funnel",
        if wide {
            tr("고급 검색", "Advanced search")
        } else {
            ""
        },
        q.conditions.active(),
        cmd(Open),
        cx,
    )
    .aria_label(tr("고급 검색", "Advanced search"))
    .aria_keyshortcuts("Ctrl+Shift+F")
    .tooltip(|w, cx| {
        Tooltip::new(tr(
            "고급 검색 (Ctrl+Shift+F)",
            "Advanced search (Ctrl+Shift+F)",
        ))
        .build(w, cx)
    })
}
pub(super) fn description(q: &Query) -> String {
    let c = &q.conditions;
    let mut parts = Vec::new();
    if c.mail_field != 0 {
        parts.push(forensic_locale::ui_format!(
            "{} 검색",
            "Search {}",
            mail_fields()[c.mail_field].1
        ));
    }
    if c.bounds.iter().any(|b| !b.day.is_empty()) {
        let [a, b] = c
            .bounds
            .each_ref()
            .map(|b| format!("{} {}", b.day, b.time).trim().to_owned());
        parts.push(format!("{a} ~ {b} (UTC{})", offset_text(c.offset_minutes)));
    }
    if let Some(v) = c.file {
        parts.push(format!("FRN {v}"));
    }
    if let Some(v) = c.parent {
        parts.push(forensic_locale::ui_format!("상위 폴더 {v}", "Parent {v}"));
    }
    for (label, v) in [
        (tr("경로", "Path"), &c.path),
        (tr("보낸 사람", "From"), &c.sender),
        (tr("받는 사람", "To"), &c.recipient),
        (tr("제목", "Subject"), &c.subject),
    ] {
        if !v.is_empty() {
            parts.push(format!("{label} {v}"));
        }
    }
    if let Some(has) = c.attachment {
        parts.push(
            if has {
                tr("첨부 있음", "With attachments")
            } else {
                tr("첨부 없음", "No attachments")
            }
            .into(),
        );
    }
    if c.clues != 0 {
        parts.push(forensic_locale::ui_format!(
            "이상 징후 {}개",
            "Findings ({})",
            c.clues.count_ones()
        ));
    }
    parts.join(" · ")
}
pub(super) fn applied(p: Palette, q: &Query, cx: &Context<Desktop>) -> Div {
    let note = description(q);
    let mut reset = q.clone();
    reset.conditions = Arc::default();
    reset.start = 0;
    row()
        .px(px(12.))
        .pb(px(4.))
        .gap(px(8.))
        .flex_shrink_0()
        .child(
            click(
                row()
                    .flex_1()
                    .gap(px(5.))
                    .child(icon("funnel", p.accent))
                    .child(label(&note, 12., p.ink).flex_1()),
                "query-summary",
                cmd(Open),
                cx,
            )
            .role(Role::Button)
            .focusable()
            .tab_index(0)
            .focus_visible(move |s| s.bg(rgb(p.sel)))
            .aria_label(note.clone())
            .tooltip(move |w, cx| Tooltip::new(note.clone()).max_w(px(460.)).build(w, cx)),
        )
        .child(
            p.link(
                tr("조건 해제", "Clear filters"),
                Cmd::Run(Op::Query(reset)),
                cx,
            )
            .flex_shrink_0(),
        )
}
pub(super) struct Draft {
    mail: bool,
    pub(super) fields: Vec<Entity<InputState>>,
    _subscriptions: Vec<Subscription>,
    scope: usize,
    has: Option<bool>,
    clues: u8,
    findings: bool,
    calendar: Option<(usize, NaiveDate)>,
    restore: FocusHandle,
    scope_focus: FocusHandle,
    last: FocusHandle,
    pub(super) error: String,
}
impl Draft {
    fn new(s: &Desktop, reset: bool, w: &mut Window, cx: &mut Context<Desktop>) -> Self {
        let mail = s.product == Product::Mail;
        let empty = Conditions::default();
        let c = if reset {
            &empty
        } else {
            &s.view().query.conditions
        };
        let search = s.input.read(cx).value().to_string();
        let mut fields = Vec::new();
        let mut subscriptions = Vec::new();
        let mut add = |hint: &'static str, value: String| {
            let field = cx.new(|cx| {
                InputState::new(w, cx)
                    .placeholder(hint)
                    .default_value(value)
            });
            subscriptions.push(cx.subscribe_in(&field, w, |s, _, ev: &InputEvent, w, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    s.command(cmd(Apply), w, cx);
                } else if matches!(ev, InputEvent::Change)
                    && let Some(d) = &mut s.draft
                {
                    d.error.clear();
                    cx.notify();
                }
            }));
            fields.push(field);
        };
        add(
            if mail {
                tr("검색어", "Query")
            } else {
                tr("파일 이름", "File name")
            },
            if reset { String::new() } else { search },
        );
        if mail {
            add(tr("이름 또는 주소", "Name or address"), c.sender.clone());
            add(tr("이름 또는 주소", "Name or address"), c.recipient.clone());
            add(
                tr("제목에 포함된 문구", "Words in subject"),
                c.subject.clone(),
            );
        } else {
            add(
                tr(
                    "표시된 경로에 포함된 폴더 또는 파일 이름",
                    "Folder or file name in the displayed path",
                ),
                c.path.clone(),
            );
            add(
                tr("10진수 또는 0x…", "Decimal or 0x…"),
                c.file.map(|n| n.to_string()).unwrap_or_default(),
            );
            add(
                tr("10진수 또는 0x…", "Decimal or 0x…"),
                c.parent.map(|n| n.to_string()).unwrap_or_default(),
            );
        }
        for b in &c.bounds {
            add("YYYY-MM-DD", b.day.clone());
            add("hh:mm:ss", b.time.clone());
        }
        add("+00:00", offset_text(c.offset_minutes));
        let restore = s
            .draft
            .as_ref()
            .map(|d| d.restore.clone())
            .or_else(|| w.focused(cx))
            .unwrap_or_else(|| s.focus.clone());
        fields[0].update(cx, |f, cx| {
            f.focus(w, cx);
            f.select_all(w, cx);
        });
        Self {
            mail,
            fields,
            _subscriptions: subscriptions,
            scope: c.mail_field,
            has: c.attachment,
            clues: c.clues,
            findings: false,
            calendar: None,
            restore,
            scope_focus: cx.focus_handle(),
            last: cx.focus_handle(),
            error: String::new(),
        }
    }
    fn value(&self, i: usize, cx: &App) -> String {
        self.fields[i].read(cx).value().trim().to_owned()
    }
    fn query(&self, previous: &Query, cx: &App) -> Result<Query> {
        let mut c = Conditions {
            bounds: [4, 6].map(|i| Boundary {
                day: self.value(i, cx),
                time: self.value(i + 1, cx),
            }),
            offset_minutes: parse_offset(&self.value(8, cx))?,
            ..Default::default()
        };
        if self.mail {
            c.sender = self.value(1, cx);
            c.recipient = self.value(2, cx);
            c.subject = self.value(3, cx);
            c.mail_field = self.scope;
            c.attachment = self.has;
            c.clues = self.clues;
            c.range()?;
        } else {
            c.path = self.value(1, cx);
            c.file = reference_number(&self.value(2, cx))?;
            c.parent = reference_number(&self.value(3, cx))?;
            c.filetimes()?;
        }
        let mut q = previous.clone();
        q.start = 0;
        q.conditions = c.into();
        q.text = self.value(0, cx);
        Ok(q)
    }
}
impl Desktop {
    pub(super) fn criteria_change(
        &mut self,
        change: Change,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(change, Open | Reset) {
            base::TextSelection::clear(w, cx);
            self.draft = Some(Draft::new(self, matches!(change, Reset), w, cx));
            self.motion.start(Cue::Filter, cx.reduce_motion());
            return;
        }
        let Some(d) = &mut self.draft else {
            return;
        };
        d.error.clear();
        match change {
            Open | Reset => unreachable!(),
            Cancel => {
                if let Some((i, _)) = d.calendar.take() {
                    d.fields[i].update(cx, |f, cx| f.focus(w, cx));
                    return;
                }
                w.focus(&d.restore, cx);
                self.draft = None;
            }
            Apply => {
                let previous = &self.case.as_ref().unwrap().view.query;
                match d.query(previous, cx) {
                    Err(e) => d.error = e.to_string(),
                    Ok(q) => {
                        self.draft = None;
                        w.focus(&self.focus, cx);
                        self.input
                            .update(cx, |f, cx| f.set_value(q.text.clone(), w, cx));
                        self.work(Some(Op::Query(q)), w, cx);
                    }
                }
            }
            Scope(i) => d.scope = i,
            Has(v) => d.has = v,
            Clue(v) => d.clues ^= v,
            Findings(v) => d.findings = v,
            Calendar(i) => {
                let selected = NaiveDate::parse_from_str(&d.value(i, cx), "%Y-%m-%d")
                    .unwrap_or_else(|_| Local::now().date_naive());
                d.calendar = Some((i, selected));
                w.focus(&d.scope_focus, cx);
            }
            Month(delta) => {
                if let Some((_, date)) = &mut d.calendar {
                    let step = Months::new(delta.unsigned_abs());
                    if let Some(next) = if delta < 0 {
                        date.checked_sub_months(step)
                    } else {
                        date.checked_add_months(step)
                    } {
                        *date = next;
                    }
                }
            }
            Pick(i, date) => {
                d.fields[i].update(cx, |f, cx| {
                    f.set_value(date.to_string(), w, cx);
                    f.focus(w, cx);
                });
                d.calendar = None;
            }
            Clear(i) => {
                for field in &d.fields[i..=i + 1] {
                    field.update(cx, |f, cx| f.set_value("", w, cx));
                }
                d.fields[i].update(cx, |f, cx| f.focus(w, cx));
                d.calendar = None;
            }
        }
    }
    pub(super) fn criteria_key(&mut self, k: &Keystroke, w: &mut Window, cx: &mut Context<Self>) {
        let d = self.draft.as_mut().unwrap();
        let key = k.key.as_str();
        if key == "escape" {
            self.command(cmd(Cancel), w, cx);
        } else if key == "tab" {
            if k.modifiers.shift {
                w.focus_prev(cx);
            } else {
                w.focus_next(cx);
            }
            if !d.scope_focus.contains_focused(w, cx) {
                if d.calendar.is_some() {
                    w.focus(&d.scope_focus, cx);
                } else if k.modifiers.shift {
                    w.focus(&d.last, cx);
                } else {
                    d.fields[0].update(cx, |f, cx| f.focus(w, cx));
                }
            }
        } else if let Some((i, day)) = d.calendar {
            let delta = match key {
                "left" => -1,
                "right" => 1,
                "up" => -7,
                "down" => 7,
                _ => 0,
            };
            if key == "enter" {
                self.command(cmd(Pick(i, day)), w, cx);
            } else if key == "pageup" || key == "pagedown" {
                self.command(cmd(Month(if key == "pageup" { -1 } else { 1 })), w, cx);
            } else if delta != 0
                && let Some(date) = day.checked_add_signed(chrono::Duration::days(delta))
            {
                d.calendar = Some((i, date));
                cx.notify();
            }
        }
        cx.stop_propagation();
    }
}

fn option(
    p: Palette,
    text: &str,
    selected: bool,
    change: Change,
    cx: &Context<Desktop>,
) -> Stateful<Div> {
    click(
        row()
            .flex_1()
            .h(px(27.))
            .justify_center()
            .rounded(px(4.))
            .border_1()
            .border_color(rgb(if selected { p.accent } else { p.rule }))
            .bg(rgb(if selected { p.sel } else { p.raised }))
            .hover(move |s| s.bg(rgb(p.hover)))
            .child(bold(text, 12., if selected { p.accent } else { p.ink })),
        text.to_owned(),
        cmd(change),
        cx,
    )
    .role(Role::RadioButton)
    .aria_label(text.to_owned())
    .aria_toggled(selected.into())
    .focusable()
    .tab_index(0)
    .focus_visible(move |s| s.border_color(rgb(p.accent)))
}
impl Draft {
    fn calendar(&self, p: Palette, i: usize, day: NaiveDate, cx: &Context<Desktop>) -> Div {
        let mut grid = col()
            .w(px(340.))
            .gap(px(3.))
            .child(
                row()
                    .gap(px(6.))
                    .child(
                        p.button("chevron-left", "", false, cmd(Month(-1)), cx)
                            .aria_label(tr("이전 달", "Previous month"))
                            .tooltip(|w, cx| {
                                Tooltip::new(tr("이전 달", "Previous month")).build(w, cx)
                            }),
                    )
                    .child(
                        bold(
                            forensic_locale::ui_format!(
                                "{}년 {}월",
                                "{} / {}",
                                day.year(),
                                day.month()
                            ),
                            15.,
                            p.ink,
                        )
                        .flex_1()
                        .text_center(),
                    )
                    .child(
                        p.button("chevron-right", "", false, cmd(Month(1)), cx)
                            .aria_label(tr("다음 달", "Next month"))
                            .tooltip(|w, cx| {
                                Tooltip::new(tr("다음 달", "Next month")).build(w, cx)
                            }),
                    ),
            )
            .child(
                row().h(px(26.)).children(
                    [
                        tr("일", "Su"),
                        tr("월", "Mo"),
                        tr("화", "Tu"),
                        tr("수", "We"),
                        tr("목", "Th"),
                        tr("금", "Fr"),
                        tr("토", "Sa"),
                    ]
                    .map(|s| label(s, 12., p.muted).flex_1().text_center()),
                ),
            );
        let first = day.with_day(1).unwrap();
        let offset = first.weekday().num_days_from_sunday() as u64;
        for week in 0..6 {
            let mut line = row().gap(px(3.));
            for col in 0..7 {
                let n = week * 7 + col;
                if n < offset
                    || first
                        .checked_add_days(Days::new(n - offset))
                        .is_none_or(|d| d.month() != day.month())
                {
                    line = line.child(spacer());
                } else {
                    let cell = first + Days::new(n - offset);
                    line = line.child(
                        option(p, &cell.day().to_string(), day == cell, Pick(i, cell), cx)
                            .aria_label(cell.to_string()),
                    );
                }
            }
            grid = grid.child(line);
        }
        grid.child(
            row()
                .child(p.link(
                    tr("날짜와 시각 지우기", "Clear date and time"),
                    cmd(Clear(i)),
                    cx,
                ))
                .child(spacer())
                .child(p.link(
                    tr("오늘", "Today"),
                    cmd(Pick(i, Local::now().date_naive())),
                    cx,
                )),
        )
    }
    pub(super) fn dialog(&self, p: Palette, compact: bool, cx: &Context<Desktop>) -> Div {
        let field = |i: usize, title: &'static str| {
            spacer().child(Input::new(&self.fields[i]).small().aria_label(title))
        };
        let caption = |name: &str| {
            label(name, 13., p.muted)
                .w(px(if forensic_locale::english() {
                    108.
                } else {
                    86.
                }))
                .flex_shrink_0()
        };
        let line = || row().h(px(32.)).gap(px(8.)).flex_shrink_0();
        let mut panel = col()
            .w(px(652.))
            .border_1()
            .border_color(rgb(p.rule))
            .rounded(px(8.))
            .shadow_lg()
            .px(px(18.))
            .bg(rgb(p.paper))
            .occlude()
            .opacity(0.9 + 0.1 * p.1.value(Cue::Filter));
        if let Some((i, day)) = self.calendar {
            panel = panel
                .w(px(378.))
                .child(
                    row()
                        .h(px(46.))
                        .child(bold(
                            if i == 4 {
                                tr("시작일 선택", "Select start date")
                            } else {
                                tr("종료일 선택", "Select end date")
                            },
                            16.,
                            p.ink,
                        ))
                        .child(spacer())
                        .child(p.link(tr("돌아가기", "Back"), cmd(Cancel), cx)),
                )
                .child(self.calendar(p, i, day, cx).pb(px(12.)));
        } else {
            let mut form = col().gap(px(4.)).child(
                line()
                    .child(caption(tr("검색어", "Query")))
                    .child(field(0, tr("검색어", "Query"))),
            );
            if self.mail {
                let mut scopes = col().gap(px(3.)).flex_1();
                for block in 0..2 {
                    let mut choices = row().gap(px(4.));
                    for (i, (_, name)) in mail_fields().iter().enumerate().skip(block * 5).take(5) {
                        choices = choices.child(option(p, name, self.scope == i, Scope(i), cx));
                    }
                    scopes = scopes.child(choices);
                }
                form = form.child(
                    row()
                        .gap(px(8.))
                        .child(caption(tr("검색 범위", "Search in")))
                        .child(scopes),
                );
                if self.findings {
                    form = form.child(line().child(label(
                        tr(
                            "선택한 징후 중 하나 이상이 확인된 메일을 찾습니다.",
                            "Matches messages with any selected finding.",
                        ),
                        13.,
                        p.muted,
                    )));
                    for row_idx in 0..3 {
                        let mut flags = line();
                        for (i, &name) in clues().iter().enumerate().skip(row_idx * 3).take(3) {
                            flags = flags.child(div().w(px(195.)).child(p.check(
                                name,
                                self.clues & (1 << i) != 0,
                                cmd(Clue(1 << i)),
                                cx,
                            )));
                        }
                        form = form.child(flags);
                    }
                } else {
                    for (i, title) in [
                        (1, tr("보낸 사람", "From")),
                        (2, tr("받는 사람", "To")),
                        (3, tr("제목", "Subject")),
                    ] {
                        form = form.child(line().child(caption(title)).child(field(i, title)));
                    }
                    let mut choices = line().child(caption(tr("첨부 파일", "Attachments")));
                    for (name, has) in [
                        (tr("모두", "All"), None),
                        (tr("첨부 있음", "With attachments"), Some(true)),
                        (tr("첨부 없음", "No attachments"), Some(false)),
                    ] {
                        choices = choices.child(option(p, name, self.has == has, Has(has), cx));
                    }
                    form = form.child(choices);
                }
            } else {
                for (i, title) in [
                    (1, tr("경로 포함", "Path contains")),
                    (2, tr("파일 참조", "File reference")),
                    (3, tr("상위 폴더 참조", "Parent reference")),
                ] {
                    form = form.child(line().child(caption(title)).child(field(i, title)));
                }
            }
            let mut top = row()
                .h(px(if compact { 40. } else { 44. }))
                .child(bold(tr("고급 검색", "Advanced search"), 16., p.ink))
                .child(spacer());
            if self.mail {
                top = top
                    .child(p.tab(
                        tr("메일 정보", "Message details"),
                        !self.findings,
                        cmd(Findings(false)),
                        cx,
                    ))
                    .child(p.tab(
                        &forensic_locale::ui_format!(
                            "이상 징후  {}",
                            "Findings  {}",
                            self.clues.count_ones()
                        ),
                        self.findings,
                        cmd(Findings(true)),
                        cx,
                    ));
            }
            form = form.child(p.rule());
            for (i, title) in [(4, tr("시작", "Start")), (6, tr("종료", "End"))] {
                let tip = forensic_locale::ui_format!("{title}일 선택", "Select date ({title})");
                form = form.child(
                    line()
                        .child(caption(title))
                        .child(field(
                            i,
                            if i == 4 {
                                tr("시작 날짜", "Start date")
                            } else {
                                tr("종료 날짜", "End date")
                            },
                        ))
                        .child(
                            p.button("calendar", "", false, cmd(Calendar(i)), cx)
                                .aria_label(tip.clone())
                                .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx)),
                        )
                        .child(field(
                            i + 1,
                            if i == 4 {
                                tr("시작 시각", "Start time")
                            } else {
                                tr("종료 시각", "End time")
                            },
                        ))
                        .child(p.link(tr("지우기", "Clear"), cmd(Clear(i)), cx).aria_label(
                            forensic_locale::ui_format!(
                                "{title} 날짜와 시각 지우기",
                                "Clear date and time ({title})"
                            ),
                        )),
                );
            }
            form = form.child(
                line()
                    .child(caption(tr("시간대", "Time zone")))
                    .child(label("UTC", 13., p.ink))
                    .child(
                        row()
                            .w(px(94.))
                            .child(field(8, tr("UTC 시차", "UTC offset"))),
                    )
                    .child(label(
                        tr(
                            "종료 시각은 입력한 마지막 단위까지 포함합니다.",
                            "The end includes the entire last unit entered.",
                        ),
                        12.,
                        p.muted,
                    )),
            );
            panel = panel
                .child(top)
                .child(form.my(px(if compact { 4. } else { 6. })))
                .child(p.rule())
                .child(
                    row()
                        .h(px(if compact { 44. } else { 52. }))
                        .gap(px(8.))
                        .child(p.link(tr("초기화", "Reset"), cmd(Reset), cx))
                        .child(label(&self.error, 12., p.orange).flex_1())
                        .child(p.button("", tr("취소", "Cancel"), false, cmd(Cancel), cx))
                        .child(
                            p.button("search", tr("검색", "Search"), true, cmd(Apply), cx)
                                .track_focus(&self.last),
                        ),
                );
        }
        row()
            .absolute()
            .inset_0()
            .size_full()
            .justify_center()
            .occlude()
            .bg(rgba(0x00000066))
            .track_focus(&self.scope_focus)
            .tab_group()
            .child(
                panel
                    .id("advanced")
                    .role(Role::Dialog)
                    .aria_label(tr("고급 검색", "Advanced search")),
            )
    }
}
