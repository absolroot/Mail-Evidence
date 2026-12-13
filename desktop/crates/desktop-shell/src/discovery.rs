use super::*;
use forensic_locale::tr;
use locations::path_key;
use std::collections::{HashMap, HashSet};
use view_logic::{OutlookLocations, Scan, SearchTarget};

#[derive(Clone, Copy)]
pub(super) enum Review {
    Edit,
    Resume,
    Use,
}
#[derive(Clone, Copy)]
pub(super) enum Find {
    Open,
    Close,
    Browse,
    Local,
    Image,
    Volume(usize),
    Destination,
    Entire,
    Outlook,
    Scope(usize),
    Recurse,
    Search,
    Toggle(usize),
    All,
    Page(usize),
    Add,
}
pub(super) const PAGE: usize = 50;
pub(super) struct Finder {
    pub input: Entity<InputState>,
    _subscription: Subscription,
    pub recurse: bool,
    pub image: bool,
    pub disk: Option<view_logic::ImageScan>,
    pub destination: Entity<InputState>,
    pub outlook: Option<OutlookLocations>,
    pub scope: Option<usize>,
    pub scan: Option<Scan>,
    pub existing: HashSet<usize>,
    pub checked: HashSet<usize>,
    pub start: usize,
    pub scroll: ScrollHandle,
}
impl Finder {
    fn reset(&mut self) {
        self.scan = None;
        self.disk = None;
        self.checked.clear();
        self.existing.clear();
        self.start = 0;
        self.scroll = ScrollHandle::new();
    }
    fn targets(&self, cx: &App) -> Vec<SearchTarget> {
        if let Some(o) = &self.outlook {
            return match self.scope {
                Some(i) => o.targets.get(i).cloned().into_iter().collect(),
                None => o.targets.clone(),
            };
        }
        vec![SearchTarget {
            path: PathBuf::from(locations::pasted(&self.input.read(cx).value())),
            recurse: self.recurse,
            is_file: false,
        }]
    }
}
enum ResultSet {
    Scope(OutlookLocations),
    Files(Scan),
}
impl Desktop {
    pub(super) fn merge_mail(
        &mut self,
        files: Vec<PathBuf>,
        found: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.paths.retain(|p| !p.as_os_str().is_empty());
        let mut keys: HashMap<_, _> = self
            .paths
            .iter()
            .enumerate()
            .map(|(i, p)| (path_key(p), i))
            .collect();
        let start = self.paths.len();
        for path in files {
            let key = path_key(&path);
            if let Some(&i) = keys.get(&key) {
                if !found {
                    self.discovered.remove(&self.paths[i]);
                }
                continue;
            }
            keys.insert(key, self.paths.len());
            if found {
                self.discovered.insert(path.clone());
            }
            self.paths.push(path);
        }
        self.settings = true;
        self.message.clear();
        if self.paths.len() > start {
            self.changed_sources = true;
            self.sync_sources(w, cx);
            self.sources.scroll_to_item(start);
        }
        w.focus(&self.focus, cx);
    }
    pub(super) fn activate(&mut self, case: Case, w: &mut Window, cx: &mut Context<Self>) {
        if self.product == Product::Mail {
            self.paths = case
                .info
                .sources
                .iter()
                .map(|s| s.selected_path.clone().unwrap_or_else(|| s.path.clone()))
                .collect();
            self.discovered.retain(|p| self.paths.contains(p));
        }
        self.input
            .update(cx, |s, cx| s.set_value(case.view.query.text.clone(), w, cx));
        self.usn.update(cx, |s, cx| s.set_value("", w, cx));
        self.filters = false;
        self.accept(case, None, w, cx);
        if let Some(i) = self.view().selected {
            self.list.scroll_to_item(i);
        }
        w.focus(&self.focus, cx);
    }
    pub(super) fn review(&mut self, choice: Review, w: &mut Window, cx: &mut Context<Self>) {
        let Some(case) = self.pending.take() else {
            return;
        };
        base::TextSelection::clear(w, cx);
        self.message.clear();
        match choice {
            Review::Use if !case.empty_mail() => self.activate(case, w, cx),
            Review::Resume if self.case.is_some() => self.settings = false,
            _ => self.settings = true,
        }
        w.focus(&self.focus, cx);
    }
    pub(super) fn intake_key(
        &mut self,
        k: &Keystroke,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        match k.key.as_str() {
            "enter"
                if self.finder.as_ref().is_some_and(|f| {
                    f.outlook.is_none() && f.input.read(cx).focus_handle(cx).is_focused(w)
                }) =>
            {
                self.command(Cmd::Discover(Find::Search), w, cx)
            }
            "escape" if self.pending.is_some() => self.command(Cmd::Review(Review::Edit), w, cx),
            "escape" => self.command(Cmd::Discover(Find::Close), w, cx),
            "tab" if k.modifiers.shift => w.focus_prev(cx),
            "tab" => w.focus_next(cx),
            "l" if k.modifiers.control
                && self.finder.as_ref().is_some_and(|f| f.outlook.is_none()) =>
            {
                self.finder.as_ref().unwrap().input.update(cx, |s, cx| {
                    s.focus(w, cx);
                    s.select_all(w, cx);
                });
            }
            _ => return false,
        }
        true
    }
    fn image_job(&mut self, action: Find, w: &mut Window, cx: &mut Context<Self>) {
        let f = self.finder.as_mut().unwrap();
        let image = PathBuf::from(locations::pasted(&f.input.read(cx).value()));
        let image_path = image.clone();
        let volume = f.disk.as_ref().and_then(|d| match action {
            Find::Volume(i) => d.volumes.get(i).map(|v| v.id.clone()),
            _ => Some(d.id.clone()),
        });
        let dest = PathBuf::from(locations::pasted(&f.destination.read(cx).value()));
        let entire = matches!(action, Find::Entire);
        let extract = matches!(action, Find::Add);
        let files = if extract {
            let Some(disk) = &f.disk else {
                return;
            };
            if f.checked.is_empty() {
                return;
            }
            disk.files
                .iter()
                .enumerate()
                .filter(|(i, _)| f.checked.contains(i))
                .map(|(_, h)| h.clone())
                .collect::<Vec<_>>()
        } else {
            vec![]
        };
        self.request += 1;
        let request = self.request;
        let cancel = Cancel::default();
        self.busy = Some(cancel.clone());
        w.focus(&self.focus, cx);
        enum Done {
            Scan(view_logic::ImageScan),
            Files(view_logic::ImageExport),
        }
        let job = cx.background_executor().spawn(async move {
            if extract {
                view_logic::extract_image(
                    &image,
                    volume.as_deref().unwrap_or_default(),
                    &files,
                    &dest,
                    &cancel,
                )
                .map(Done::Files)
            } else {
                view_logic::image_scan(&image, volume.as_deref(), entire, &cancel).map(Done::Scan)
            }
        });
        cx.spawn_in(w, async move |s, cx| {
            let result = job.await;
            let _ = s.update_in(cx, |s, w, cx| {
                if request != s.request {
                    return;
                }
                s.busy = None;
                let Some(f) = s.finder.as_mut() else {
                    return;
                };
                match result {
                    Ok(Done::Scan(disk)) => {
                        f.reset();
                        let hits = disk
                            .files
                            .iter()
                            .map(|item| view_logic::Candidate {
                                path: item.path.clone(),
                                length: Some(item.length),
                                root: PathBuf::new(),
                            })
                            .collect();
                        let mut issues = disk.warnings.clone();
                        if disk.unread_entries > 0 {
                            issues.push(forensic_locale::ui_format!(
                                "판독하지 못한 항목 {}건",
                                "Unreadable items ({})",
                                disk.unread_entries
                            ));
                        }
                        if let Some(v) = disk.volumes.iter().find(|v| v.id == disk.id) {
                            for (i, entry) in disk.files.iter().enumerate() {
                                if s.paths.iter().any(|p| {
                                    s.origins.get(p).is_some_and(|o| {
                                        o.image_path == image_path
                                            && o.volume_offset == v.offset
                                            && o.file_path == entry.path
                                            && o.file_reference == entry.file_reference.to_string()
                                            && p.is_file()
                                    })
                                }) {
                                    f.existing.insert(i);
                                }
                            }
                        }
                        f.scan = Some(Scan { hits, issues });
                        f.disk = Some(disk);
                        s.message.clear();
                    }
                    Ok(Done::Files(out)) => {
                        let files = out.commit();
                        let paths = files
                            .into_iter()
                            .map(|file| {
                                s.origins.insert(file.path.clone(), file.origin);
                                file.path
                            })
                            .collect();
                        s.finder = None;
                        s.merge_mail(paths, true, w, cx);
                        w.focus(&s.focus, cx);
                    }
                    Err(e) => s.message = e.to_string(),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn discover(&mut self, action: Find, w: &mut Window, cx: &mut Context<Self>) {
        self.message.clear();
        if matches!(action, Find::Open) || (matches!(action, Find::Image) && self.finder.is_none())
        {
            let input = cx.new(|cx| {
                InputState::new(w, cx)
                    .placeholder(tr("검색할 원본의 전체 경로", "Full source path"))
            });
            let subscription = cx.subscribe_in(&input, w, |s, input, ev: &InputEvent, w, cx| {
                if s.busy.is_some() {
                    return;
                }
                let Some(f) = s
                    .finder
                    .as_mut()
                    .filter(|f| f.input == *input && f.outlook.is_none())
                else {
                    return;
                };
                match ev {
                    InputEvent::Change => {
                        f.reset();
                        s.message.clear();
                        cx.notify();
                    }
                    InputEvent::PressEnter { .. } => s.command(Cmd::Discover(Find::Search), w, cx),
                    _ => {}
                }
            });
            base::TextSelection::clear(w, cx);
            input.update(cx, |s, cx| s.focus(w, cx));
            self.finder = Some(Finder {
                input,
                _subscription: subscription,
                recurse: true,
                image: matches!(action, Find::Image),
                disk: None,
                destination: cx.new(|cx| {
                    InputState::new(w, cx).placeholder(tr(
                        "추출한 파일을 저장할 폴더",
                        "Folder for extracted files",
                    ))
                }),
                outlook: None,
                scope: None,
                scan: None,
                existing: HashSet::new(),
                checked: HashSet::new(),
                start: 0,
                scroll: ScrollHandle::new(),
            });
            return;
        }
        let Some(f) = self.finder.as_mut() else {
            return;
        };
        let n = f.scan.as_ref().map_or(0, |r| r.hits.len());
        match action {
            Find::Close => {
                self.finder = None;
                base::TextSelection::clear(w, cx);
                w.focus(&self.focus, cx);
            }
            Find::Local | Find::Image => {
                let image = matches!(action, Find::Image);
                if f.image != image {
                    f.input.update(cx, |s, cx| s.set_value("", w, cx));
                }
                f.image = image;
                f.reset();
                f.outlook = None;
                f.scope = None;
                f.input.update(cx, |s, cx| s.focus(w, cx));
            }
            Find::Destination => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_parent(&*w)
                    .set_title(tr(
                        "추출한 파일을 저장할 폴더",
                        "Folder for extracted files",
                    ))
                    .pick_folder()
                {
                    f.destination.update(cx, |s, cx| {
                        s.set_value(path.to_string_lossy().into_owned(), w, cx)
                    });
                }
            }
            Find::Browse if f.image => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_parent(&*w)
                    .set_title(tr("디스크 이미지 선택", "Select disk image"))
                    .pick_file()
                {
                    f.reset();
                    f.input.update(cx, |s, cx| {
                        s.set_value(path.to_string_lossy().into_owned(), w, cx)
                    });
                }
            }
            Find::Browse => {
                let mut dialog = rfd::FileDialog::new()
                    .set_title(tr("메일을 찾을 폴더 선택", "Select a folder to scan"))
                    .set_parent(&*w);
                let path = f.targets(cx).remove(0).path;
                if path.is_absolute() {
                    dialog = dialog.set_directory(path);
                }
                if let Some(path) = dialog.pick_folder() {
                    f.reset();
                    f.input.update(cx, |s, cx| {
                        s.set_value(path.to_string_lossy().into_owned(), w, cx)
                    });
                }
            }
            Find::Scope(i) => {
                f.reset();
                f.scope = i.checked_sub(1);
            }
            Find::Recurse => {
                f.reset();
                f.recurse = !f.recurse;
            }
            Find::Search | Find::Entire | Find::Volume(_) | Find::Add if f.image => {
                self.image_job(action, w, cx);
            }
            Find::Search | Find::Outlook => {
                if f.image {
                    f.input.update(cx, |s, cx| s.set_value("", w, cx));
                    f.image = false;
                }
                let outlook = matches!(action, Find::Outlook);
                let targets = f.targets(cx);
                let only = f.outlook.is_some();
                if !outlook && (targets.is_empty() || targets.iter().any(|t| !t.path.is_absolute()))
                {
                    self.message = tr(
                        "검색할 폴더의 전체 경로를 입력하세요.",
                        "Enter the full folder path.",
                    )
                    .into();
                    return;
                }
                f.reset();
                w.focus(&self.focus, cx);
                self.request += 1;
                let request = self.request;
                let cancel = Cancel::default();
                self.busy = Some(cancel.clone());
                let job = cx.background_executor().spawn(async move {
                    if outlook {
                        view_logic::mail_locations(&cancel).map(ResultSet::Scope)
                    } else {
                        view_logic::scan_mail(&targets, only, &cancel).map(ResultSet::Files)
                    }
                });
                cx.spawn_in(w, async move |this, cx| {
                    let result = job.await;
                    let _ = this.update_in(cx, |s, _, cx| {
                        if s.request != request {
                            return;
                        }
                        s.busy = None;
                        let Some(f) = s.finder.as_mut() else {
                            return;
                        };
                        match result {
                            Ok(ResultSet::Scope(set)) => {
                                f.scope = None;
                                f.outlook = Some(set);
                            }
                            Ok(ResultSet::Files(scan)) => {
                                let keys: HashSet<_> =
                                    s.paths.iter().map(|path| path_key(path)).collect();
                                f.existing = scan
                                    .hits
                                    .iter()
                                    .enumerate()
                                    .filter_map(|(i, h)| {
                                        keys.contains(&path_key(&h.path)).then_some(i)
                                    })
                                    .collect();
                                f.scan = Some(scan);
                            }
                            Err(e) => s.message = e.to_string(),
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            Find::Page(i) => {
                f.start = i;
                f.scroll = ScrollHandle::new();
            }
            Find::Toggle(i) if i < n && !f.existing.contains(&i) => {
                if !f.checked.remove(&i) {
                    f.checked.insert(i);
                }
            }
            Find::All => {
                if f.checked.len() + f.existing.len() == n {
                    f.checked.clear();
                } else {
                    f.checked = (0..n).filter(|i| !f.existing.contains(i)).collect();
                }
            }
            Find::Add if !f.checked.is_empty() => {
                let f = self.finder.take().unwrap();
                let files = f
                    .scan
                    .unwrap()
                    .hits
                    .into_iter()
                    .enumerate()
                    .filter_map(|(i, h)| f.checked.contains(&i).then_some(h.path))
                    .collect();
                self.merge_mail(files, true, w, cx);
            }
            _ => {}
        }
    }
}
