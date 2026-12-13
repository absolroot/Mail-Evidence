use forensic_locale::tr;
mod criteria;
mod design;
mod discovery;
mod locations;
use discovery::{Find, Review};
mod classic;
mod log_tool;
mod menu;
mod model;
mod readout;
mod shell_icons;
mod surface;
mod widgets;
use shell_icons::{file_icon, record_icon};
#[cfg(feature = "capture")]
mod capture;
use anyhow::Result;
use forensic_ui::motion::{self, Cue, Motion};
#[cfg(feature = "capture")]
use gpui_kit::component::Theme;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    component::input::{InputEvent, InputState},
    *,
};
use model::{Action as Op, Case, Tab, View};
use std::{path::PathBuf, sync::Arc};
use view_logic::Cancel;
#[derive(Clone, Copy, PartialEq, Eq)]
enum Invalid {
    Usn,
    Offset,
}
pub use view_logic::Product;

#[derive(Clone)]
enum Cmd {
    Run(Op),
    Open,
    Choose(bool),
    Discover(Find),
    Review(Review),
    Index(IndexAction),
    Language(usize),
    ChooseMft,
    AddPath,
    FocusPath,
    ChooseOutput,
    Guide(usize),
    HideGuide,
    ToggleFolders,
    SourceHelp,
    Remove(usize),
    Settings,
    Resume,
    Cancel,
    Theme(bool),
    Motion,
    ResetQuery,
    Criteria(criteria::Change),
    Density,
    Paths,
    Search,
    Clear,
    Jump,
    Filters,
    Usn(bool),
    Copy(String),
    Save(bool),
    Batch(surface::BatchAction),
    Byte(usize),
    Menu(usize),
    Dismiss,
    Find,
    FocusJump,
    Detach,
    Logs(log_tool::Inspect),
    Classic(bool),
    Quit,
    Close,
}

struct ReturnPosition {
    settings: bool,
    list: ScrollHandle,
    details: ScrollHandle,
    previous: Option<ScrollHandle>,
    history: ScrollHandle,
    focus: Option<FocusHandle>,
    jump: String,
}
#[derive(Clone, Copy)]
enum IndexAction {
    Show,
    Apply,
    Close,
    Folder,
    Mode(view_logic::IndexMode),
    Reuse,
}

