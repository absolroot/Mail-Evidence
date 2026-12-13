use super::*;
use anyhow::{Context as _, ensure};
use forensic_locale::tr;
use view_logic::{Analysis, Evidence, LOG_LIMIT, LogIndex, LogPage, LogQuery};

#[derive(Clone)]
pub(super) enum Inspect {
    Start,
    Mode(Analysis),
    Back,
    Choose,
    Run,
    Cancel,
    Source(usize),
    Filter,
    Sort,
    SortValue,
    Table(usize),
    Column(usize),
    Picker(u8),
    Page(usize),
    Headers(bool),
    Select(usize),
    Hex(bool),
    Block(usize),
    Time(usize),
    Info,
    Export,
}
use Inspect::*;

pub(super) struct Report {
    pub index: Arc<LogIndex>,
    pub query: LogQuery,
    pub page: LogPage,
    pub row: usize,
    pub fields: Vec<(String, String)>,
    pub spans: Vec<view_logic::TimeSpan>,
    pub part: Option<usize>,
    pub bytes: Option<Evidence>,
    pub offset: usize,
    pub hex: bool,
    pub info: bool,
    pub list: ScrollHandle,
    pub scroll: ScrollHandle,
}
impl Report {
    fn load(
        index: Arc<LogIndex>,
        query: LogQuery,
        page: LogPage,
        hex: bool,
        keep: Option<u64>,
    ) -> Result<Self> {
        let mut report = Self {
            index,
            query,
            page,
            row: 0,
            fields: vec![],
            spans: vec![],
            part: None,
            bytes: None,
            offset: 0,
            hex,
            info: false,
            list: ScrollHandle::new(),
            scroll: ScrollHandle::new(),
        };
        if !report.page.rows.is_empty() {
            let i = report
                .page
                .rows
                .iter()
                .position(|r| Some(r.at) == keep)
                .unwrap_or_default();
            report.select(i)?;
        }
        Ok(report)
    }
    fn select(&mut self, i: usize) -> Result<()> {
        let item = self
            .page
            .rows
            .get(i)
            .context(tr("선택한 행이 없습니다.", "No row selected."))?;
        let fields = self.index.detail(item)?;
        let bytes = if self.index.kind == Analysis::Tracker {
            None
        } else {
            Some(self.index.raw(item, 0)?)
        };
        self.spans = self.index.spans(item)?;
        self.part = None;
        self.fields = fields;
        self.bytes = bytes;
        self.offset = 0;
        self.row = i;
        self.info = false;
        self.scroll = ScrollHandle::new();
        self.list.scroll_to_item(i);
        Ok(())
    }
}
pub(super) struct LogTool {
    pub kind: Analysis,
    pub path: Entity<InputState>,
    pub search: Entity<InputState>,
    pub reports: Vec<Report>,
    pub active: Option<usize>,
    pub selecting: bool,
    pub picker: u8,
    pub error: bool,
}
impl LogTool {
    pub fn current(&self) -> Option<&Report> {
        self.active.and_then(|i| self.reports.get(i))
    }
    pub(super) fn current_mut(&mut self) -> Option<&mut Report> {
        self.active.and_then(|i| self.reports.get_mut(i))
    }
    fn show(&mut self, i: Option<usize>, w: &mut Window, cx: &mut App) {
        self.active = i;
        self.selecting = false;
        self.picker = 0;
        let (path, text) = self
            .current()
            .map(|r| {
                (
                    r.index.path.to_string_lossy().into_owned(),
                    r.query.text.clone(),
                )
            })
            .unwrap_or_default();
        self.path
            .update(cx, |input, cx| input.set_value(path, w, cx));
        self.search
            .update(cx, |input, cx| input.set_value(text, w, cx));
    }
}
enum Job {
    Open(Analysis, PathBuf),
    Filter(Arc<LogIndex>, LogQuery, bool, Option<u64>),
    Export(Arc<LogIndex>, LogQuery, PathBuf),
}
enum Outcome {
    Report(Arc<LogIndex>, LogQuery, LogPage, bool, Option<u64>, bool),
    Saved(usize, PathBuf),
}
impl Desktop {
    pub(super) fn log_command(&mut self, a: Inspect, w: &mut Window, cx: &mut Context<Self>) {
        if let Err(e) = self.handle_log(a, w, cx) {
            self.message = format!("{e:#}");
            if let Some(tool) = self.logs.as_mut() {
                tool.error = true;
            }
        }
        cx.notify();
    }
    fn handle_log(&mut self, a: Inspect, w: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        if self.busy.is_some() {
            if matches!(a, Cancel)
                && !self.saving
                && let Some(task) = self.busy.take()
            {
                self.request += 1;
                task.stop();
                self.message = tr(
                    "분석을 취소했습니다. 이전 결과를 유지합니다.",
                    "Analysis canceled. Previous results kept.",
                )
                .into();
            }
            return Ok(());
        }
        self.message.clear();
        if matches!(a, Start) {
            let path = cx.new(|cx| {
                InputState::new(w, cx).placeholder(tr("분석할 파일의 전체 경로", "Full file path"))
            });
            let search = cx.new(|cx| {
                InputState::new(w, cx).placeholder(tr(
                    "이름, 값 또는 번호 검색",
                    "Search names, values or numbers",
                ))
            });
            cx.subscribe_in(&search, w, |s, _, e: &InputEvent, w, cx| {
                if matches!(e, InputEvent::PressEnter { .. }) && s.logs.is_some() {
                    s.log_command(Filter, w, cx);
                }
            })
            .detach();
            self.logs = Some(LogTool {
                kind: Analysis::Transactions,
                path,
                search,
                reports: vec![],
                active: None,
                selecting: false,
                picker: 0,
                error: false,
            });
            w.focus(&self.focus, cx);
            return Ok(());
        }
        let output_dir = self.output_folder(cx);
        let tool = self
            .logs
            .as_mut()
            .context(tr("자료 분석을 먼저 여세요.", "Open analysis first."))?;
        tool.error = false;
        let mut job = None;
        match a {
            Back => {
                self.logs = None;
            }
            Mode(kind) => {
                tool.kind = kind;
                let i = tool.reports.iter().rposition(|r| r.index.kind == kind);
                tool.show(i, w, cx);
            }
            Picker(v) => {
                tool.selecting = false;
                tool.picker = if v == tool.picker { 0 } else { v };
            }
            Source(i) => {
                tool.picker = 0;
                if i == usize::MAX {
                    tool.selecting = !tool.selecting;
                } else if tool
                    .reports
                    .get(i)
                    .is_some_and(|r| r.index.kind == tool.kind)
                {
                    tool.show(Some(i), w, cx);
                }
            }
            Choose => {
                let dialog = rfd::FileDialog::new()
                    .set_parent(&*w)
                    .set_title(tool.kind.title());
                if let Some(path) = dialog.pick_file() {
                    tool.path.update(cx, |s, cx| {
                        s.set_value(path.to_string_lossy().into_owned(), w, cx)
                    });
                }
            }
            Run => {
                let path = PathBuf::from(locations::pasted(&tool.path.read(cx).value()));
                ensure!(
                    path.is_absolute(),
                    tr(
                        "분석할 파일의 전체 경로를 확인하세요.",
                        "Check the full file path."
                    )
                );
                self.message =
                    forensic_locale::ui_format!("{} 분석 중…", "Analyzing {}…", tool.kind.title());
                job = Some(Job::Open(tool.kind, path));
            }
            Export => {
                let Some(r) = tool.current().filter(|r| r.page.total > 0) else {
                    return Ok(());
                };
                let mut dialog = rfd::FileDialog::new()
                    .set_parent(&*w)
                    .set_title(tr(
                        "현재 원본의 검색 결과 CSV 저장",
                        "Save results from this source as CSV",
                    ))
                    .set_file_name(format!("{}.csv", tool.kind.title()))
                    .add_filter("CSV", &["csv"]);
                if let Some(dir) = output_dir.filter(|d| d.is_dir()) {
                    dialog = dialog.set_directory(dir);
                }
                if let Some(dest) = dialog.save_file() {
                    ensure!(
                        !dest.exists(),
                        tr("새 파일 이름을 지정하세요.", "Enter a new file name.")
                    );
                    self.message = tr(
                        "현재 원본의 검색 결과를 저장하고 있습니다.",
                        "Saving results for this source.",
                    )
                    .into();
                    job = Some(Job::Export(r.index.clone(), r.query.clone(), dest));
                }
            }
            Page(_) | Sort | SortValue | Filter | Headers(_) | Table(_) | Column(_) => {
                let text = tool.search.read(cx).value().to_string();
                let r = tool
                    .current()
                    .context(tr("먼저 분석을 시작하세요.", "Start analysis first."))?;
                let mut q = r.query.clone();
                q.start = 0;
                let mut keep = None;
                match a {
                    Page(pos) => {
                        ensure!(
                            pos < r.page.total && pos.is_multiple_of(LOG_LIMIT),
                            tr("페이지 범위를 확인하세요.", "Check the page range.")
                        );
                        q.start = pos;
                    }
                    Filter => q.text = text,
                    Table(i) => {
                        q = LogQuery {
                            table: i,
                            ..Default::default()
                        };
                    }
                    Column(i) => {
                        q.column = i;
                        q.order = 0;
                        q.by_value = false;
                        keep = r.page.rows.get(r.row).map(|item| item.at);
                    }
                    Sort | SortValue => {
                        let by_value = matches!(a, SortValue);
                        if q.by_value != by_value {
                            q.order = 0;
                        }
                        q.by_value = by_value;
                        q.order = match q.order {
                            0 => 1,
                            1 => -1,
                            _ => 0,
                        };
                        keep = r.page.rows.get(r.row).map(|item| item.at);
                        let rank = r.query.start + r.row;
                        let reverse = (r.query.order < 0) != (q.order < 0);
                        let target = if reverse {
                            r.page.total.saturating_sub(rank + 1)
                        } else {
                            rank
                        };
                        q.start = target / LOG_LIMIT * LOG_LIMIT;
                    }
                    Headers(yes) => {
                        q.headers = yes;
                        q.text.clear();
                        q.order = 0;
                    }
                    _ => unreachable!(),
                }
                self.message = tr("검색 결과를 확인하고 있습니다.", "Checking results.").into();
                job = Some(Job::Filter(
                    r.index.clone(),
                    q,
                    r.hex && !matches!(a, Headers(_)),
                    keep,
                ));
            }
            Start | Cancel => {}
            _ => {
                let r = tool
                    .current_mut()
                    .context(tr("먼저 분석을 시작하세요.", "Start analysis first."))?;
                match a {
                    Select(i) => r.select(i)?,
                    Hex(active) => {
                        r.hex = active && r.index.kind != Analysis::Tracker;
                        r.info = false;
                        r.scroll = ScrollHandle::new();
                    }
                    Info => {
                        r.info = !r.info;
                        r.scroll = ScrollHandle::new();
                    }
                    Time(i) => {
                        r.bytes = if let Some(span) = r.spans.get(i) {
                            r.part = Some(i);
                            Some(span.bytes.clone())
                        } else {
                            r.part = None;
                            Some(r.index.raw(&r.page.rows[r.row], 0)?)
                        };
                        r.scroll = ScrollHandle::new();
                        r.hex = true;
                        r.info = false;
                    }
                    Block(pos) => {
                        let item = r
                            .page
                            .rows
                            .get(r.row)
                            .context(tr("선택한 기록이 없습니다.", "No record selected."))?;
                        r.bytes = Some(r.index.raw(item, pos)?);
                        r.offset = pos;
                    }
                    _ => unreachable!(),
                }
            }
        }
        w.focus(&self.focus, cx);
        if let Some(job) = job {
            self.run_log(job, w, cx);
        }
        Ok(())
    }
    fn run_log(&mut self, job: Job, w: &mut Window, cx: &mut Context<Self>) {
        let cancel = view_logic::Cancel::default();
        self.busy = Some(cancel.clone());
        self.saving = matches!(job, Job::Export(..));
        self.request += 1;
        let request = self.request;
        let task = cx.background_executor().spawn(async move {
            match job {
                Job::Open(kind, path) => LogIndex::open(&path, kind, &cancel).and_then(|db| {
                    db.page(&LogQuery::default()).map(|p| {
                        Outcome::Report(Arc::new(db), LogQuery::default(), p, false, None, true)
                    })
                }),
                Job::Filter(db, mut q, hex, keep) => (|| {
                    if db.kind == Analysis::Tracker
                        && let Some(n) = keep
                    {
                        db.locate_tracker(&mut q, n)?;
                    }
                    let page = db.page(&q)?;
                    Ok(Outcome::Report(db, q, page, hex, keep, false))
                })(),
                Job::Export(db, q, path) => {
                    db.csv(&q, &path, &cancel).map(|n| Outcome::Saved(n, path))
                }
            }
        });
        cx.spawn_in(w, async move |s, cx| {
            let result = task.await;
            let _ = s.update_in(cx, |s, w, cx| {
                if request != s.request {
                    return;
                }
                s.saving = false;
                s.busy = None;
                let Some(tool) = s.logs.as_mut() else { return };
                match result {
                    Ok(Outcome::Report(db, q, page, hex, keep, opened)) => {
                        let mut report = match Report::load(db, q, page, hex, keep) {
                            Ok(r) => r,
                            Err(e) => {
                                tool.error = true;
                                s.message = format!("{e:#}");
                                cx.notify();
                                return;
                            }
                        };
                        if keep.is_some()
                            && let Some(old) = tool.current()
                            && let Some(prev) = old.page.rows.get(old.row)
                            && let Some(row) = report
                                .page
                                .rows
                                .iter()
                                .position(|row| row.at == prev.at && row.fields == prev.fields)
                        {
                            report.row = row;
                            report.fields = old.fields.clone();
                            report.bytes = old.bytes.clone();
                            report.offset = old.offset;
                            report.spans = std::mem::take(&mut tool.current_mut().unwrap().spans);
                            report.part = tool.current().unwrap().part;
                            report.list.scroll_to_item(row);
                        }
                        let i = if opened {
                            tool.reports.iter().position(|r| {
                                r.index.kind == report.index.kind
                                    && r.index.path == report.index.path
                            })
                        } else {
                            tool.active
                        };
                        let index = if let Some(i) = i {
                            tool.reports[i] = report;
                            i
                        } else {
                            tool.reports.push(report);
                            tool.reports.len() - 1
                        };
                        tool.show(Some(index), w, cx);
                        s.message.clear();
                    }
                    Ok(Outcome::Saved(n, path)) => {
                        s.message = forensic_locale::ui_format!(
                            "{n}건을 저장했습니다.  {}",
                            "Saved {n} rows.  {}",
                            path.display()
                        );
                        cx.reveal_path(&path);
                    }
                    Err(e) => {
                        tool.error = true;
                        s.message = format!("{e:#}");
                    }
                }
                w.focus(&s.focus, cx);
                cx.notify();
            });
        })
        .detach();
    }
    pub(super) fn log_keys(&mut self, k: &Keystroke, w: &mut Window, cx: &mut Context<Self>) {
        let tool = self.logs.as_ref().unwrap();
        let ctrl = k.modifiers.control;
        let key = k.key.as_str();
        if self.busy.is_some() {
            if key == "escape" {
                self.log_command(Cancel, w, cx);
            }
            cx.stop_propagation();
            return;
        }
        if key == "tab" {
            if k.modifiers.shift {
                w.focus_prev(cx);
            } else {
                w.focus_next(cx);
            }
            cx.stop_propagation();
            return;
        }
        if ctrl && matches!(key, "l" | "f") {
            let input = if key == "l" { &tool.path } else { &tool.search };
            input.update(cx, |s, cx| {
                s.focus(w, cx);
                s.select_all(w, cx);
            });
            cx.stop_propagation();
            return;
        }
        let input = tool.path.read(cx).focus_handle(cx).is_focused(w)
            || tool.search.read(cx).focus_handle(cx).is_focused(w);
        let chosen = tool.current();
        let a = match key {
            "escape" if input => {
                w.focus(&self.focus, cx);
                return;
            }
            "escape" if tool.picker != 0 => Picker(0),
            "escape" if tool.selecting => Source(usize::MAX),
            "escape" if chosen.is_some_and(|r| r.info) => Info,
            "escape" if chosen.is_some_and(|r| r.hex) => Hex(false),
            "escape" => Back,
            "o" if ctrl => Choose,
            "s" if ctrl => Export,
            "enter" if ctrl => Run,
            "enter" if !input && self.focus.is_focused(w) && chosen.is_some() => Hex(true),
            "up" | "down" if !input && chosen.is_some_and(|r| !r.page.rows.is_empty()) => {
                let r = chosen.unwrap();
                Select(if key == "up" {
                    r.row.saturating_sub(1)
                } else {
                    (r.row + 1).min(r.page.rows.len() - 1)
                })
            }
            _ => return,
        };
        self.log_command(a, w, cx);
        cx.stop_propagation();
    }
}
