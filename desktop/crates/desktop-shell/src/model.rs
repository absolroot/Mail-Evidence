use anyhow::{Context, Result, ensure};
use forensic_locale::tr;
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};
use view_logic::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Query(Query),
    Select(usize),
    History,
    Report(usize, usize),
    IssueMail(usize),
    Compare,
    CompareField(usize),
    OpenSide(usize),
    Nearby(u16),
    Follow(String, Option<(u64, usize)>),
    Trace(InvestigationKey),
    HtmlWindow,
    Html(Option<usize>),
    ObservationPage(usize),
    Bookmark,
    Pin,
    ExportResults(PathBuf, &'static str),
    Parent,
    Activity(usize, usize),
    Back,
    Tab(Tab),
    Attachment(usize),
    Finding(usize),
    Inspect,
    Original(u64, usize),
    Property(usize),
    Mft(usize),
    Jump(u64, usize),
    Save(PathBuf, bool),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Overview,
    Fields,
    Hex,
    Json,
    Body,
    Headers,
    Attachments,
    Findings,
    Conversation,
    Clues,
}

pub struct Report {
    pub source: usize,
    pub start: usize,
    pub problems: Vec<ReadProblem>,
}

#[derive(Clone, Default)]
pub struct View {
    pub parent: Option<Arc<View>>,
    pub report: Option<Arc<Report>>,
    pub exported: Option<BatchReceipt>,
    pub html: Option<Arc<HtmlPreview>>,
    pub comparison: Option<Arc<ChangePair>>,
    pub thread: Option<Arc<Conversation>>,
    pub observations: Option<Arc<Vec<Observation>>>,
    pub observation_start: usize,
    pub query: Query,
    pub nt: Option<Arc<Page<Record>>>,
    pub mft: Option<Arc<Page<MftRow>>>,
    pub messages: Option<Arc<Page<Message>>>,
    pub selected: Option<usize>,
    pub detail: Option<Arc<MessageDetail>>,
    pub history: Option<Arc<Vec<Activity>>>,
    pub active: (usize, usize),
    pub tab: Tab,
    pub attachment: usize,
    pub finding: usize,
    pub evidence: Option<Evidence>,
    pub preview: Option<Arc<Preview>>,
    pub preview_issue: String,
    pub return_to: Option<(Tab, Option<Evidence>)>,
    pub mft_return: Option<(Tab, Evidence)>,
}
impl View {
    pub fn count(&self) -> usize {
        self.nt
            .as_ref()
            .map(|p| p.total)
            .or_else(|| self.mft.as_ref().map(|p| p.total))
            .or_else(|| self.messages.as_ref().map(|p| p.total))
            .unwrap_or(0)
    }
    pub fn len(&self) -> usize {
        self.nt
            .as_ref()
            .map(|p| p.rows.len())
            .or_else(|| self.mft.as_ref().map(|p| p.rows.len()))
            .or_else(|| self.messages.as_ref().map(|p| p.rows.len()))
            .unwrap_or(0)
    }
    pub fn mft_row(&self) -> Option<&MftRow> {
        self.mft.as_ref()?.rows.get(self.selected?)
    }
    pub fn record(&self) -> Option<&Record> {
        if let Some(pair) = &self.comparison {
            return pair.records.get(self.active.1);
        }
        if let Some(h) = &self.history {
            return h.get(self.active.0)?.sources.get(self.active.1);
        }
        self.nt.as_ref()?.rows.get(self.selected?)
    }
    pub fn message(&self) -> Option<&Message> {
        self.messages.as_ref()?.rows.get(self.selected?)
    }
    pub fn file(&self) -> Option<&Attachment> {
        self.detail.as_ref()?.attachments.get(self.attachment)
    }
    pub fn finding(&self) -> Option<&Finding> {
        self.detail.as_ref()?.findings.get(self.finding)
    }
    fn select(&mut self, index: usize, session: &mut Session) -> Result<()> {
        ensure!(
            index < self.len(),
            tr("선택한 행을 찾을 수 없습니다.", "Selected row not found.")
        );
        self.selected = Some(index);
        self.thread = None;
        self.observations = None;
        self.observation_start = 0;
        self.html = None;
        self.mft_return = None;
        self.attachment = 0;
        self.finding = 0;
        self.preview = None;
        self.preview_issue.clear();
        self.evidence = None;
        self.return_to = None;
        self.history = None;
        match session {
            Session::Mft(m) => {
                self.evidence = Some(
                    m.evidence(
                        self.mft_row()
                            .context(tr("MFT 항목을 선택하세요.", "Select an MFT entry."))?,
                    )?,
                );
            }
            Session::Ntfs(j) => {
                self.evidence = Some(j.evidence(self.record().unwrap())?);
            }
            Session::Mail(m) => {
                if self.tab == Tab::Hex {
                    self.tab = if self.query.anomalies {
                        Tab::Findings
                    } else {
                        Tab::Body
                    };
                }
                self.detail = Some(Arc::new(m.detail(self.message().unwrap())?));
                if self.tab == Tab::Clues {
                    self.observations = Some(Arc::new(m.observations(self.message().unwrap())?));
                }
                if self.tab == Tab::Conversation {
                    self.thread = Some(Arc::new(m.conversation(self.message().unwrap())?));
                }
                if self.tab == Tab::Findings && self.finding().is_some() {
                    self.read_finding(m)?;
                }
                if self.tab == Tab::Attachments && self.file().is_some() {
                    self.read_preview(m);
                }
            }
        }
        Ok(())
    }
    fn read_preview(&mut self, m: &mut Mail) {
        self.preview = None;
        self.preview_issue.clear();
        if let (Some(msg), Some(file)) = (self.message(), self.file()) {
            match m.preview(msg, file) {
                Ok(p) => self.preview = Some(Arc::new(p)),
                Err(e) => self.preview_issue = e.to_string(),
            }
        }
    }
    fn read_finding(&mut self, m: &mut Mail) -> Result<()> {
        self.evidence = None;
        if let Some(f) = self.finding()
            && let (Some(id), Some(at), Some(n)) = (&f.attachment, f.offset, f.length)
        {
            self.attachment = self
                .detail
                .as_ref()
                .unwrap()
                .attachments
                .iter()
                .position(|a| &a.id == id)
                .context(tr(
                    "판독 대상 첨부를 찾을 수 없습니다.",
                    "Attachment to inspect not found.",
                ))?;
            self.evidence =
                Some(m.evidence(self.message().unwrap(), self.file().unwrap(), at, n)?);
        }
        Ok(())
    }
    pub fn apply(&mut self, action: Action, session: &mut Session) -> Result<()> {
        match action {
            Action::Report(source, start) => {
                let problems = session.problems(source, start)?;
                let parent = if self.report.is_some() {
                    self.parent.clone()
                } else {
                    Some(Arc::new(self.clone()))
                };
                *self = Self {
                    parent,
                    report: Some(Arc::new(Report {
                        source,
                        start,
                        problems,
                    })),
                    ..Self::default()
                };
            }
            Action::IssueMail(i) => {
                let report = self
                    .report
                    .as_ref()
                    .context(tr("원본 정보를 여세요.", "Open source details."))?;
                let issue = report
                    .problems
                    .get(i)
                    .filter(|r| r.can_open)
                    .context(tr("메일을 확인할 수 없습니다.", "Message unavailable."))?;
                let id = issue
                    .record_id
                    .as_ref()
                    .context(tr("메일 식별자가 없습니다.", "Missing message identifier."))?;
                let Session::Mail(m) = session else {
                    anyhow::bail!(tr("메일 자료가 필요합니다.", "Mail source required."))
                };
                let query = Query {
                    source: Some(m.info.sources[report.source].id.clone()),
                    ..Default::default()
                };
                let page = m.anchored(&query, Some(id))?;
                let message = page.rows.into_iter().find(|r| r.id == *id).context(tr(
                    "이 메일은 판독하지 못했습니다.",
                    "Could not read this message.",
                ))?;
                let mut next = Self {
                    parent: Some(Arc::new(self.clone())),
                    messages: Some(Arc::new(Page {
                        start: 0,
                        total: 1,
                        rows: vec![message],
                        distinct_files: None,
                        unavailable: 0,
                    })),
                    tab: Tab::Headers,
                    ..Self::default()
                };
                next.select(0, session)?;
                *self = next;
            }
            Action::Compare => {
                let Session::Ntfs(j) = session else {
                    anyhow::bail!(tr("변경 저널이 필요합니다.", "Change journal required."))
                };
                let event = self
                    .history
                    .as_ref()
                    .and_then(|h| h.get(self.active.0))
                    .context(tr("변경 사건을 선택하세요.", "Select an event."))?;
                let comparison = Arc::new(j.comparison(event)?);
                *self = Self {
                    parent: Some(Arc::new(self.clone())),
                    active: (comparison.initial(), self.active.1.min(1)),
                    comparison: Some(comparison),
                    ..Self::default()
                };
            }
            Action::CompareField(index) => {
                let pair = self
                    .comparison
                    .as_ref()
                    .context(tr("변경 기록이 없습니다.", "No change records."))?;
                ensure!(
                    index < pair.fields.len(),
                    tr("비교할 필드를 선택하세요.", "Select a field to compare.")
                );
                self.active.0 = index;
            }
            Action::OpenSide(index) => {
                let pair = self
                    .comparison
                    .as_ref()
                    .context(tr("변경 기록이 없습니다.", "No change records."))?;
                let e = pair.selected(self.active.0, index).context(tr(
                    "해당 필드에 연결된 바이트가 없습니다.",
                    "No bytes linked to this field.",
                ))?;
                self.active.1 = index;
                self.evidence = Some(e);
                self.return_to = Some((Tab::Overview, None));
                self.tab = Tab::Hex;
            }
            Action::Parent => {
                *self = (*self
                    .parent
                    .take()
                    .context(tr("이전 조사 화면이 없습니다.", "No previous view."))?)
                .clone();
            }
            Action::Nearby(radius) => {
                let Session::Ntfs(j) = session else {
                    anyhow::bail!(tr("변경 저널이 필요합니다.", "Change journal required."))
                };
                let parent = if self.query.nearby.is_some() && self.history.is_none() {
                    self.parent.clone().context(tr(
                        "기준 기록을 찾을 수 없습니다.",
                        "Reference record not found.",
                    ))?
                } else {
                    Arc::new(self.clone())
                };
                let anchor = parent
                    .record()
                    .context(tr("기준 기록을 선택하세요.", "Select a reference record."))?;
                let position = anchor.pos;
                let radius = if radius != 0 {
                    radius
                } else if anchor.stamp.is_some() {
                    5
                } else {
                    25
                };
                let mut q = Query {
                    nearby: Some(Neighborhood { position, radius }),
                    limit: self.query.limit,
                    ..Default::default()
                };
                let page = j.anchored(&q, Some(position))?;
                q.start = page.start;
                let index = page
                    .rows
                    .iter()
                    .position(|r| r.pos == position)
                    .context(tr(
                        "기준 기록이 결과에서 누락됐습니다.",
                        "Reference record missing from results.",
                    ))?;
                let tab = if self.tab == Tab::Hex && self.mft_return.is_none() {
                    Tab::Hex
                } else {
                    Tab::Overview
                };
                let retained =
                    self.record().is_some_and(|r| r.pos == position) && self.mft_return.is_none();
                let selected_bytes = if retained {
                    self.evidence.clone()
                } else {
                    Some(j.evidence(&page.rows[index])?)
                };
                *self = Self {
                    query: q,
                    nt: Some(Arc::new(page)),
                    parent: Some(parent),
                    selected: Some(index),
                    tab,
                    evidence: selected_bytes,
                    ..Self::default()
                };
            }
            Action::Follow(id, span) => {
                let links = self
                    .thread
                    .as_ref()
                    .context(tr("대화를 먼저 여세요.", "Open a conversation first."))?;
                let selected = links.members.iter().position(|m| m.id == id).context(tr(
                    "관련 메일을 찾을 수 없습니다.",
                    "Related mail not found.",
                ))?;
                let messages = Page {
                    rows: links.members.clone(),
                    start: 0,
                    total: links.members.len(),
                    unavailable: 0,
                    distinct_files: None,
                };
                let mut next = Self {
                    parent: Some(Arc::new(self.clone())),
                    messages: Some(Arc::new(messages)),
                    tab: Tab::Body,
                    ..Self::default()
                };
                next.select(selected, session)?;
                if let Some((at, len)) = span {
                    let Session::Mail(m) = session else {
                        anyhow::bail!(tr("메일이 필요합니다.", "Message required."))
                    };
                    next.evidence = Some(m.raw(next.message().unwrap(), at, len)?);
                    next.tab = Tab::Hex;
                }
                *self = next;
            }
            Action::ExportResults(folder, format) => {
                let Session::Mail(m) = session else {
                    anyhow::bail!(tr("메일 자료가 필요합니다.", "Mail source required."))
                };
                ensure!(
                    self.messages.is_some()
                        && (matches!(format, "one-csv" | "one-message" | "attachment")
                            || self.parent.is_none()
                            || self.query.exact.is_some()),
                    tr("검색 결과를 먼저 여세요.", "Open search results first.")
                );
                self.exported = Some(
                    if matches!(format, "one-csv" | "one-message" | "attachment") {
                        let message = self.message().context("Message")?;
                        let attachment = if format == "attachment" {
                            Some(self.file().context("Attachment")?)
                        } else {
                            None
                        };
                        m.export_selection(message, attachment, format, &folder)?
                    } else {
                        m.export_results(&self.query, self.count(), format, &folder)?
                    },
                );
            }
            Action::Pin => {
                let Session::Mail(m) = session else {
                    anyhow::bail!(tr("메일 자료가 필요합니다.", "Mail source required."))
                };
                ensure!(
                    self.parent.is_none(),
                    tr(
                        "기본 메일 목록에서 고정하세요.",
                        "Pin from the main message list."
                    )
                );
                let message = self
                    .message()
                    .context(tr("메일을 선택하세요.", "Select a message."))?;
                m.pin(message, !message.pinned)?;
                let page = m.anchored(&self.query, Some(&message.id))?;
                let index = page
                    .rows
                    .iter()
                    .position(|row| row.id == message.id)
                    .context(tr("메일을 선택하세요.", "Select a message."))?;
                self.query.start = page.start;
                self.selected = Some(index);
                self.messages = Some(Arc::new(page));
                if self.tab == Tab::Conversation {
                    self.thread = Some(Arc::new(m.conversation(self.message().unwrap())?));
                }
            }
            Action::Bookmark => {
                let Session::Mail(m) = session else {
                    anyhow::bail!(tr("메일 자료가 필요합니다.", "Mail source required."))
                };
                ensure!(
                    self.parent.is_none(),
                    tr(
                        "기본 메일 목록에서 북마크를 변경하세요.",
                        "Change bookmarks in the main message list."
                    )
                );
                let message = self
                    .message()
                    .context(tr("메일을 선택하세요.", "Select a message."))?;
                let enabled = !message.bookmarked;
                m.bookmark(message, enabled)?;
                if self.query.bookmarks && !enabled {
                    let mut q = self.query.clone();
                    if self.len() == 1 {
                        q.start = q.start.saturating_sub(q.limit);
                    }
                    self.apply(Action::Query(q), session)?;
                } else if let (Some(list), Some(i)) = (&mut self.messages, self.selected) {
                    Arc::make_mut(list).rows[i].bookmarked = enabled;
                    self.thread = None;
                    if self.tab == Tab::Conversation {
                        self.thread = Some(Arc::new(m.conversation(self.message().unwrap())?));
                    }
                }
            }
            Action::HtmlWindow => {
                let Session::Mail(m) = session else {
                    anyhow::bail!(tr("메일 자료가 필요합니다.", "Mail source required."))
                };
                let index = self.html.as_ref().context("HTML")?.index;
                m.open_html_window(self.message().context("Message")?, index)?;
            }
            Action::Html(part) => {
                let Session::Mail(m) = session else {
                    anyhow::bail!(tr("메일 자료가 필요합니다.", "Mail source required."))
                };
                ensure!(
                    self.tab == Tab::Body,
                    tr("본문에서 HTML을 선택하세요.", "Select HTML under Body.")
                );
                self.html = if let Some(i) = part {
                    ensure!(
                        self.detail.as_ref().is_some_and(|d| i < d.html_parts),
                        tr("본문을 선택하세요.", "Select Body.")
                    );
                    Some(Arc::new(
                        m.html(
                            self.message()
                                .context(tr("메일을 선택하세요.", "Select a message."))?,
                            i,
                        )?,
                    ))
                } else {
                    None
                };
            }
            Action::Trace(key) => {
                ensure!(
                    self.message().is_some() && !key.value.is_empty(),
                    tr("단서 값을 선택하세요.", "Select an indicator.")
                );
                let parent = Arc::new(self.clone());
                let q = Query {
                    exact: Some(key),
                    limit: self.query.limit,
                    ..Default::default()
                };
                let mut next = Self::default();
                next.apply(Action::Query(q), session)?;
                next.parent = Some(parent);
                *self = next;
            }
            Action::ObservationPage(start) => {
                ensure!(
                    self.observations.as_ref().is_some_and(|v| start < v.len()),
                    tr("단서 범위를 확인하세요.", "Check the indicator range.")
                );
                self.observation_start = start;
            }
            Action::Query(q) => {
                let rearrange = (q.limit != self.query.limit || q.sort != self.query.sort)
                    && self.history.is_none();
                let keep_order = self.query.nearby == q.nearby
                    && self.query.exact == q.exact
                    && self.query.conditions == q.conditions
                    && self.query.text == q.text
                    && self.query.source == q.source
                    && self.query.folder == q.folder
                    && self.query.include_children == q.include_children
                    && self.query.anomalies == q.anomalies
                    && self.query.bookmarks == q.bookmarks
                    && self.query.files == q.files
                    && self.query.aliases == q.aliases
                    && self.query.usn == q.usn
                    && self.query.reasons == q.reasons
                    && (rearrange || self.query.start == q.start);
                let old_pos = self.record().map(|r| r.pos);
                let old_id = self.message().map(|m| m.id.clone());
                let previous = self.clone();
                let old_tab = self.tab;
                *self = Self {
                    parent: if q.nearby.is_some() || q.exact.is_some() {
                        previous.parent.clone()
                    } else {
                        None
                    },
                    query: q,
                    ..Self::default()
                };
                let index = match session {
                    Session::Mft(m) => {
                        let prior = previous.mft_row();
                        let page =
                            m.search(&self.query, prior.filter(|_| keep_order && rearrange))?;
                        self.query.start = page.start;
                        let index = page
                            .rows
                            .iter()
                            .position(|r| Some(r.location()) == prior.map(MftRow::location));
                        self.mft = Some(Arc::new(page));
                        index
                    }
                    Session::Ntfs(j) => {
                        let page =
                            j.anchored(&self.query, old_pos.filter(|_| keep_order && rearrange))?;
                        self.query.start = page.start;
                        let index = page.rows.iter().position(|r| Some(r.pos) == old_pos);
                        self.nt = Some(Arc::new(page));
                        index
                    }
                    Session::Mail(m) => {
                        let page = m.anchored(
                            &self.query,
                            old_id.as_deref().filter(|_| keep_order && rearrange),
                        )?;
                        self.query.start = page.start;
                        let index = page
                            .rows
                            .iter()
                            .position(|r| Some(&r.id) == old_id.as_ref());
                        self.messages = Some(Arc::new(page));
                        self.tab = if self.query.anomalies {
                            Tab::Findings
                        } else {
                            Tab::Body
                        };
                        index
                    }
                };
                if keep_order && let Some(i) = index {
                    if previous.history.is_none() {
                        self.selected = Some(i);
                        self.tab = old_tab;
                        self.detail = previous.detail;
                        self.html = previous.html;
                        self.thread = previous.thread;
                        self.observations = previous.observations;
                        self.observation_start = previous.observation_start;
                        self.evidence = previous.evidence;
                        self.attachment = previous.attachment;
                        self.finding = previous.finding;
                        self.preview = previous.preview;
                        self.preview_issue = previous.preview_issue;
                        self.return_to = previous.return_to;
                        self.mft_return = previous.mft_return;
                    } else {
                        self.select(i, session)?;
                    }
                } else if self.len() > 0 {
                    self.select(0, session)?;
                }
            }
            Action::Select(i) => self.select(i, session)?,
            Action::Mft(i) => {
                let Session::Ntfs(j) = session else {
                    anyhow::bail!(tr("변경 저널이 필요합니다.", "Change journal required."))
                };
                let proof = self
                    .record()
                    .and_then(|r| r.resolved.snapshot.get(i))
                    .context(tr("$MFT 근거가 없습니다.", "No $MFT evidence."))?;
                let bytes = j.mft_evidence(proof)?;
                self.mft_return = Some((
                    self.tab,
                    self.evidence
                        .replace(bytes)
                        .context(tr("변경 저널 원본이 없습니다.", "No change journal."))?,
                ));
                self.tab = Tab::Hex;
            }
            Action::History => {
                if let Some((tab, e)) = self.mft_return.take() {
                    self.evidence = Some(e);
                    self.tab = tab;
                }
                let Session::Ntfs(j) = session else {
                    anyhow::bail!(tr("변경 저널이 필요합니다.", "Change journal required."))
                };
                let r = self
                    .record()
                    .context(tr("파일을 선택하세요.", "Select a file."))?;
                let entries = j.history(r)?;
                self.active = entries
                    .iter()
                    .enumerate()
                    .find_map(|(i, a)| {
                        a.sources
                            .iter()
                            .position(|s| s.pos == r.pos)
                            .map(|k| (i, k))
                    })
                    .context(tr(
                        "원본 위치를 찾을 수 없습니다.",
                        "Source location not found.",
                    ))?;
                self.history = Some(Arc::new(entries));
                self.return_to = Some((self.tab, self.evidence.clone()));
                self.tab = Tab::Hex;
            }
            Action::Activity(i, k) => {
                self.active = (i, k);
                self.mft_return = None;
                if let Session::Ntfs(j) = session {
                    self.evidence = Some(
                        j.evidence(
                            self.record()
                                .context(tr("해당 기록이 없습니다.", "Record not found."))?,
                        )?,
                    );
                }
            }
            Action::Back => {
                if let Some((tab, e)) = self.mft_return.take() {
                    self.evidence = Some(e);
                    self.tab = tab;
                    return Ok(());
                }
                if let Some((tab, evidence)) = self.return_to.take() {
                    self.history = None;
                    self.tab = tab;
                    self.evidence = evidence;
                }
            }
            Action::Tab(tab) => {
                if let Some((_, e)) = self.mft_return.take() {
                    self.evidence = Some(e);
                }
                self.tab = tab;
                if let Session::Mail(m) = session {
                    self.return_to = None;
                    match tab {
                        Tab::Clues => {
                            if self.observations.is_none() {
                                self.observations =
                                    Some(Arc::new(m.observations(self.message().context(
                                        tr("메일을 선택하세요.", "Select a message."),
                                    )?)?));
                            }
                            self.evidence = None;
                        }
                        Tab::Conversation => {
                            if self.thread.is_none() {
                                self.thread =
                                    Some(Arc::new(m.conversation(self.message().context(
                                        tr("메일을 선택하세요.", "Select a message."),
                                    )?)?));
                            }
                            self.evidence = None;
                        }
                        Tab::Attachments => self.read_preview(m),
                        Tab::Findings => self.read_finding(m)?,
                        _ => {}
                    }
                }
            }
            Action::Attachment(i) => {
                self.attachment = i;
                if let Session::Mail(m) = session {
                    self.read_preview(m);
                }
            }
            Action::Finding(i) => {
                self.finding = i;
                if let Session::Mail(m) = session {
                    self.read_finding(m)?;
                }
            }
            Action::Inspect => {
                if let Session::Mail(m) = session {
                    self.return_to = Some((self.tab, self.evidence.clone()));
                    if self.tab == Tab::Findings {
                        ensure!(
                            self.evidence.is_some(),
                            tr(
                                "선택한 결과에는 연결된 첨부 바이트가 없습니다.",
                                "No attachment bytes linked to this finding."
                            )
                        );
                    }
                    if self.tab == Tab::Attachments {
                        self.evidence = Some(
                            m.evidence(
                                self.message()
                                    .context(tr("메일을 선택하세요.", "Select a message."))?,
                                self.file().context(tr(
                                    "첨부 파일을 선택하세요.",
                                    "Select an attachment.",
                                ))?,
                                0,
                                1,
                            )?,
                        );
                    }
                }
                self.tab = Tab::Hex;
            }
            Action::Property(i) => {
                if let Session::Mail(m) = session {
                    let stored = self
                        .detail
                        .as_ref()
                        .and_then(|d| d.stored.get(i))
                        .context(tr("속성을 확인할 수 없습니다.", "Property unavailable."))?;
                    let value = m.read_original(
                        self.message()
                            .context(tr("메일을 선택하세요.", "Select a message."))?,
                        Some((i, stored)),
                        0,
                        stored.length.unwrap_or_default().min(65536) as usize,
                    )?;
                    self.return_to = Some((self.tab, self.evidence.take()));
                    self.tab = Tab::Hex;
                    self.evidence = Some(value);
                }
            }
            Action::Original(at, n) => {
                if let Session::Mail(m) = session {
                    let original = m.raw(
                        self.message()
                            .context(tr("메일을 선택하세요.", "Select a message."))?,
                        at,
                        n,
                    )?;
                    self.return_to = Some((self.tab, self.evidence.take()));
                    self.tab = Tab::Hex;
                    self.evidence = Some(original);
                }
            }
            Action::Jump(at, n) => {
                if self.mft.is_some() {
                    self.tab = Tab::Hex;
                }
                let e = self
                    .evidence
                    .as_mut()
                    .context(tr("원본이 없습니다.", "No source."))?;
                if e.select(at, n).is_err() {
                    if let Session::Mail(m) = session {
                        if let Origin::Property {
                            field: Some(index), ..
                        } = e.origin
                        {
                            let stored = self
                                .detail
                                .as_ref()
                                .and_then(|d| d.stored.get(index))
                                .context(tr(
                                    "속성을 확인할 수 없습니다.",
                                    "Property unavailable.",
                                ))?;
                            self.evidence = Some(
                                m.read_original(
                                    self.message()
                                        .context(tr("메일을 선택하세요.", "Select a message."))?,
                                    Some((index, stored)),
                                    at,
                                    n,
                                )?,
                            );
                            return Ok(());
                        }
                        if matches!(
                            e.origin,
                            Origin::Source { .. } | Origin::Property { field: None, .. }
                        ) {
                            self.evidence = Some(
                                m.raw(
                                    self.message()
                                        .context(tr("메일을 선택하세요.", "Select a message."))?,
                                    at,
                                    n,
                                )?,
                            );
                            return Ok(());
                        }
                        self.evidence = Some(
                            m.evidence(
                                self.message()
                                    .context(tr("메일이 없습니다.", "No messages."))?,
                                self.file()
                                    .context(tr("첨부 파일이 없습니다.", "No attachments."))?,
                                at,
                                n,
                            )?,
                        );
                    } else {
                        anyhow::bail!(tr(
                            "현재 레코드 범위를 벗어났습니다.",
                            "Outside the current record."
                        ));
                    }
                }
            }
            Action::Save(path, one) => match session {
                Session::Mft(m) => {
                    ensure!(
                        !one,
                        tr(
                            "MFT에서는 검색 결과를 저장할 수 있습니다.",
                            "You can export search results for MFT."
                        )
                    );
                    m.export(&self.query, &path)?
                }
                Session::Ntfs(j) => j.export(
                    &self.query,
                    if one {
                        Some(
                            self.record()
                                .context(tr("파일을 선택하세요.", "Select a file."))?,
                        )
                    } else {
                        None
                    },
                    &path,
                )?,
                Session::Mail(m) => m.save(
                    self.message()
                        .context(tr("메일을 선택하세요.", "Select a message."))?,
                    if one {
                        Some(
                            self.file()
                                .context(tr("첨부를 선택하세요.", "Choose an attachment."))?,
                        )
                    } else {
                        None
                    },
                    &path,
                )?,
            },
        }
        Ok(())
    }
}

