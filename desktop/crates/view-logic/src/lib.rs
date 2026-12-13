use forensic_locale::tr;
mod index_plan;
pub use index_plan::{IndexMode, IndexPlan};
mod conditions;
pub use conditions::*;
mod logs;
mod mail;
pub use logs::*;
mod mft;
mod ntfs;
pub use mft::{MftIndex, MftRow, NameProof};
mod paths;
mod wording;
pub use wording::Wording;
mod process;
use anyhow::{Result, ensure};
pub use mail::*;
pub use ntfs::*;
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Product {
    Ntfs,
    Mail,
}

impl Product {
    pub fn title(self) -> &'static str {
        match self {
            Self::Ntfs => "NTFS Tracer",
            Self::Mail => "Mail Evidence",
        }
    }
}

#[derive(Default, Clone)]
pub struct Cancel(Arc<AtomicBool>);
impl Cancel {
    pub fn stop(&self) {
        self.0.store(true, Ordering::Release)
    }
    pub fn check(&self) -> Result<()> {
        ensure!(
            !self.0.load(Ordering::Acquire),
            tr("작업을 취소했습니다.", "Canceled.")
        );
        Ok(())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Manifest {
    pub version: u32,
    pub engine: String,
    pub total: usize,
    pub issues: usize,
    #[serde(default)]
    pub folders: Vec<MailFolder>,
    #[serde(default)]
    pub skipped: Vec<Skipped>,
    pub sources: Vec<Source>,
}
#[derive(Debug, Clone, Deserialize)]
pub struct Skipped {
    pub code: Option<String>,
    pub path: PathBuf,
    pub reason: String,
}
#[derive(Debug, Clone, Deserialize)]
pub struct Source {
    pub image_origin: Option<ImageOrigin>,
    pub selected_path: Option<PathBuf>,
    pub first_issue: Option<String>,
    pub id: String,
    pub path: PathBuf,
    pub length: u64,
    pub sha256: String,
    pub rows: usize,
    pub format: String,
    pub issues: usize,
    pub file_issues: usize,
    pub rule: Wording<String>,
    pub engine: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReadProblem {
    pub code: String,
    pub detail: String,
    pub record_id: Option<String>,
    pub field: Option<String>,
    pub folder: Option<u32>,
    pub range: Option<Span>,
    pub can_open: bool,
}
pub const PROBLEM_PAGE: usize = 25;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Query {
    pub nearby: Option<Neighborhood>,
    pub exact: Option<InvestigationKey>,
    pub conditions: Arc<Conditions>,
    pub text: String,
    pub aliases: bool,
    pub usn: Option<i64>,
    pub reasons: u32,
    pub files: bool,
    pub anomalies: bool,
    pub bookmarks: bool,
    pub source: Option<String>,
    pub folder: Option<u32>,
    pub include_children: bool,
    pub sort: String,
    pub start: usize,
    pub limit: usize,
}
impl Default for Query {
    fn default() -> Self {
        Self {
            nearby: None,
            exact: None,
            conditions: Arc::default(),
            text: String::new(),
            aliases: true,
            usn: None,
            reasons: 0,
            files: false,
            anomalies: false,
            bookmarks: false,
            source: None,
            folder: None,
            include_children: false,
            sort: String::new(),
            start: 0,
            limit: 200,
        }
    }
}
impl Query {
    pub fn order(&mut self, col: &str) {
        self.sort = if self.sort == format!("{col}+") {
            format!("{col}-")
        } else if self.sort == format!("{col}-") {
            String::new()
        } else {
            format!("{col}+")
        };
        self.start = 0;
    }
}
#[derive(Debug, Clone, Deserialize)]
pub struct Page<T> {
    #[serde(default)]
    pub distinct_files: Option<usize>,
    pub start: usize,
    pub total: usize,
    pub unavailable: usize,
    pub rows: Vec<T>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Origin {
    Property {
        sha256: String,
        message: String,
        locator: String,
        field: Option<usize>,
        length: u64,
    },
    Mft {
        sha256: String,
        reference: Vec<u8>,
    },
    Source {
        sha256: String,
    },
    Decoded {
        source: String,
        message: String,
        attachment: String,
    },
}
#[derive(Debug, Clone)]
pub struct Evidence {
    pub origin: Origin,
    pub base: u64,
    pub bytes: Vec<u8>,
    pub cursor: usize,
    pub length: usize,
}
impl Evidence {
    pub fn select(&mut self, at: u64, len: usize) -> Result<()> {
        let p = at.checked_sub(self.base).ok_or_else(|| {
            anyhow::anyhow!(tr(
                "시작 위치보다 앞에 있습니다.",
                "Before the start offset."
            ))
        })? as usize;
        ensure!(
            len > 0
                && p.checked_add(len)
                    .is_some_and(|end| end <= self.bytes.len()),
            tr(
                "선택한 위치가 표시 범위를 벗어났습니다.",
                "Selection outside the visible range."
            )
        );
        self.cursor = p;
        self.length = len;
        Ok(())
    }
    pub fn selected(&self) -> &[u8] {
        &self.bytes[self.cursor..self.cursor + self.length]
    }
    pub fn hex(&self) -> String {
        self.selected()
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect::<Vec<_>>()
            .join(" ")
    }
    pub fn offset(&self) -> u64 {
        self.base + self.cursor as u64
    }
}

pub fn is_mft(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("$MFT"))
}

pub enum Session {
    Ntfs(Box<Journal>),
    Mft(Box<MftIndex>),
    Mail(Box<Mail>),
}
impl Session {
    pub fn problems(&mut self, index: usize, start: usize) -> anyhow::Result<Vec<ReadProblem>> {
        let source = self
            .manifest()
            .sources
            .get(index)
            .ok_or_else(|| anyhow::anyhow!(tr("원본을 확인하세요.", "Check the source.")))?;
        if source.issues == 0 {
            return Ok(vec![]);
        }
        anyhow::ensure!(
            start < source.issues,
            tr(
                "판독 문제의 표시 범위를 확인하세요.",
                "Check the read issue range."
            )
        );
        match self {
            Session::Ntfs(j) => j.problems(index, start),
            Session::Mft(index) => index.problems(start),
            Session::Mail(m) => m.problems(index, start),
        }
    }
    pub fn open(product: Product, paths: &[PathBuf], cancel: &Cancel) -> Result<Self> {
        Self::open_with_plan(product, paths, &IndexPlan::default(), cancel)
    }
    pub fn open_with_plan(
        product: Product,
        paths: &[PathBuf],
        plan: &IndexPlan,
        cancel: &Cancel,
    ) -> Result<Self> {
        ensure!(
            !paths.is_empty(),
            tr("자료를 먼저 선택하세요.", "Select a source first.")
        );
        cancel.check()?;
        match product {
            Product::Ntfs => {
                ensure!(
                    paths.len() <= 2,
                    tr(
                        "변경 저널 한 개와 선택 사항인 $MFT 한 개를 지정하세요.",
                        "Select one journal and optionally one $MFT."
                    )
                );
                if let [journal, mft] = paths
                    && journal.as_os_str().is_empty()
                {
                    return Ok(Self::Mft(Box::new(MftIndex::open_with_plan(
                        mft, plan, cancel,
                    )?)));
                }
                if let [file] = paths
                    && is_mft(file)
                {
                    return Ok(Self::Mft(Box::new(MftIndex::open_with_plan(
                        file, plan, cancel,
                    )?)));
                }
                let j = Journal::open_pair(
                    &paths[0],
                    paths.get(1).map(PathBuf::as_path),
                    plan,
                    cancel,
                )?;
                Ok(Self::Ntfs(Box::new(j)))
            }
            Product::Mail => Ok(Self::Mail(Box::new(Mail::open(paths, cancel)?))),
        }
    }
    pub fn manifest(&self) -> &Manifest {
        match self {
            Self::Ntfs(j) => &j.info,
            Self::Mft(index) => &index.info,
            Self::Mail(m) => &m.info,
        }
    }
}

pub(crate) fn save_new(
    path: &Path,
    write: impl FnOnce(&mut std::fs::File) -> Result<()>,
) -> Result<()> {
    let mut temp = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
    write(temp.as_file_mut())?;
    temp.as_file().sync_all()?;
    if let Err(e) = temp.persist_noclobber(path) {
        return Err(match e.error.kind() {
            std::io::ErrorKind::AlreadyExists => anyhow::anyhow!(tr(
                "같은 이름의 파일이 있습니다. 다른 이름으로 저장하세요.",
                "File already exists. Choose a different name."
            )),
            std::io::ErrorKind::PermissionDenied => anyhow::anyhow!(tr(
                "저장 권한이 없습니다. 다른 폴더를 선택하세요.",
                "Access denied. Choose another folder."
            )),
            _ => e.error.into(),
        });
    }
    Ok(())
}

pub fn parse_range(input: &str) -> Result<(u64, usize)> {
    fn parse(part: &str) -> Result<u64> {
        let value = part.trim();
        let result = if let Some(hex) = value
            .strip_prefix("0x")
            .or_else(|| value.strip_prefix("0X"))
        {
            u64::from_str_radix(hex, 16)
        } else {
            value.parse::<u64>()
        };
        result.map_err(|_| {
            anyhow::anyhow!(tr(
                "10진수 또는 0x로 시작하는 16진수를 입력하세요.",
                "Enter a decimal number or hex starting with 0x."
            ))
        })
    }
    let (offset, count) = input.split_once('+').unwrap_or((input, "1"));
    let at = parse(offset)?;
    let n = parse(count)?;
    ensure!(
        (1..=65536).contains(&n),
        tr(
            "선택 길이는 1~65,536바이트입니다.",
            "Select 1 to 65,536 bytes."
        )
    );
    ensure!(
        at.checked_add(n - 1).is_some(),
        tr("위치 범위를 확인하세요.", "Check the offset range.")
    );
    Ok((at, n as usize))
}

#[cfg(test)]
mod range_tests {
    use super::*;
    #[test]
    fn decimal_and_hex_are_explicit() {
        assert_eq!(parse_range("0x21 + 4").unwrap(), (33, 4));
        assert_eq!(parse_range("33").unwrap(), (33, 1));
        for invalid in [
            "98FE",
            "-1",
            "0x00+0",
            "0+65537",
            "0xffffffffffffffff+2",
            "2+4+6",
        ] {
            assert!(parse_range(invalid).is_err());
        }
    }
}