struct Desktop {
    index_before: Option<(view_logic::IndexPlan, bool)>,
    index_reuse: bool,
    index_mode: view_logic::IndexMode,
    index_folder: Entity<InputState>,
    product: Product,
    paths: Vec<PathBuf>,
    discovered: std::collections::HashSet<PathBuf>,
    case: Option<Case>,
    logs: Option<log_tool::LogTool>,
    detached: bool,
    batch: Option<surface::Batch>,
    finder: Option<discovery::Finder>,
    origins: view_logic::ImageOrigins,
    pending: Option<Case>,
    json: Option<forensic_ui::document::JsonDocument>,
    review_scroll: ScrollHandle,
    settings: bool,
    dark: bool,
    compact: bool,
    full_paths: bool,
    menu: Option<menu::OpenMenu>,
    message: String,
    invalid: Option<Invalid>,
    motion: Motion,
    effects: bool,
    allowed: bool,
    guide: Option<surface::Guide>,
    choosing_folder: bool,
    folders: ScrollHandle,
    sources: ScrollHandle,
    editors: Vec<locations::Editor>,
    output: Entity<InputState>,
    show_source_help: bool,
    changed_sources: bool,
    filters: bool,
    draft: Option<criteria::Draft>,
    usn: Entity<InputState>,
    splits: [Option<f32>; 3],
    resizing: Option<usize>,
    busy: Option<Cancel>,
    saving: bool,
    previous_details: Option<ScrollHandle>,
    positions: Vec<ReturnPosition>,
    request: u64,
    jump: Entity<InputState>,
    input: Entity<InputState>,
    focus: FocusHandle,
    list: ScrollHandle,
    details: ScrollHandle,
    history: ScrollHandle,
    image: Option<Arc<RenderImage>>,
}
impl Desktop {
    fn new(
        product: Product,
        paths: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::create(product, paths, None, window, cx)
    }
    fn create(
        product: Product,
        paths: Vec<PathBuf>,
        child: Option<Case>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let detached = child.is_some();
        let allowed = motion::system_allows_motion();
        if detached {
            window.set_window_title(tr("NTFS Tracer · 원본 Hex", "NTFS Tracer · Source hex"));
        } else {
            window.set_window_title(product.title());
            design::apply(forensic_ui::DEFAULT_DARK, window, cx);
            cx.set_reduce_motion(!allowed);
        }
        let input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(if product == Product::Ntfs {
                tr("파일 이름 검색", "File name")
            } else {
                tr("메일 검색", "Search mail")
            })
        });
        cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.command(Cmd::Search, window, cx);
            }
        })
        .detach();
        let jump = cx.new(|cx| {
            InputState::new(window, cx).placeholder(tr("오프셋 + 길이", "Offset + length"))
        });
        cx.subscribe_in(&jump, window, |this, _, event: &InputEvent, w, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.command(Cmd::Jump, w, cx);
            }
        })
        .detach();
        let usn =
            cx.new(|cx| InputState::new(window, cx).placeholder(tr("정확한 USN", "Exact USN")));
        cx.subscribe_in(&usn, window, |this, _, event: &InputEvent, w, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.command(Cmd::Usn(false), w, cx);
            }
        })
        .detach();
        let index_folder = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(tr("Windows 임시 폴더 사용", "Use Windows temp folder"))
        });
        cx.subscribe_in(&index_folder, window, |s, _, event: &InputEvent, w, cx| {
            if s.index_before.is_some() {
                match event {
                    InputEvent::Change => {
                        s.message.clear();
                        cx.notify();
                    }
                    InputEvent::PressEnter { .. } => {
                        s.command(Cmd::Index(IndexAction::Apply), w, cx)
                    }
                    _ => {}
                }
            }
        })
        .detach();
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Self {
            index_before: None,
            index_reuse: false,
            index_mode: Default::default(),
            index_folder,
            product,
            paths: locations::source_slots(product, paths),
            discovered: Default::default(),
            case: child,
            logs: None,
            detached,
            batch: None,
            finder: None,
            origins: Default::default(),
            pending: None,
            json: None,
            review_scroll: ScrollHandle::new(),
            settings: !detached,
            dark: forensic_ui::DEFAULT_DARK,
            compact: false,
            full_paths: true,
            menu: None,
            message: String::new(),
            invalid: None,
            motion: Motion::default(),
            effects: true,
            allowed,
            guide: None,
            choosing_folder: false,
            folders: ScrollHandle::new(),
            sources: ScrollHandle::new(),
            editors: Vec::new(),
            output: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(tr("저장할 때 폴더 선택", "Choose when saving"))
            }),
            show_source_help: false,
            changed_sources: false,
            filters: false,
            draft: None,
            usn,
            splits: [None; 3],
            resizing: None,
            busy: None,
            saving: false,
            previous_details: None,
            positions: Vec::new(),
            request: 0,
            jump,
            input,
            focus,
            list: ScrollHandle::new(),
            details: ScrollHandle::new(),
            history: ScrollHandle::new(),
            image: None,
        }
    }
    fn view(&self) -> &View {
        &self.case.as_ref().unwrap().view
    }
    fn accept(&mut self, case: Case, op: Option<&Op>, w: &mut Window, cx: &mut Context<Self>) {
        self.invalid = None;
        if op.is_none() {
            self.changed_sources = false;
            self.show_source_help = false;
            self.folders = ScrollHandle::new();
        }
        let entering = matches!(
            op,
            Some(Op::Follow(..) | Op::Compare | Op::IssueMail(_) | Op::Trace(_))
        ) || matches!(op, Some(Op::Report(..)))
            && self.case.as_ref().is_some_and(|s| s.view.report.is_none())
            || matches!(op, Some(Op::Nearby(_)))
                && self
                    .case
                    .as_ref()
                    .is_some_and(|s| s.view.query.nearby.is_none() || s.view.history.is_some());
        if entering {
            self.choosing_folder = false;
            self.positions.push(ReturnPosition {
                settings: self.settings,
                list: std::mem::take(&mut self.list),
                details: std::mem::take(&mut self.details),
                previous: self.previous_details.take(),
                history: std::mem::take(&mut self.history),
                // A transient button's auto-generated focus handle vanishes when its view is replaced.
                focus: [&self.input, &self.usn, &self.jump]
                    .into_iter()
                    .map(|input| input.read(cx).focus_handle(cx))
                    .find(|focus| focus.is_focused(w)),
                jump: self.jump.read(cx).value().to_string(),
            });
        } else if case.view.parent.is_none() && !matches!(op, Some(Op::Parent)) {
            self.positions.clear();
        }
        let was = self
            .case
            .as_ref()
            .map(|c| (&c.view.query, c.view.history.is_some(), c.view.tab));
        let changed = was.is_none_or(|(q, h, _)| {
            q.files != case.view.query.files
                || q.anomalies != case.view.query.anomalies
                || q.bookmarks != case.view.query.bookmarks
                || h != case.view.history.is_some()
        });
        if changed || self.settings {
            self.motion.start(Cue::Workspace, cx.reduce_motion());
        } else if was.is_some_and(|(_, _, tab)| tab != case.view.tab) {
            self.motion.start(Cue::Detail, cx.reduce_motion());
        } else if matches!(op, Some(Op::Save(..))) {
            self.motion.start(Cue::Feedback, cx.reduce_motion());
        }
        if !matches!(
            op,
            Some(Op::Save(..) | Op::ExportResults(..) | Op::Jump(..))
        ) {
            base::TextSelection::clear(w, cx);
            self.jump.update(cx, |state, cx| state.set_value("", w, cx));
        }
        if op.is_none() || matches!(op, Some(Op::Query(_))) {
            self.choosing_folder = false;
            self.list = ScrollHandle::new();
        }
        if matches!(op, Some(Op::History)) {
            self.history = ScrollHandle::new();
        }
        match op {
            Some(
                Op::History
                | Op::OpenSide(_)
                | Op::Inspect
                | Op::Original(..)
                | Op::Property(_)
                | Op::Mft(_),
            ) => {
                self.previous_details = Some(std::mem::take(&mut self.details));
            }
            Some(Op::Back) => self.details = self.previous_details.take().unwrap_or_default(),
            Some(
                Op::Save(..) | Op::ExportResults(..) | Op::CompareField(_) | Op::Bookmark | Op::Pin,
            ) => {}
            _ => {
                self.details = ScrollHandle::new();
                if case.view.return_to.is_none() {
                    self.previous_details = None;
                }
            }
        }
        if matches!(op, Some(Op::Parent))
            && let Some(saved) = self.positions.pop()
        {
            self.list = saved.list;
            self.history = saved.history;
            self.details = saved.details;
            self.previous_details = saved.previous;
            self.jump.update(cx, |i, cx| i.set_value(saved.jump, w, cx));
            w.focus(saved.focus.as_ref().unwrap_or(&self.focus), cx);
            self.settings = saved.settings;
        }
        if let Some(Op::Report(index, _)) = op {
            self.list.scroll_to_item(*index);
            self.settings = false;
        }
        if matches!(op, Some(Op::Nearby(_))) {
            self.list = ScrollHandle::new();
            if let Some(index) = case.view.selected {
                let row = if self.compact {
                    forensic_ui::ROW_DENSE
                } else {
                    forensic_ui::ROW_NORMAL
                };
                let half =
                    ((f32::from(w.viewport_size().height) - forensic_ui::caption::height(w) - 260.)
                        .max(0.)
                        / (row * 2.)) as usize;
                self.list.scroll_to_top_of_item(index.saturating_sub(half));
            }
        }
        if let Some(Op::CompareField(i)) = op {
            self.list.scroll_to_item(*i);
        }
        if matches!(op, Some(Op::Follow(..)))
            && let Some(index) = case.view.selected
        {
            self.list.scroll_to_item(index);
        }
        if matches!(op,Some(Op::Query(q)) if q.usn.is_none()&&q.nearby.is_none())
            && self
                .case
                .as_ref()
                .is_some_and(|c| c.view.query.usn.is_some())
        {
            self.usn.update(cx, |s, cx| s.set_value("", w, cx));
        }
        if op.is_none() || matches!(op, Some(Op::Query(_) | Op::Back)) {
            self.settings = false;
        }
        self.image = case.view.preview.as_ref().and_then(|p| {
            if p.text.is_some() {
                return None;
            }
            let img = image::RgbaImage::from_raw(p.width, p.height, p.bgra.clone())?;
            Some(Arc::new(RenderImage::new(vec![image::Frame::new(img)])))
        });
        self.message = if matches!(op, Some(Op::Save(..))) {
            tr("저장했습니다.", "Saved.").into()
        } else {
            String::new()
        };
        if op.is_none() {
            self.json = None;
        }
        Self::refresh_json(&mut self.json, &case.view, w, cx);
        self.case = Some(case);
    }
    fn refresh_json(
        json: &mut Option<forensic_ui::document::JsonDocument>,
        view: &View,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if view.tab == Tab::Json
            && let Some(content) = view
                .record()
                .map(|r| r.json())
                .or_else(|| view.mft_row().map(|r| r.json()))
            && json.as_ref().is_none_or(|doc| doc.text.as_ref() != content)
        {
            *json = Some(forensic_ui::document::JsonDocument::new(content, w, cx));
        }
    }
    fn open_arguments(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        if !paths.is_empty() {
            self.paths = locations::source_slots(self.product, paths);
            self.work(None, window, cx);
        }
    }
    fn work(&mut self, op: Option<Op>, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy.is_some() {
            return;
        }
        let cancellation = Cancel::default();
        self.invalid = None;
        self.saving = matches!(op, Some(Op::Save(..) | Op::ExportResults(..)));
        self.busy = Some(cancellation.clone());
        self.request += 1;
        let request = self.request;
        let paths = self.paths.clone();
        let product = self.product;
        let previous = self.case.clone();
        let origins = self.origins.clone();
        let plan = self.index_plan(cx);
        let reuse = self.index_reuse;
        self.message.clear();
        let job = cx.background_executor().spawn(async move {
            let result: Result<Case> = (|| {
                cancellation.check()?;
                if let Some(action) = &op {
                    let mut case = previous.ok_or_else(|| {
                        anyhow::anyhow!(tr("자료를 먼저 여세요.", "Open a source first."))
                    })?;
                    case.update(action.clone())?;
                    Ok(case)
                } else if product == Product::Mail {
                    Case::stage_mail(&paths, &origins, previous.as_ref(), &cancellation)
                } else {
                    if !reuse && plan == view_logic::IndexPlan::default() {
                        Case::open(product, &paths, &cancellation)
                    } else {
                        Case::open_plan(
                            product,
                            &paths,
                            &plan,
                            previous.as_ref().filter(|_| reuse),
                            &cancellation,
                        )
                    }
                }
            })();
            (result, op)
        });
        cx.spawn_in(window, async move |this, cx| {
            let (result, op) = job.await;
            let _ = this.update_in(cx, |this, w, cx| {
                if this.request != request {
                    return;
                }
                this.busy = None;
                this.saving = false;
                match result {
                    Ok(case) => {
                        if op.is_none() {
                            if this.product == Product::Mail && case.review_mail() {
                                this.pending = Some(case);
                                this.review_scroll = ScrollHandle::new();
                                w.focus(&this.focus, cx);
                                cx.notify();
                                return;
                            }
                            this.activate(case, w, cx);
                        } else {
                            this.accept(case, op.as_ref(), w, cx);
                        }
                        if !matches!(op, Some(Op::Parent)) {
                            w.focus(&this.focus, cx);
                        }
                        if matches!(op, Some(Op::Select(_) | Op::Query(_) | Op::Pin))
                            && let Some(i) = this.view().selected
                        {
                            this.list.scroll_to_item(i);
                        }
                    }
                    Err(e) => {
                        this.message = format!("{e:#}");
                        if matches!(op, Some(Op::Jump(..))) {
                            this.invalid = Some(Invalid::Offset);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn switch_language(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        forensic_locale::choose(index);
        #[cfg(not(feature = "capture"))]
        if let Some(file) = language_file(self.product)
            && let Some(parent) = file.parent()
            && std::fs::create_dir_all(parent).is_ok()
        {
            let _ = std::fs::write(
                file,
                forensic_locale::LANGUAGES[forensic_locale::current()].0,
            );
        }
        let mail = self.product == Product::Mail;
        let query = if mail {
            tr("메일 검색", "Search mail")
        } else {
            tr("파일 이름 검색", "File name")
        };
        let inputs = [
            (&self.input, query),
            (&self.jump, tr("오프셋 + 길이", "Offset + length")),
            (&self.usn, tr("정확한 USN", "Exact USN")),
            (
                &self.index_folder,
                tr("Windows 임시 폴더 사용", "Use Windows temp folder"),
            ),
            (
                &self.output,
                tr("저장할 때 폴더 선택", "Choose when saving"),
            ),
        ];
        for (input, hint) in inputs.into_iter().chain(
            self.editors
                .iter()
                .enumerate()
                .map(|(i, e)| (&e.input, locations::source_hint(mail, i))),
        ) {
            input.update(cx, |s, cx| s.set_placeholder(hint, w, cx));
        }
        if let Some(case) = &self.case {
            Self::refresh_json(&mut self.json, &case.view, w, cx);
        }
        self.message.clear();
        self.invalid = None;
        cx.refresh_windows();
    }

    fn command(&mut self, cmd: Cmd, w: &mut Window, cx: &mut Context<Self>) {
        if self.logs.is_some() {
            match cmd {
                Cmd::Logs(a) => self.log_command(a, w, cx),
                Cmd::Byte(i) => {
                    if let Some(e) = self
                        .logs
                        .as_mut()
                        .and_then(|t| t.current_mut())
                        .and_then(|r| r.bytes.as_mut())
                    {
                        let _ = e.select(e.base + i as u64, 1);
                        w.focus(&self.focus, cx);
                        cx.notify();
                    }
                }
                Cmd::Copy(text) => {
                    readout::copy(text, cx);
                    self.message = tr("복사했습니다.", "Copied.").into();
                    cx.notify();
                }
                _ => {}
            }
            return;
        }
        if self.busy.is_some() && !matches!(cmd, Cmd::Cancel) {
            return;
        }
        if self.batch.is_some() && !matches!(cmd, Cmd::Batch(_) | Cmd::Copy(_)) {
            return;
        }
        if self.pending.is_some() && !matches!(cmd, Cmd::Review(_) | Cmd::Copy(_)) {
            return;
        }
        if self.finder.is_some() && !matches!(cmd, Cmd::Discover(_) | Cmd::Copy(_) | Cmd::Cancel) {
            return;
        }
        if self.draft.is_some() && !matches!(cmd, Cmd::Criteria(_)) {
            return;
        }
        if let Cmd::Menu(which) = cmd {
            if self.menu.as_ref().is_some_and(|m| m.which == which) {
                self.dismiss_menu(w, cx)
            } else {
                self.open_menu(which, false, w, cx)
            }
            return;
        }
        self.dismiss_menu(w, cx);
        match cmd {
            Cmd::Menu(_) | Cmd::Dismiss => {}
            Cmd::Language(index) => self.switch_language(index, w, cx),
            Cmd::Index(which) => self.index_command(which, w, cx),
            Cmd::Logs(a) => self.log_command(a, w, cx),
            Cmd::Guide(topic) => self.show_guide(Some(topic), w, cx),
            Cmd::HideGuide => self.show_guide(None, w, cx),
            Cmd::Criteria(change) => self.criteria_change(change, w, cx),
            Cmd::Find => {
                self.choosing_folder = false;
                self.input.update(cx, |s, cx| {
                    s.focus(w, cx);
                    s.select_all(w, cx);
                })
            }
            Cmd::Detach => {
                if let Some(case) = self.case.as_ref().filter(|c| {
                    self.product == Product::Ntfs
                        && !self.detached
                        && c.view.tab == Tab::Hex
                        && c.view.evidence.is_some()
                }) && let Err(error) = Self::evidence_window(case.clone(), false, cx)
                {
                    self.message = forensic_locale::ui_format!(
                        "원본 창을 열지 못했습니다. {error}",
                        "Could not open the source window. {error}"
                    );
                }
            }
            Cmd::FocusJump => self.jump.update(cx, |s, cx| {
                s.focus(w, cx);
                s.select_all(w, cx);
            }),
            Cmd::Classic(with_sources) => {
                if let Err(error) = self.open_classic(with_sources) {
                    self.message = forensic_locale::ui_format!(
                        "기존 앱을 열 수 없습니다. {error}",
                        "Could not start Classic. {error}"
                    );
                }
                cx.notify();
            }
            Cmd::Quit => w.remove_window(),
            Cmd::Run(action) => self.work(Some(action), w, cx),
            Cmd::Theme(dark) => {
                if self.dark != dark {
                    self.dark = dark;
                    design::apply(dark, w, cx);
                    cx.refresh_windows();
                }
            }
            Cmd::Motion => {
                self.allowed = motion::system_allows_motion();
                if self.allowed {
                    self.effects = !self.effects;
                }
                cx.set_reduce_motion(!self.effects || !self.allowed);
                self.motion.finish();
            }
            Cmd::ResetQuery => {
                let mut q = self.view().query.clone();
                q.text.clear();
                q.conditions = Arc::default();
                q.reasons = 0;
                q.usn = None;
                q.start = 0;
                q.source = None;
                q.folder = None;
                q.include_children = false;
                self.input.update(cx, |i, cx| i.set_value("", w, cx));
                self.usn.update(cx, |i, cx| i.set_value("", w, cx));
                self.work(Some(Op::Query(q)), w, cx);
            }
            Cmd::ToggleFolders => {
                self.choosing_folder = !self.choosing_folder;
                w.focus(&self.focus, cx);
            }
            Cmd::Paths => self.full_paths = !self.full_paths,
            Cmd::Density => self.compact = !self.compact,
            Cmd::Cancel if self.saving => {}
            Cmd::Cancel => {
                if let Some(cancel) = self.busy.take() {
                    cancel.stop();
                    self.request += 1;
                    self.message = tr("작업을 취소했습니다.", "Canceled.").into();
                }
            }
            Cmd::Open => self.analyze_locations(w, cx),
            Cmd::ChooseOutput => {
                let mut dialog = rfd::FileDialog::new()
                    .set_parent(&*w)
                    .set_title(tr("기본 저장 폴더 선택", "Select default export folder"));
                if let Some(dir) = self.output_folder(cx).filter(|dir| dir.is_dir()) {
                    dialog = dialog.set_directory(dir);
                }
                if let Some(path) = dialog.pick_folder() {
                    self.output.update(cx, |field, cx| {
                        field.set_value(path.to_string_lossy().into_owned(), w, cx)
                    });
                    self.message.clear();
                }
            }
            Cmd::FocusPath => {
                self.settings = true;
                base::TextSelection::clear(w, cx);
                self.sync_sources(w, cx);
                self.sources.scroll_to_item(0);
                self.editors[0].input.update(cx, |s, cx| {
                    s.focus(w, cx);
                    s.select_all(w, cx);
                });
            }
            Cmd::AddPath => {
                if !self.paths.is_empty()
                    && self.paths.last().is_some_and(|p| !p.as_os_str().is_empty())
                {
                    self.paths.push(PathBuf::new());
                }
                self.sync_sources(w, cx);
                let i = self.editors.len() - 1;
                self.editors[i]
                    .input
                    .update(cx, |field, cx| field.focus(w, cx));
                self.sources.scroll_to_item(i * 2);
            }
            Cmd::Close => {
                self.case = None;
                self.json = None;
                self.positions.clear();
                self.changed_sources = true;
                self.show_source_help = false;
                self.invalid = None;
                self.sources = ScrollHandle::new();
                self.image = None;
                self.settings = true;
                self.paths.clear();
                self.editors.clear();
                self.discovered.clear();
                self.choosing_folder = false;
                self.filters = false;
                self.origins.clear();
                self.previous_details = None;
                for field in [&self.input, &self.usn, &self.jump] {
                    field.update(cx, |s, cx| s.set_value("", w, cx));
                }
                base::TextSelection::clear(w, cx);
                w.focus(&self.focus, cx);
                self.message.clear();
            }
            Cmd::Settings if self.settings => {}
            Cmd::Settings => {
                self.choosing_folder = false;
                base::TextSelection::clear(w, cx);
                self.allowed = motion::system_allows_motion();
                cx.set_reduce_motion(!self.allowed || !self.effects);
                self.motion.start(Cue::Workspace, cx.reduce_motion());
                self.settings = true;
                self.invalid = None;
                self.message.clear();
            }
            Cmd::Resume => {
                self.settings = self.case.is_none();
                self.motion.start(Cue::Workspace, cx.reduce_motion());
                self.message.clear();
            }
            Cmd::SourceHelp => self.show_source_help = !self.show_source_help,
            Cmd::ChooseMft => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_parent(&*w)
                    .set_title(tr(
                        "같은 볼륨에서 수집한 $MFT 선택",
                        "Select $MFT from the same volume",
                    ))
                    .pick_file()
                {
                    if self.paths.first() == Some(&path) {
                        self.message = tr(
                            "변경 저널과 다른 파일을 선택하세요.",
                            "Choose a file other than the change journal.",
                        )
                        .into();
                    } else {
                        self.changed_sources = true;
                        if self.paths.is_empty() {
                            self.paths.push(PathBuf::new());
                        }
                        self.paths.truncate(1);
                        self.paths.push(path);
                        self.message.clear();
                    }
                }
            }
            Cmd::Remove(index) => {
                self.changed_sources = true;
                self.message.clear();
                if self.product == Product::Ntfs && index == 0 {
                    self.discovered.remove(&self.paths[0]);
                    self.paths[0] = PathBuf::new();
                } else {
                    self.discovered.remove(&self.paths.remove(index));
                }
            }
            Cmd::Discover(action) => self.discover(action, w, cx),
            Cmd::Review(action) => self.review(action, w, cx),
            Cmd::Choose(true) if self.product == Product::Mail => self.discover(Find::Open, w, cx),
            Cmd::Choose(folder) => {
                let mail = self.product == Product::Mail;
                let dialog = rfd::FileDialog::new()
                    .set_title(tr("분석할 원본 선택", "Select source files"))
                    .set_parent(&*w);
                let files = if folder {
                    dialog
                        .pick_folder()
                        .and_then(|p| std::fs::read_dir(p).ok())
                        .map(|files| {
                            files
                                .flatten()
                                .map(|f| f.path())
                                .filter(|p| {
                                    p.is_file()
                                        && (p.file_name().is_some_and(|n| n == "$J")
                                            || view_logic::is_mft(p))
                                })
                                .collect::<Vec<_>>()
                        })
                } else if mail {
                    dialog.pick_files()
                } else {
                    dialog.pick_file().map(|p| vec![p])
                };
                if let Some(mut files) = files {
                    self.invalid = None;
                    self.settings = true;
                    if mail {
                        self.merge_mail(files, false, w, cx);
                        cx.notify();
                        return;
                    }
                    if folder {
                        files.sort_by_key(|path| view_logic::is_mft(path));
                    }
                    if files.is_empty() {
                        self.message = tr(
                            "이 폴더에서 지원하는 자료를 찾지 못했습니다.",
                            "No supported files in this folder.",
                        )
                        .into();
                    } else {
                        let pending_mft =
                            if self.paths.first().is_some_and(|p| p.as_os_str().is_empty()) {
                                self.paths.get(1).cloned()
                            } else {
                                None
                            };
                        self.paths.clear();
                        self.discovered.clear();
                        self.changed_sources = true;
                        for p in files {
                            if !folder {
                                self.discovered.remove(&p);
                            }
                            if !self.paths.contains(&p) {
                                if folder {
                                    self.discovered.insert(p.clone());
                                }
                                self.paths.push(p)
                            }
                        }
                        if self.paths.len() == 1
                            && !view_logic::is_mft(&self.paths[0])
                            && let Some(path) = pending_mft
                        {
                            self.paths.push(path);
                        }
                        self.paths =
                            locations::source_slots(self.product, std::mem::take(&mut self.paths));
                        self.message = if folder {
                            tr(
                                "폴더에서 찾은 파일을 확인하세요.",
                                "Review the files found in this folder.",
                            )
                            .into()
                        } else {
                            String::new()
                        };
                    }
                }
            }
            Cmd::Clear | Cmd::Search => {
                if self.case.is_some() {
                    if matches!(cmd, Cmd::Clear) {
                        self.input.update(cx, |s, cx| s.set_value("", w, cx));
                    }
                    let mut query = self.view().query.clone();
                    query.start = 0;
                    query.text = self.input.read(cx).value().to_string();
                    self.work(Some(Op::Query(query)), w, cx);
                }
            }
            Cmd::Batch(action) => self.manage_batch(action, w, cx),
            Cmd::Save(one) => {
                if let Some(c) = &self.case {
                    let name = match (self.product, one) {
                        (Product::Ntfs, false) if c.view.mft.is_some() => "mft-results.csv",
                        (Product::Ntfs, false) if c.view.query.nearby.is_some() => {
                            "nearby-records.csv"
                        }
                        (Product::Ntfs, false) => "search-results.csv",
                        (Product::Ntfs, true) => "file-history.csv",
                        (Product::Mail, false)
                            if c.view.message().is_some_and(|m| m.format == "Msg") =>
                        {
                            "selected-message.msg"
                        }
                        (Product::Mail, false) => "selected-message.eml",
                        (Product::Mail, true) => c
                            .view
                            .file()
                            .and_then(|f| std::path::Path::new(&f.name).file_name()?.to_str())
                            .unwrap_or("attachment.bin"),
                    };
                    let mut dialog = rfd::FileDialog::new().set_parent(&*w).set_file_name(name);
                    if let Some(dir) = self.output_folder(cx) {
                        if !dir.is_absolute() || !dir.is_dir() {
                            self.message = tr(
                                "설정에서 기본 저장 폴더를 확인하세요.",
                                "Check the default export folder in Settings.",
                            )
                            .into();
                            cx.notify();
                            return;
                        }
                        dialog = dialog.set_directory(dir);
                    }
                    if let Some(path) = dialog.save_file() {
                        self.work(Some(Op::Save(path, one)), w, cx);
                    }
                }
            }
            Cmd::Copy(text) => {
                self.invalid = None;
                self.motion.start(Cue::Feedback, cx.reduce_motion());
                readout::copy(text, cx);
                self.message = tr("복사했습니다.", "Copied.").into();
            }
            Cmd::Filters => {
                self.filters = !self.filters;
                if self.filters {
                    self.motion.start(Cue::Filter, cx.reduce_motion());
                }
                if self.invalid == Some(Invalid::Usn) {
                    self.invalid = None;
                    self.message.clear();
                }
            }
            Cmd::Usn(clear) => {
                let mut q = self.view().query.clone();
                let value = self.usn.read(cx).value().to_string();
                if clear || value.trim().is_empty() {
                    q.usn = None;
                    self.usn.update(cx, |s, cx| s.set_value("", w, cx));
                } else {
                    let s = value.trim();
                    let parsed =
                        if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
                            i64::from_str_radix(hex, 16)
                        } else {
                            s.parse::<i64>()
                        };
                    let Some(n) = parsed.ok().filter(|n| *n >= 0) else {
                        self.invalid = Some(Invalid::Usn);
                        self.message = tr(
                            "USN은 0 이상의 10진수 또는 0x로 시작하는 16진수로 입력하세요.",
                            "Use a nonnegative decimal or a hexadecimal USN starting with 0x.",
                        )
                        .into();
                        cx.notify();
                        return;
                    };
                    q.usn = Some(n);
                }
                q.start = 0;
                self.work(Some(Op::Query(q)), w, cx);
            }
            Cmd::Jump => {
                let value = self.jump.read(cx).value().to_string();
                match view_logic::parse_range(&value) {
                    Ok((at, len)) => self.work(Some(Op::Jump(at, len)), w, cx),
                    Err(e) => {
                        self.invalid = Some(Invalid::Offset);
                        self.message = e.to_string();
                    }
                }
            }
            Cmd::Byte(i) => {
                if self.invalid.take().is_some() {
                    self.message.clear();
                }
                if let Some(e) = self.case.as_mut().and_then(|c| c.view.evidence.as_mut()) {
                    let _ = e.select(e.base + i as u64, 1);
                }
                w.focus(&self.focus, cx);
            }
        }
        cx.notify();
    }
    fn key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        let key = k.key.as_str();
        if self.logs.is_some() {
            self.log_keys(k, w, cx);
            return;
        }
        if self.busy.is_some() {
            if key == "escape" && !self.saving {
                self.command(Cmd::Cancel, w, cx);
            }
            cx.stop_propagation();
            return;
        }
        if self.index_before.is_some() {
            match key {
                "escape" => self.command(Cmd::Index(IndexAction::Close), w, cx),
                "tab" if k.modifiers.shift => w.focus_prev(cx),
                "tab" => w.focus_next(cx),
                "l" if k.modifiers.control => self.index_folder.update(cx, |s, cx| {
                    s.focus(w, cx);
                    s.select_all(w, cx);
                }),
                _ => return,
            }
            cx.stop_propagation();
            return;
        }
        if self.detached {
            self.evidence_key(k, w, cx);
            return;
        }
        if key == "g"
            && k.modifiers.control
            && k.modifiers.shift
            && !self.settings
            && self.product == Product::Ntfs
            && self.case.as_ref().is_some_and(|c| c.view.tab == Tab::Hex)
        {
            self.command(Cmd::Detach, w, cx);
            cx.stop_propagation();
            return;
        }
        if self.batch.is_some() {
            use surface::BatchAction::*;
            let action = match key {
                "escape" => Back,
                "l" if k.modifiers.control => Focus,
                "enter" if k.modifiers.control => Run,
                _ => return,
            };
            self.command(Cmd::Batch(action), w, cx);
            cx.stop_propagation();
            return;
        }
        if self.finder.is_some() || self.pending.is_some() {
            if self.intake_key(k, w, cx) {
                cx.stop_propagation();
            }
            return;
        }
        if self.guide.is_some() {
            self.guide_key(k, w, cx);
            return;
        }
        if self.draft.is_some() {
            self.criteria_key(k, w, cx);
            return;
        }
        if key == "f1" {
            self.command(Cmd::Guide(0), w, cx);
            cx.stop_propagation();
            return;
        }
        if self.menu_key(k, w, cx) {
            cx.stop_propagation();
            return;
        }
        if key == "escape" && !self.settings && self.choosing_folder {
            self.choosing_folder = false;
            w.focus(&self.focus, cx);
            cx.notify();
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
        if key == "escape" && base::TextSelection::has_selection(w, cx) {
            base::TextSelection::clear(w, cx);
            cx.stop_propagation();
            return;
        }
        if self.settings {
            if key == "escape" {
                self.command(
                    if self.busy.is_some() {
                        Cmd::Cancel
                    } else {
                        Cmd::Resume
                    },
                    w,
                    cx,
                )
            }
            if key == "enter" && self.focus.is_focused(w) && !self.paths.is_empty() {
                self.command(Cmd::Open, w, cx)
            }
            return;
        }
        if !self.focus.is_focused(w) {
            if key == "escape" {
                w.focus(&self.focus, cx);
            }
            return;
        }
        let v = self.view();
        let cmd = match key {
            "up" | "down" if v.report.is_some() => {
                let count = self.case.as_ref().unwrap().info.sources.len();
                let i = v.report.as_ref().unwrap().source;
                let next = i
                    .saturating_add_signed(if key == "up" { -1 } else { 1 })
                    .min(count - 1);
                (i != next).then_some(Cmd::Run(Op::Report(next, 0)))
            }
            "c" if k.modifiers.control => {
                let picked = base::TextSelection::selected_text(w, cx);
                let value = if !picked.is_empty() {
                    Some(picked)
                } else if v.tab == Tab::Hex {
                    v.evidence.as_ref().map(|e| e.hex())
                } else if v.tab == Tab::Json {
                    self.json.as_ref().map(|doc| doc.text.to_string())
                } else {
                    v.record()
                        .map(|r| r.path())
                        .or_else(|| {
                            v.mft_row()
                                .filter(|r| r.name.is_some())
                                .map(|r| r.path.clone())
                        })
                        .or_else(|| v.message().map(|m| m.name.clone()))
                };
                value.map(Cmd::Copy)
            }
            "escape" if v.return_to.is_some() || v.mft_return.is_some() => Some(Cmd::Run(Op::Back)),
            "escape" if v.tab == Tab::Body && v.html.is_some() => Some(Cmd::Run(Op::Html(None))),
            "escape" if v.parent.is_some() => Some(Cmd::Run(Op::Parent)),
            "left" | "right" if v.comparison.is_some() && v.tab != Tab::Hex => {
                Some(Cmd::Run(Op::OpenSide(usize::from(key == "right"))))
            }
            "enter" if v.comparison.is_some() => Some(Cmd::Run(if v.tab == Tab::Hex {
                Op::Back
            } else {
                Op::OpenSide(v.active.1)
            })),
            "enter" if v.mft_return.is_some() => Some(Cmd::Run(Op::Back)),
            "enter" if v.history.is_some() => Some(Cmd::Run(Op::Tab(Tab::Hex))),
            "enter" if v.query.nearby.is_some() => Some(Cmd::Run(Op::Tab(Tab::Hex))),
            "enter" if v.mft_row().is_some() => Some(Cmd::Run(Op::Tab(Tab::Hex))),
            "enter" if v.record().is_some() => Some(Cmd::Run(Op::History)),
            "enter"
                if (v.tab == Tab::Findings && v.evidence.is_some())
                    || (v.tab == Tab::Attachments && v.file().is_some()) =>
            {
                Some(Cmd::Run(Op::Inspect))
            }
            "up" | "down" | "left" | "right" => {
                let step = if key == "up" || key == "left" { -1 } else { 1 };
                if let Some(pair) = &v.comparison {
                    (v.tab != Tab::Hex).then(|| {
                        Cmd::Run(Op::CompareField(
                            v.active
                                .0
                                .saturating_add_signed(step)
                                .min(pair.fields.len() - 1),
                        ))
                    })
                } else if let Some(h) = &v.history {
                    let (i, k) = v.active;
                    if key == "up" || key == "down" {
                        Some(Cmd::Run(Op::Activity(
                            i.saturating_add_signed(step).min(h.len() - 1),
                            0,
                        )))
                    } else {
                        Some(Cmd::Run(Op::Activity(
                            i,
                            k.saturating_add_signed(step).min(h[i].sources.len() - 1),
                        )))
                    }
                } else if matches!(key, "up" | "down") {
                    v.selected.map(|i| {
                        Cmd::Run(Op::Select(i.saturating_add_signed(step).min(v.len() - 1)))
                    })
                } else {
                    None
                }
            }
            _ => None,
        };
        if let Some(command) = cmd {
            self.command(command, w, cx);
            cx.stop_propagation();
        }
    }
}
impl Drop for Desktop {
    fn drop(&mut self) {
        if let Some(c) = &self.busy {
            c.stop();
        }
    }
}

const WINDOW_HEIGHT: f32 = 736. + forensic_ui::caption::HEIGHT;
#[cfg(not(feature = "capture"))]
fn language_file(product: Product) -> Option<PathBuf> {
    let name = if product == Product::Mail {
        "MailEvidence"
    } else {
        "NtfsTracer"
    };
    Some(
        PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
            .join("Absolroot")
            .join(name)
            .join("Desktop")
            .join("language.txt"),
    )
}
pub fn run(product: Product) {
    #[cfg(not(feature = "capture"))]
    if let Some(code) = language_file(product).and_then(|f| std::fs::read_to_string(f).ok())
        && let Some(i) = forensic_locale::LANGUAGES
            .iter()
            .position(|x| x.0 == code.trim())
    {
        forensic_locale::choose(i);
    }
    let paths = std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .collect::<Vec<_>>();
    #[cfg(feature = "capture")]
    if let Ok(dst) = std::env::var("FORENSIC_CAPTURE") {
        capture::run(product, paths, dst);
        return;
    }
    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            let bounds = Bounds::centered(None, size(px(1280.), px(WINDOW_HEIGHT)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(820.), px(500.))),
                ..forensic_ui::caption::options()
            };
            gpui_kit::open_window(options, cx, move |window, cx| {
                let desktop = cx.new(|cx| Desktop::new(product, Vec::new(), window, cx));
                desktop.update(cx, |app, cx| app.open_arguments(paths, window, cx));
                desktop
            })
            .unwrap_or_else(|error| {
                panic!(
                    "{} {error}",
                    tr("창을 열 수 없습니다.", "Cannot open the window.")
                )
            });
        });
}
