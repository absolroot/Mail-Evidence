use super::{
    Cancel, Evidence, Manifest, Origin, Page, Query,
    process::{Guard, command},
    save_new,
};
use anyhow::{Context, Result, bail, ensure};
use forensic_locale::tr;
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{ChildStdin, ChildStdout, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

#[derive(Clone, Debug, Deserialize, serde::Serialize)]
pub struct SearchTarget {
    pub path: PathBuf,
    pub recurse: bool,
    pub is_file: bool,
}
#[derive(Default, Deserialize)]
pub struct OutlookLocations {
    pub targets: Vec<SearchTarget>,
    pub has_new_outlook: bool,
}
#[derive(Debug, Deserialize)]
pub struct Candidate {
    pub length: Option<u64>,
    pub path: PathBuf,
    pub root: PathBuf,
}
#[derive(Debug, Clone, Deserialize, serde::Serialize)]
pub struct ImageOrigin {
    pub image_path: PathBuf,
    pub volume_offset: u64,
    pub file_path: PathBuf,
    pub file_reference: String,
    pub manifest_path: PathBuf,
    pub extracted_sha256: String,
}
pub type ImageOrigins = std::collections::HashMap<PathBuf, ImageOrigin>;

#[derive(Debug, Clone, Deserialize, serde::Serialize)]
pub struct ImageFile {
    pub path: PathBuf,
    pub length: u64,
    pub file_reference: u64,
}
#[derive(Debug, Clone, Deserialize)]
pub struct ImageVolume {
    pub id: String,
    pub label: String,
    pub offset: u64,
    pub length: u64,
}
#[derive(Debug, Clone, Deserialize)]
pub struct ImageScan {
    pub id: String,
    pub volumes: Vec<ImageVolume>,
    pub files: Vec<ImageFile>,
    pub format: String,
    pub warnings: Vec<String>,
    pub unread_entries: usize,
    pub entire: bool,
}
#[derive(Debug, Deserialize)]
pub struct Extracted {
    pub path: PathBuf,
    pub origin: ImageOrigin,
}
pub struct ImageExport {
    folder: tempfile::TempDir,
    files: Vec<Extracted>,
}
impl ImageExport {
    pub fn commit(self) -> Vec<Extracted> {
        let _ = self.folder.keep();
        self.files
    }
}
fn bridge_error<'a>(result: &'a Value, raw: &'a str) -> &'a str {
    match result["errorCode"].as_str() {
        Some("physical-ntfs") => tr(
            "물리 디스크의 NTFS 볼륨을 선택하세요. 논리 이미지 검색은 지원하지 않습니다.",
            "Choose a physical disk image with an NTFS volume. Logical images are unsupported.",
        ),
        Some("ntfs-missing") => tr(
            "선택한 이미지에서 읽을 수 있는 NTFS 볼륨을 찾지 못했습니다.",
            "No readable NTFS volume in the selected image.",
        ),
        Some("results-changed") => tr(
            "검색 결과가 달라졌습니다. 목록을 새로 확인하세요.",
            "Results changed. Refresh the list.",
        ),
        Some("export-denied") => tr(
            "지정한 폴더에 저장할 권한이 없습니다.",
            "No write access to this folder.",
        ),
        Some("export-io") => tr(
            "파일을 저장하거나 검증하지 못했습니다. 폴더와 여유 공간을 확인하세요.",
            "Export or verification failed. Check the folder and available space.",
        ),
        _ => raw,
    }
}

fn image_request<T: DeserializeOwned>(request: Value, cancel: &Cancel) -> Result<T> {
    cancel.check()?;
    let result: Value = Pipe::start()?.json(request, cancel)?;
    if let Some(error) = result["error"].as_str() {
        bail!("{}", bridge_error(&result, error));
    }
    cancel.check()?;
    Ok(serde_json::from_value(result)?)
}
pub fn image_scan(
    image: &Path,
    volume: Option<&str>,
    entire: bool,
    cancel: &Cancel,
) -> Result<ImageScan> {
    ensure!(
        image.is_absolute() && image.is_file(),
        tr(
            "디스크 이미지의 전체 경로를 확인하세요.",
            "Check the disk image path."
        )
    );
    let result: ImageScan = image_request(
        json!({"op":"image_scan","image":image,"entire":entire,"volume_id":volume}),
        cancel,
    )?;
    ensure!(
        result.volumes.iter().any(|v| v.id == result.id) && volume.is_none_or(|id| id == result.id),
        tr(
            "이미지의 볼륨이 변경되었습니다.",
            "Volume in the image changed."
        )
    );
    Ok(result)
}
pub fn extract_image(
    image: &Path,
    volume: &str,
    chosen: &[ImageFile],
    out: &Path,
    cancel: &Cancel,
) -> Result<ImageExport> {
    ensure!(
        !chosen.is_empty() && out.is_absolute() && out.is_dir(),
        tr(
            "추출 대상과 저장 폴더를 확인하세요.",
            "Check selected files and extraction folder."
        )
    );
    cancel.check()?;
    let folder = tempfile::Builder::new().prefix("Mail-").tempdir_in(out)?;
    let files: Vec<Extracted> = image_request(
        json!({"op":"image_extract","image":image,"volume_id":volume,"chosen":chosen,"destination":folder.path()}),
        cancel,
    )?;
    ensure!(
        files.len() == chosen.len(),
        tr(
            "선택한 파일과 추출한 파일 수가 다릅니다.",
            "File count differs from the selection."
        )
    );
    for (file, entry) in files.iter().zip(chosen) {
        let origin = &file.origin;
        ensure!(
            file.path.starts_with(folder.path())
                && origin.manifest_path.starts_with(folder.path())
                && file.path.is_file()
                && origin.manifest_path.is_file()
                && file.path.metadata()?.len() == entry.length
                && origin.image_path == image
                && origin.file_path == entry.path
                && origin.file_reference == entry.file_reference.to_string(),
            tr(
                "추출한 파일의 위치, 참조 번호 또는 크기가 다릅니다.",
                "Extracted path, reference or size differs."
            )
        );
        let mut input = std::fs::File::open(&file.path)?;
        let mut hash = Sha256::new();
        let mut buffer = vec![0u8; 65536];
        loop {
            cancel.check()?;
            let n = input.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            hash.update(&buffer[..n]);
        }
        ensure!(
            format!("{:x}", hash.finalize()).eq_ignore_ascii_case(&origin.extracted_sha256),
            tr(
                "추출한 파일의 SHA-256이 일치하지 않습니다.",
                "Extracted SHA-256 mismatch."
            )
        );
    }
    cancel.check()?;
    Ok(ImageExport { folder, files })
}

#[derive(Default, Deserialize)]
pub struct Scan {
    pub hits: Vec<Candidate>,
    pub issues: Vec<String>,
}
pub fn mail_locations(cancel: &Cancel) -> Result<OutlookLocations> {
    cancel.check()?;
    Pipe::start()?.json(json!({"op":"locations"}), cancel)
}
pub fn scan_mail(targets: &[SearchTarget], outlook_only: bool, cancel: &Cancel) -> Result<Scan> {
    cancel.check()?;
    ensure!(
        !targets.is_empty() && targets.iter().all(|t| t.path.is_absolute()),
        tr(
            "검색할 위치의 전체 경로를 입력하세요.",
            "Enter the full search path."
        )
    );
    Pipe::start()?.json(
        json!({"op":"scan","targets":targets,"outlook_only":outlook_only}),
        cancel,
    )
}
#[derive(Clone, Debug, Deserialize)]
pub struct MailFolder {
    pub source_id: String,
    pub node_id: u32,
    pub parent_node_id: Option<u32>,
    pub name: String,
    pub path: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Message {
    pub bookmarked: bool,
    pub pinned: bool,
    pub id: String,
    pub source: String,
    pub name: String,
    pub date: Option<String>,
    pub sender: String,
    pub count: usize,
    pub format: String,
    pub original: Option<Span>,
    pub can_read_message: bool,
    pub header_property: Option<String>,
    pub header_state: Option<String>,
    pub folder_path: Option<String>,
    pub message_nid: Option<u32>,
    pub folder_nid: Option<u32>,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Attachment {
    pub id: String,
    pub name: String,
    pub media_type: String,
    pub size: Option<u64>,
    pub sha256: Option<String>,
    pub issue: Option<String>,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Span {
    pub offset: u64,
    pub length: u64,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Field {
    pub range: Option<Span>,
    pub name: String,
    pub value: String,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Finding {
    pub kind: String,
    pub value: String,
    pub attachment: Option<String>,
    pub offset: Option<u64>,
    pub length: Option<usize>,
    pub expected: Option<String>,
    pub observed: Option<String>,
    pub length_comparison: Option<LengthComparison>,
    pub fields: Vec<Field>,
}
#[derive(Clone, Debug, Deserialize)]
pub struct LengthComparison {
    pub chunk: Option<String>,
    pub declared: u32,
    pub available: i32,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Stored {
    pub name: String,
    pub value: String,
    pub locator: Option<String>,
    pub length: Option<u64>,
}
#[derive(Clone, Debug, Deserialize)]
pub struct HtmlBlock {
    pub style: String,
    pub text: String,
}
#[derive(Clone, Debug, Deserialize)]
pub struct HtmlLink {
    pub display: String,
    pub target: String,
    pub host: String,
    pub key: String,
    pub line: usize,
    pub column: usize,
    pub domain_mismatch: bool,
    pub domain_comparison_unavailable: bool,
}
#[derive(Clone, Debug, Deserialize)]
pub struct HtmlPreview {
    pub index: usize,
    pub part_path: String,
    pub blocks: Vec<HtmlBlock>,
    pub links: Vec<HtmlLink>,
    pub link_count: usize,
    pub images: usize,
    pub active: bool,
    pub limited: bool,
}
#[derive(Clone, Debug, Deserialize)]
pub struct MessageDetail {
    pub html_parts: usize,
    pub related: usize,
    pub stored: Vec<Stored>,
    pub to: String,
    pub date_raw: String,
    pub message_id: String,
    pub body: String,
    pub headers: Vec<Field>,
    pub attachments: Vec<Attachment>,
    pub findings: Vec<Finding>,
    pub unavailable: String,
}
#[derive(Debug, Deserialize)]
pub struct PreviewText {
    pub text: String,
    pub encoding_name: Option<String>,
    pub bytes_shown: usize,
    pub truncated: bool,
    pub kind: u8,
    pub encrypted: bool,
}

#[derive(Debug)]
pub struct Preview {
    pub kind: u8,
    pub text: Option<PreviewText>,
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

type Reply = Result<(u8, Vec<u8>)>;
struct Pipe {
    child: Guard,
    send: mpsc::Sender<Vec<u8>>,
    receive: mpsc::Receiver<Reply>,
    healthy: bool,
}
impl Pipe {
    fn start() -> Result<Self> {
        let mut child = Guard(
            command("MailBridge.exe")?
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()?,
        );
        let mut input = child.0.stdin.take().unwrap();
        let mut output = child.0.stdout.take().unwrap();
        let (send, requests) = mpsc::channel::<Vec<u8>>();
        let (responses, receive) = mpsc::channel();
        thread::spawn(move || {
            for bytes in requests {
                let response = Self::transfer(&mut input, &mut output, &bytes);
                let failed = response.is_err();
                if responses.send(response).is_err() || failed {
                    break;
                }
            }
        });
        Ok(Self {
            child,
            send,
            receive,
            healthy: true,
        })
    }
    fn transfer(input: &mut ChildStdin, output: &mut ChildStdout, bytes: &[u8]) -> Reply {
        input.write_all(&(bytes.len() as u32).to_le_bytes())?;
        input.write_all(bytes)?;
        input.flush()?;
        let mut header = [0; 5];
        output.read_exact(&mut header)?;
        let n = u32::from_le_bytes(header[..4].try_into().unwrap()) as usize;
        ensure!(
            (1..=32 * 1024 * 1024 + 1).contains(&n),
            tr(
                "메일 응답 크기가 잘못되었습니다.",
                "Invalid mail response size."
            )
        );
        let mut bytes = vec![0; n - 1];
        output.read_exact(&mut bytes)?;
        Ok((header[4], bytes))
    }
    fn call(&mut self, mut request: Value, binary: bool, cancel: &Cancel) -> Result<Vec<u8>> {
        ensure!(
            self.healthy,
            tr(
                "메일 작업이 중단되었습니다. 원본을 다시 여세요.",
                "Mail operation stopped. Reopen the source."
            )
        );
        let timeout = if matches!(request["op"].as_str(), Some("image_scan" | "image_extract")) {
            Duration::from_secs(86400)
        } else {
            Duration::from_secs(600)
        };
        request["version"] = json!(1);
        let bytes = serde_json::to_vec(&request)?;
        ensure!(
            bytes.len() <= 1024 * 1024,
            tr("요청이 너무 큽니다.", "Request too large.")
        );
        self.send.send(bytes).map_err(|_| {
            anyhow::anyhow!(tr(
                "메일 프로세스가 종료되었습니다.",
                "Mail process exited."
            ))
        })?;
        let start = std::time::Instant::now();
        self.healthy = false;
        let (kind, bytes) = loop {
            if cancel.check().is_err() || start.elapsed() > timeout {
                let _ = self.child.0.kill();
                cancel.check()?;
                bail!(tr(
                    "메일 응답 시간 제한을 초과했습니다.",
                    "Mail response timed out."
                ));
            }
            match self.receive.recv_timeout(Duration::from_millis(40)) {
                Ok(r) => {
                    break r.context(tr(
                        "메일 응답을 읽지 못했습니다.",
                        "Could not read mail response.",
                    ))?;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    bail!(tr(
                        "메일 프로세스가 중단되었습니다.",
                        "Mail process stopped."
                    ))
                }
                Err(_) => continue,
            }
        };
        self.healthy = true;
        if kind == 2 {
            bail!(forensic_locale::ui_format!(
                "메일 판독 실패 ({})",
                "Mail read failed ({})",
                String::from_utf8_lossy(&bytes)
            ))
        }
        ensure!(
            kind == u8::from(binary),
            tr(
                "메일 프로토콜이 일치하지 않습니다.",
                "Mail protocol mismatch."
            )
        );
        Ok(bytes)
    }
    fn json<T: DeserializeOwned>(&mut self, request: Value, cancel: &Cancel) -> Result<T> {
        Ok(serde_json::from_slice(&self.call(request, false, cancel)?)?)
    }
}
#[derive(Clone, Debug, Deserialize)]
pub struct Conversation {
    pub members: Vec<Message>,
    pub links: Vec<MailLink>,
    pub status: String,
    pub issue: String,
    pub comparable: usize,
    pub unresolved: usize,
    pub current: Option<ReplySide>,
    pub earlier: Option<ReplySide>,
}
#[derive(Clone, Debug, Deserialize)]
pub struct MailLink {
    pub previous: bool,
    pub owner: String,
    pub related: Option<String>,
    pub candidate_count: usize,
    pub message_id: String,
    pub field: String,
    pub raw: String,
    pub range: Option<Span>,
    pub basis: bool,
}
#[derive(Clone, Debug, Deserialize)]
pub struct ReplySide {
    pub id: String,
    pub date: String,
    pub fields: Vec<ComparisonField>,
}
#[derive(Clone, Debug, Deserialize)]
pub struct ComparisonField {
    pub name: String,
    pub value: String,
    pub raw: Option<String>,
    pub range: Option<Span>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct InvestigationKey {
    pub kind: String,
    pub value: String,
}
impl InvestigationKey {
    pub fn label(&self) -> &str {
        match self.kind.as_str() {
            "Host" => tr("호스트", "Host"),
            "Address" => tr("메일 주소", "Email"),
            "Url" => "URL",
            "AttachmentSha256" => tr("첨부 SHA-256", "Attachment SHA-256"),
            "MessageId" => "Message-ID",
            "RecordId" => tr("레코드 ID", "Record ID"),
            key => key,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Observation {
    pub field: String,
    pub value: String,
    pub raw_value: Option<String>,
    pub source_note: Option<String>,
    pub key: Option<InvestigationKey>,
    pub range: Option<Span>,
    pub related: Option<String>,
    pub clue: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BatchReceipt {
    pub package_directory: PathBuf,
    pub job_id: String,
    pub messages: usize,
    pub files: usize,
}

pub struct Mail {
    pipe: Pipe,
    pub info: Manifest,
}
impl Mail {
    pub fn open(paths: &[PathBuf], cancel: &Cancel) -> Result<Self> {
        let mut pipe = Pipe::start()?;
        let info: Manifest = pipe.json(json!({"op":"open","paths":paths}), cancel)?;
        ensure!(
            info.version == 1 && info.sources.len() == paths.len(),
            tr(
                "메일 판독 버전 또는 자료 수가 일치하지 않습니다.",
                "Mail reader version or source count mismatch."
            )
        );
        Ok(Self { pipe, info })
    }
    pub fn prepare(paths: &[PathBuf], cancel: &Cancel) -> Result<Self> {
        Self::prepare_origins(paths, &ImageOrigins::new(), cancel)
    }
    pub fn prepare_origins(
        paths: &[PathBuf],
        origins: &ImageOrigins,
        cancel: &Cancel,
    ) -> Result<Self> {
        cancel.check()?;
        let mut pipe = Pipe::start()?;
        let selected: ImageOrigins = paths
            .iter()
            .filter_map(|p| origins.get(p).map(|o| (p.clone(), o.clone())))
            .collect();
        let info: Manifest = pipe.json(
            json!({"op":"prepare","paths":paths,"origins":selected}),
            cancel,
        )?;
        ensure!(
            info.version == 1 && info.sources.len() + info.skipped.len() == paths.len(),
            tr(
                "선택한 원본과 판독 결과를 대조할 수 없습니다.",
                "Cannot match selection to reader output."
            )
        );
        Ok(Self { pipe, info })
    }
    pub fn search(&mut self, q: &Query) -> Result<Page<Message>> {
        self.anchored(q, None)
    }
    pub fn anchored(&mut self, q: &Query, anchor: Option<&str>) -> Result<Page<Message>> {
        self.pipe
            .json(search_request(q, anchor)?, &Cancel::default())
    }
    pub fn export_selection(
        &mut self,
        message: &Message,
        attachment: Option<&Attachment>,
        format: &str,
        folder: &Path,
    ) -> Result<BatchReceipt> {
        ensure!(
            folder.is_absolute() && folder.is_dir(),
            tr("폴더 경로를 확인하세요.", "Check the folder path.")
        );
        let request = json!({"op":"single", "id":message.id, "attachment":attachment.map_or("",|a|a.id.as_str()),
            "format":format, "destination":folder});
        self.export_receipt(request, 1)
    }
    pub fn export_results(
        &mut self,
        q: &Query,
        count: usize,
        format: &str,
        dest: &Path,
    ) -> Result<BatchReceipt> {
        ensure!(
            count > 0,
            tr("저장할 검색 결과가 없습니다.", "No results to save.")
        );
        ensure!(
            dest.is_absolute() && dest.is_dir(),
            tr(
                "저장할 폴더의 전체 경로를 확인하세요.",
                "Check the full export folder path."
            )
        );
        let mut request = search_request(q, None)?;
        request["op"] = json!("batch");
        request["expected"] = json!(count);
        request["destination"] = json!(
            dest.to_str()
                .context(tr("폴더 경로를 확인하세요.", "Check the folder path."))?
        );
        request["format"] = json!(format);
        self.export_receipt(request, count)
    }
    fn export_receipt(&mut self, request: Value, count: usize) -> Result<BatchReceipt> {
        let result: Value = self.pipe.json(request, &Cancel::default())?;
        if let Some(error) = result["error"].as_str() {
            anyhow::bail!("{}", bridge_error(&result, error));
        }
        let receipt: BatchReceipt = serde_json::from_value(result)?;
        ensure!(
            receipt.messages == count
                && receipt.files > 0
                && receipt.package_directory.join("manifest.json").is_file(),
            tr(
                "저장 결과를 확인할 수 없습니다.",
                "Cannot verify exported files."
            )
        );
        Ok(receipt)
    }
}
fn search_request(q: &Query, anchor: Option<&str>) -> Result<Value> {
    ensure!(
        (1..=500).contains(&q.limit),
        tr("페이지 크기를 확인하세요.", "Check the page size.")
    );
    let c = &q.conditions;
    let [from, to] = c.range()?;
    let scope = crate::mail_fields()
        .get(c.mail_field)
        .context(tr("검색 범위를 확인하세요.", "Check the search scope."))?
        .0;
    Ok(json!({
        "op":"search","anchor":anchor,"query":q.text,"anomalies":q.anomalies,"bookmarks":q.bookmarks,
        "folder":q.folder,"include_children":q.include_children,
        "source":q.source,"sort":q.sort,"start":q.start,"limit":q.limit,
        "field":scope,"from_date":from.map(|d|d.to_rfc3339()),"until_date":to.map(|d|d.to_rfc3339()),
        "sender":c.sender,"recipient":c.recipient,"subject":c.subject,"has_attachment":c.attachment,
        "key_kind":q.exact.as_ref().map(|k|&k.kind),"key_value":q.exact.as_ref().map(|k|&k.value),
        "clues":c.clues
    }))
}
impl Mail {
    pub(crate) fn problems(
        &mut self,
        index: usize,
        start: usize,
    ) -> Result<Vec<crate::ReadProblem>> {
        self.pipe.json(json!({"op":"problems","source":self.info.sources[index].id,"start":start,"limit":crate::PROBLEM_PAGE}),&Cancel::default())
    }
    pub fn pin(&mut self, msg: &Message, enabled: bool) -> Result<()> {
        let marked: bool = self.pipe.json(
            json!({"op":"pin","id":msg.id,"enabled":enabled}),
            &Cancel::default(),
        )?;
        ensure!(
            marked == enabled,
            tr("고정 상태를 저장하지 못했습니다.", "Could not save pin.")
        );
        Ok(())
    }
    pub fn bookmark(&mut self, msg: &Message, enabled: bool) -> Result<()> {
        let marked: bool = self.pipe.json(
            json!({"op":"bookmark","id":msg.id,"enabled":enabled}),
            &Cancel::default(),
        )?;
        ensure!(
            marked == enabled,
            tr("북마크를 저장하지 못했습니다.", "Could not save bookmark.")
        );
        Ok(())
    }
    pub fn observations(&mut self, message: &Message) -> Result<Vec<Observation>> {
        self.pipe.json(
            json!({"op":"observations","id":message.id}),
            &Cancel::default(),
        )
    }
    pub fn conversation(&mut self, message: &Message) -> Result<Conversation> {
        self.pipe.json(
            json!({"op":"conversation","id":message.id}),
            &Cancel::default(),
        )
    }
    pub fn open_html_window(&mut self, msg: &Message, index: usize) -> Result<()> {
        let reply: Value = self.pipe.json(
            json!({"op":"html_window","id":msg.id,"start":index,"english":forensic_locale::english()}),
            &Cancel::default(),
        )?;
        ensure!(
            reply["opened"] == true,
            tr("HTML을 열 수 없습니다.", "Cannot open HTML.")
        );
        Ok(())
    }
    pub fn html(&mut self, msg: &Message, index: usize) -> Result<HtmlPreview> {
        self.pipe.json(
            json!({"op":"html","id":msg.id,"start":index}),
            &Cancel::default(),
        )
    }
    pub fn detail(&mut self, message: &Message) -> Result<MessageDetail> {
        self.pipe
            .json(json!({"op":"detail","id":message.id}), &Cancel::default())
    }
    fn bytes(
        &mut self,
        m: &Message,
        a: Option<&Attachment>,
        start: u64,
        limit: usize,
    ) -> Result<Vec<u8>> {
        self.pipe.call(json!({"op":if a.is_some(){"attachment"}else{"message"},"id":m.id,"attachment":a.map(|x|x.id.as_str()).unwrap_or_default(),"start":start,"limit":limit}),true,&Cancel::default())
    }
    pub fn raw(&mut self, m: &Message, at: u64, n: usize) -> Result<Evidence> {
        self.read_original(m, None, at, n)
    }
    pub fn read_original(
        &mut self,
        m: &Message,
        prop: Option<(usize, &Stored)>,
        at: u64,
        n: usize,
    ) -> Result<Evidence> {
        let span = prop.and_then(|(_, s)| s.length.map(|length| Span { offset: 0, length }));
        let locator = match prop {
            Some((_, s)) => Some(
                s.locator
                    .as_deref()
                    .context(tr("속성 위치가 없습니다.", "Missing property offset."))?,
            ),
            None => m.header_property.as_deref(),
        };
        let range = span.as_ref().or(m.original.as_ref()).context(tr(
            "원본 파일 내 위치를 확인할 수 없습니다.",
            "Unknown file offset.",
        ))?;
        let end = range
            .offset
            .checked_add(range.length)
            .context(tr("잘못된 메일 범위입니다.", "Invalid message range."))?;
        ensure!(
            (1..=65536).contains(&n)
                && at >= range.offset
                && at.checked_add(n as u64).is_some_and(|pos| pos <= end),
            tr(
                "현재 메일의 원본 범위를 벗어났습니다.",
                "Outside the current message."
            )
        );
        let base = at.saturating_sub(4096).max(range.offset);
        let limit = (end - base).min(8192 + n as u64);
        let bytes = self.pipe.call(
            json!({"op":if locator.is_some(){"property"}else{"raw"},"field_index":prop.map(|(i,_)|i),"id":m.id,"offset":base,"limit":limit}),
            true,
            &Cancel::default(),
        )?;
        ensure!(
            bytes.len() as u64 == limit,
            tr("원본 길이가 변경되었습니다.", "Source size changed.")
        );
        let source = self
            .info
            .sources
            .iter()
            .find(|s| s.id == m.source)
            .context(tr("원본이 없습니다.", "No source."))?;
        let mut e = Evidence {
            origin: if let Some(locator) = locator {
                Origin::Property {
                    sha256: source.sha256.clone(),
                    message: m.id.clone(),
                    locator: locator.to_owned(),
                    field: prop.map(|(i, _)| i),
                    length: range.length,
                }
            } else {
                Origin::Source {
                    sha256: source.sha256.clone(),
                }
            },
            base,
            bytes,
            cursor: 0,
            length: 0,
        };
        e.select(at, n)?;
        Ok(e)
    }
    pub fn evidence(
        &mut self,
        m: &Message,
        a: &Attachment,
        at: u64,
        len: usize,
    ) -> Result<Evidence> {
        let base = (at / 4096) * 4096;
        ensure!(
            (1..=65536).contains(&len)
                && at
                    .checked_add(len as u64)
                    .is_some_and(|end| a.size.is_none_or(|size| end <= size)),
            tr(
                "첨부 파일의 범위를 벗어났습니다.",
                "Outside the attachment."
            )
        );
        let bytes = self.bytes(m, Some(a), base, 8192.max((at - base) as usize + len))?;
        let mut e = Evidence {
            origin: Origin::Decoded {
                source: m.source.clone(),
                message: m.id.clone(),
                attachment: a.id.clone(),
            },
            base,
            bytes,
            cursor: 0,
            length: 0,
        };
        e.select(at, len)?;
        Ok(e)
    }
    pub fn save(&mut self, m: &Message, a: Option<&Attachment>, path: &Path) -> Result<()> {
        save_new(path, |file| {
            let mut offset = 0;
            let mut hash = Sha256::new();
            loop {
                let data = self.bytes(m, a, offset, 1024 * 1024)?;
                file.write_all(&data)?;
                hash.update(&data);
                offset += data.len() as u64;
                if data.len() < 1024 * 1024 {
                    break;
                }
            }
            if let Some(a) = a {
                ensure!(
                    a.size.is_none_or(|s| s == offset),
                    tr("첨부 파일 크기가 다릅니다.", "Attachment size mismatch.")
                );
                let actual = format!("{:x}", hash.finalize());
                ensure!(
                    a.sha256
                        .as_ref()
                        .is_none_or(|s| s.eq_ignore_ascii_case(&actual)),
                    tr("첨부 파일 해시가 다릅니다.", "Attachment hash mismatch.")
                );
            }
            Ok(())
        })
    }
    pub fn preview(&mut self, m: &Message, a: &Attachment) -> Result<Preview> {
        let data = self.pipe.call(
            json!({"op":"preview","id":m.id,"attachment":a.id}),
            true,
            &Cancel::default(),
        )?;
        match data.first() {
            Some(0) if data.len() >= 10 && data[1] <= 3 => (),
            Some(4) => {
                return Ok(Preview {
                    kind: 4,
                    text: Some(serde_json::from_slice(&data[1..])?),
                    width: 0,
                    height: 0,
                    bgra: Vec::new(),
                });
            }
            Some(1) => bail!(tr(
                "미리보기를 지원하지 않는 형식입니다.",
                "Unsupported preview format."
            )),
            Some(2) => bail!(tr(
                "첨부 파일을 읽을 수 없습니다.",
                "Cannot read the attachment."
            )),
            Some(3) => bail!(tr(
                "미리보기 처리 한도를 초과했습니다.",
                "Preview limit exceeded."
            )),
            Some(5) => bail!(tr(
                "파일 목록을 보려면 암호가 필요합니다.",
                "A password is required to list files."
            )),
            Some(6) => bail!(tr("미리보기 시간이 초과되었습니다.", "Preview timed out.")),
            _ => bail!(tr(
                "이 파일은 미리보기를 표시할 수 없습니다.",
                "Preview unavailable for this file."
            )),
        }
        let width = u32::from_le_bytes(data[2..6].try_into()?);
        let height = u32::from_le_bytes(data[6..10].try_into()?);
        ensure!(
            (1..=1600).contains(&width)
                && (1..=1600).contains(&height)
                && data.len() == 10 + (width * height * 4) as usize,
            tr("미리보기 크기가 잘못되었습니다.", "Invalid preview size.")
        );
        Ok(Preview {
            kind: data[1],
            text: None,
            width,
            height,
            bgra: data[10..].to_vec(),
        })
    }
}