#[derive(Clone)]
pub struct Case {
    pub index_run: Option<(IndexPlan, bool)>,
    pub session: Arc<Mutex<Session>>,
    pub info: Arc<Manifest>,
    pub view: View,
}
impl Case {
    pub fn open(p: Product, paths: &[PathBuf], cancel: &Cancel) -> Result<Self> {
        Self::open_plan(p, paths, &IndexPlan::default(), None, cancel)
    }
    pub fn open_plan(
        p: Product,
        paths: &[PathBuf],
        plan: &IndexPlan,
        reuse: Option<&Case>,
        cancel: &Cancel,
    ) -> Result<Self> {
        if p == Product::Ntfs
            && let Some(previous) = reuse
            && previous
                .index_run
                .as_ref()
                .is_some_and(|(last, _)| last == plan)
            && plan.same_inputs(paths, &previous.info.sources, cancel)?
        {
            let mut result = previous.clone();
            result.index_run = Some((plan.clone(), true));
            cancel.check()?;
            return Ok(result);
        }
        let mut session = Session::open_with_plan(p, paths, plan, cancel)?;
        let info = Arc::new(session.manifest().clone());
        let mut view = View::default();
        view.apply(Action::Query(Query::default()), &mut session)?;
        cancel.check()?;
        Ok(Self {
            index_run: (p == Product::Ntfs).then(|| (plan.clone(), false)),
            session: Arc::new(Mutex::new(session)),
            info,
            view,
        })
    }
    pub fn stage_mail(
        paths: &[PathBuf],
        origins: &view_logic::ImageOrigins,
        previous: Option<&Case>,
        cancel: &Cancel,
    ) -> Result<Self> {
        let mut session = Session::Mail(Box::new(Mail::prepare_origins(paths, origins, cancel)?));
        let info = Arc::new(session.manifest().clone());
        let mut view = View::default();
        if info.total > 0 || !info.folders.is_empty() {
            // Source IDs include the actual path and digest. Only an additive change can reuse a location.
            let retain = previous.filter(|old| {
                old.view.parent.is_none()
                    && old.view.report.is_none()
                    && old
                        .info
                        .sources
                        .iter()
                        .all(|prior| info.sources.iter().any(|s| s.id == prior.id))
            });
            if let (Some(old), Session::Mail(reader)) = (retain, &mut session) {
                let anchor = old.view.message().map(|m| m.id.as_str());
                view.query = old.view.query.clone();
                let page = reader.anchored(&view.query, anchor)?;
                view.query.start = page.start;
                let index = page
                    .rows
                    .iter()
                    .position(|m| Some(m.id.as_str()) == anchor)
                    .unwrap_or(0);
                view.messages = Some(Arc::new(page));
                view.tab = old.view.tab;
                if view.len() > 0 {
                    view.select(index, &mut session)?;
                }
            } else {
                view.apply(Action::Query(Query::default()), &mut session)?;
            }
        }
        cancel.check()?;
        Ok(Self {
            index_run: None,
            session: Arc::new(Mutex::new(session)),
            info,
            view,
        })
    }
    pub fn empty_mail(&self) -> bool {
        self.info.total == 0 && self.info.folders.is_empty()
    }
    pub fn review_mail(&self) -> bool {
        self.empty_mail() || !self.info.skipped.is_empty() || self.info.issues > 0
    }
    pub fn update(&mut self, action: Action) -> Result<()> {
        let mut session = self
            .session
            .lock()
            .map_err(|_| anyhow::anyhow!(tr("사건을 다시 여세요.", "Reopen the case.")))?;
        self.view.apply(action, &mut session)
    }
}
