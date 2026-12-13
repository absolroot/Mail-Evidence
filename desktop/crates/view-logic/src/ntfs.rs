use super::{
    Cancel, Evidence, Manifest, Origin, Page, Query, Source,
    process::{Guard, command},
    save_new,
};
use anyhow::{Context, Result, ensure};
use chrono::DateTime;
use forensic_locale::tr;
use rusqlite::{Connection, OpenFlags, params};
use serde::Serialize;
use std::{
    fs::{File, OpenOptions},
    io::{Read, Seek, SeekFrom},
    os::windows::fs::OpenOptionsExt,
    path::Path,
    time::Duration,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Neighborhood {
    pub position: u64,
    pub radius: u16,
}
impl Neighborhood {
    fn statement(self, db: &Connection) -> Result<(String, &'static str)> {
        let pos = self.position;
        let (stamp, usn, segment): (Option<i64>, i64, u64) = db
            .query_row(
                "SELECT stamp,usn,segment FROM records WHERE pos=?1",
                [pos],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .context(tr(
                "현재 색인에서 기준 기록을 찾을 수 없습니다.",
                "Reference missing from current index.",
            ))?;
        let radius = self.radius;
        let (predicate, order) = if let Some(stamp) = stamp {
            ensure!(
                matches!(radius, 1 | 5 | 30),
                tr("지원하지 않는 시간 범위입니다.", "Unsupported time range.")
            );
            let span = i64::from(radius) * 10_000_000;
            let mut predicate = format!("stamp>={}", stamp.saturating_sub(span));
            if let Some(until) = stamp.checked_add(span) {
                predicate.push_str(&format!(" AND stamp<{until}"));
            }
            (predicate, "stamp,usn,pos")
        } else {
            ensure!(
                matches!(radius, 5 | 25 | 100),
                tr(
                    "지원하지 않는 기록 범위입니다.",
                    "Unsupported record range."
                )
            );
            // When no timestamp exists, only sequence neighbors from the same continuous segment qualify.
            (format!("pos IN (WITH earlier AS (SELECT pos FROM records WHERE segment={segment} AND (usn,pos)<({usn},{pos}) ORDER BY usn DESC,pos DESC LIMIT {radius}),
                later AS (SELECT pos FROM records WHERE segment={segment} AND (usn,pos)>({usn},{pos}) ORDER BY usn,pos LIMIT {radius})
                SELECT pos FROM earlier UNION ALL SELECT {pos} UNION ALL SELECT pos FROM later)"),"usn,pos")
        };
        Ok((format!("WHERE ({predicate}) AND ?1 IS NOT NULL"), order))
    }
}

#[cfg(test)]
mod neighborhood_tests {
    use super::*;
    #[test]
    fn untimed_neighbors_do_not_cross_discontinuous_segments() -> Result<()> {
        let db = Connection::open_in_memory()?;
        db.execute_batch("CREATE TABLE records(pos INTEGER,segment INTEGER,usn INTEGER,stamp INTEGER);
        INSERT INTO records VALUES(90,9,108,NULL),(79,8,108,NULL),(82,8,108,NULL),(80,8,108,NULL),(60,8,107,100),
            (70,8,109,120),(53,8,93,NULL),(52,8,92,NULL),(51,8,91,NULL),(50,8,90,NULL);")?;
        let (filter, order) = Neighborhood {
            position: 80,
            radius: 5,
        }
        .statement(&db)?;
        let mut query = db.prepare(&format!(
            "SELECT pos FROM records {filter} ORDER BY {order}"
        ))?;
        let positions = query
            .query_map([""], |row| row.get::<_, u64>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        assert_eq!(positions, [51, 52, 53, 60, 79, 80, 82, 70]);
        Ok(())
    }
}
mod comparison;
pub use comparison::{ChangeField, ChangePair};

pub struct Journal {
    pub info: Manifest,
    db: Connection,
    source: File,
    snapshot: Option<crate::mft::Snapshot>,
    path_cache: std::cell::RefCell<Option<(String, String, String)>>,
    _scratch: tempfile::TempDir,
}

#[derive(Debug, Clone, Serialize)]
pub struct Record {
    pub pos: u64,
    pub size: usize,
    pub version: u16,
    pub file: Vec<u8>,
    pub parent: Vec<u8>,
    pub usn: i64,
    pub stamp: Option<i64>,
    pub reason: u32,
    pub name: Option<String>,
    pub segment: u64,
    pub resynced: bool,
    pub escaped: Option<bool>,
    pub source: u32,
    pub security: Option<u32>,
    pub attr: Option<u32>,
    pub resolved: crate::paths::PathInfo,
}
pub fn reference(b: &[u8]) -> String {
    let mut n = [0u8; 16];
    n[..b.len()].copy_from_slice(b);
    u128::from_le_bytes(n).to_string()
}
impl Record {
    pub fn name(&self) -> &str {
        self.name.as_deref().unwrap_or(tr("이름 없음", "Unnamed"))
    }
    pub fn path(&self) -> String {
        self.resolved.display.clone()
    }
    pub fn date(&self) -> String {
        self.stamp
            .and_then(|n| {
                DateTime::from_timestamp(
                    n.div_euclid(10_000_000) - 11_644_473_600,
                    (n.rem_euclid(10_000_000) * 100) as u32,
                )
            })
            .map(|d| d.format("%Y-%m-%d %H:%M:%S").to_string())
            .unwrap_or_default()
    }
    pub fn reason(&self) -> String {
        let mut rest = self.reason;
        let mut labels = vec![];
        for (flag, text) in [
            (0x1000, tr("이전 이름", "Old name")),
            (0x2000, tr("새 이름", "New name")),
            (0x100, tr("파일 생성", "File created")),
            (0x200, tr("파일 삭제", "File deleted")),
            (1, tr("데이터 덮어쓰기", "Overwrite")),
            (2, tr("데이터 확장", "Extend data")),
            (4, tr("데이터 축소", "Truncate data")),
            (0x8000, tr("속성·시각 변경", "Metadata")),
            (0x80000000, tr("파일 닫기", "File closed")),
        ] {
            if rest & flag != 0 {
                labels.push(text.to_owned());
                rest &= !flag;
            }
        }
        if rest != 0 || labels.is_empty() {
            labels.push(format!("0x{rest:08X}"))
        }
        labels.join(" · ")
    }
    pub fn json(&self) -> String {
        record_json(self)
    }
    fn related(&self, b: &Self) -> bool {
        self.file == b.file
            && self.version != 4
            && b.version != 4
            && self.segment == b.segment
            && self.stamp.is_some()
            && self.stamp == b.stamp
            && b.usn > self.usn
    }
    fn closes(&self, b: &Self) -> bool {
        self.related(b)
            && self.reason & 0x80000000 == 0
            && b.reason == self.reason | 0x80000000
            && self.name == b.name
            && self.parent == b.parent
    }
}

#[derive(Clone, Debug)]
pub struct Activity {
    pub sources: Vec<Record>,
}
impl Activity {
    pub fn label(&self) -> String {
        let a = &self.sources[0];
        if let Some(b) = self.sources.get(1).filter(|b| b.reason == 0x2000) {
            match (a.parent != b.parent, a.name != b.name) {
                (true, true) => tr("이동 및 이름 변경", "Move and rename"),
                (true, false) => tr("폴더 이동", "Move"),
                (false, true) => tr("이름 변경", "Rename"),
                _ => tr("이름 변경 기록", "Rename record"),
            }
            .into()
        } else {
            a.reason()
        }
    }
}
pub fn group(records: Vec<Record>) -> Vec<Activity> {
    let mut items = records.into_iter().peekable();
    let mut out = vec![];
    while let Some(a) = items.next() {
        let mut sources = vec![a];
        let a = &sources[0];
        if items
            .peek()
            .is_some_and(|b| a.related(b) && a.reason == 0x1000 && b.reason == 0x2000)
        {
            sources.push(items.next().unwrap());
        }
        if items
            .peek()
            .is_some_and(|b| sources.last().unwrap().closes(b))
        {
            sources.push(items.next().unwrap());
        }
        out.push(Activity { sources });
    }
    out
}

const COLUMNS: &str = "pos,size,version,file,parent,usn,stamp,reason,name,segment,resynced,escaped,source,security,attr";
fn record(r: &rusqlite::Row<'_>) -> rusqlite::Result<Record> {
    Ok(Record {
        pos: r.get(0)?,
        size: r.get(1)?,
        version: r.get(2)?,
        file: r.get(3)?,
        parent: r.get(4)?,
        usn: r.get(5)?,
        stamp: r.get(6)?,
        reason: r.get(7)?,
        name: r.get(8)?,
        segment: r.get(9)?,
        resynced: r.get(10)?,
        escaped: r.get(11)?,
        source: r.get(12)?,
        security: r.get(13)?,
        attr: r.get(14)?,
        resolved: Default::default(),
    })
}

impl Journal {
    pub(crate) fn problems(&self, index: usize, start: usize) -> Result<Vec<crate::ReadProblem>> {
        let (db, sql) = if index == 0 {
            (
                &self.db,
                "SELECT pos,kind,size FROM warnings ORDER BY pos LIMIT ?1 OFFSET ?2",
            )
        } else {
            (
                &self
                    .snapshot
                    .as_ref()
                    .context(tr("연결한 $MFT가 없습니다.", "No linked $MFT."))?
                    .db,
                "SELECT pos,reason,NULL FROM mft_warnings ORDER BY pos LIMIT ?1 OFFSET ?2",
            )
        };
        let mut stmt = db.prepare(sql)?;
        let rows = stmt.query_map(params![crate::PROBLEM_PAGE, start], |r| {
            let len: Option<u64> = r.get(2)?;
            let offset: u64 = r.get(0)?;
            Ok(crate::ReadProblem {
                code: r.get(1)?,
                detail: String::new(),
                record_id: None,
                field: None,
                folder: None,
                can_open: false,
                range: Some(crate::Span {
                    offset,
                    length: len.unwrap_or_default(),
                }),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
    pub fn open(path: &Path, cancel: &Cancel) -> Result<Self> {
        Self::open_pair(path, None, &crate::IndexPlan::default(), cancel)
    }
    pub(crate) fn open_pair(
        path: &Path,
        mft: Option<&Path>,
        plan: &crate::IndexPlan,
        cancel: &Cancel,
    ) -> Result<Self> {
        ensure!(
            mft != Some(path),
            tr("다른 원본을 선택하세요.", "Select another source.")
        );
        cancel.check()?;
        let scratch = plan.scratch()?;
        let create = || -> Result<File> {
            // FILE_SHARE_READ prevents changes between indexing and a later Hex read.
            let source = OpenOptions::new()
                .read(true)
                .share_mode(1)
                .open(path)
                .context(tr(
                    "변경 저널을 열 수 없습니다.",
                    "Cannot open change journal.",
                ))?;
            let output = scratch.path().join("usn.db");
            let mut job = Guard(
                command("ntfstracer-cli.exe")?
                    .arg(path)
                    .arg(&output)
                    .spawn()?,
            );
            job.finish(cancel, Duration::from_secs(3600))?;
            Ok(source)
        };
        let (source, linked) = if let Some(extra) = mft
            && plan.parallel()
        {
            std::thread::scope(|scope| -> Result<_> {
                let other =
                    scope.spawn(|| crate::mft::Snapshot::index(extra, scratch.path(), cancel));
                let primary = create();
                let attached = other.join().map_err(|_| {
                    anyhow::anyhow!(tr(
                        "$MFT 색인 작업이 중단되었습니다.",
                        "$MFT indexing stopped."
                    ))
                })?;
                Ok((primary?, Some(attached?)))
            })?
        } else {
            (
                create()?,
                mft.map(|file| crate::mft::Snapshot::index(file, scratch.path(), cancel))
                    .transpose()?,
            )
        };
        cancel.check()?;
        let db = Connection::open_with_flags(
            scratch.path().join("usn.db"),
            OpenFlags::SQLITE_OPEN_READ_ONLY,
        )?;
        let (engine,hash,length,total,issues):(String,String,u64,usize,usize)=db.query_row(
            "SELECT engine_version,hash,bytes,records,skipped FROM artifact_meta,summary,pragma_application_id,pragma_user_version
             WHERE application_id=0x4A44534B AND user_version=3 AND module='usn' AND schema_version=3
             AND source_sha256=hash AND source_size=bytes AND (SELECT count(*) FROM artifact_meta)=1 AND (SELECT count(*) FROM summary)=1",
            [],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?))).context(tr("변경 저널 색인 버전 또는 원본 정보가 다릅니다.", "Change journal index version or source mismatch."))?;
        ensure!(
            hash.len() == 64
                && hash.bytes().all(|b| b.is_ascii_hexdigit())
                && length == source.metadata()?.len(),
            tr(
                "원본 식별 정보를 확인할 수 없습니다.",
                "Cannot verify source identity."
            )
        );
        ensure!(
            total > 0 || issues == 0,
            tr(
                "변경 저널에서 판독 가능한 기록을 찾지 못했습니다.",
                "No readable change journal records."
            )
        );
        let mut journal = Self {
            db,
            source,
            snapshot: None,
            path_cache: Default::default(),
            _scratch: scratch,
            info: Manifest {
                version: 3,
                engine: engine.clone(),
                total,
                issues,
                folders: Vec::new(),
                skipped: Vec::new(),
                sources: vec![Source {
                    image_origin: None,
                    selected_path: None,
                    first_issue: None,
                    id: hash.clone(),
                    path: path.to_owned(),
                    length,
                    sha256: hash,
                    format: "USN Journal ($J)".into(),
                    rows: total,
                    issues,
                    file_issues: issues,
                    rule: crate::Wording("USN 색인 형식 3", "USN index format 3").into(),
                    engine,
                }],
            },
        };
        if let Some((snapshot, source, warnings)) = linked {
            journal.info.sources.push(source);
            journal.info.issues += warnings;
            journal.snapshot = Some(snapshot);
        }
        Ok(journal)
    }
    pub fn attach(&mut self, path: &Path, cancel: &Cancel) -> Result<()> {
        ensure!(
            self.snapshot.is_none() && path != self.info.sources[0].path,
            tr("다른 원본을 선택하세요.", "Select another source.")
        );
        let (snapshot, source, warnings) =
            crate::mft::Snapshot::index(path, self._scratch.path(), cancel)?;
        self.info.sources.push(source);
        self.info.issues += warnings;
        self.snapshot = Some(snapshot);
        self.path_cache.take();
        Ok(())
    }
    pub fn mft_evidence(&mut self, proof: &crate::NameProof) -> Result<Evidence> {
        self.snapshot
            .as_mut()
            .context(tr("연결된 $MFT가 없습니다.", "No linked $MFT."))?
            .read(proof)
    }
    fn statement(&self, q: &Query) -> Result<(String, &'static str)> {
        if let Some(window) = q.nearby {
            return window.statement(&self.db);
        }
        let predicate = match (q.files, q.text.trim().is_empty(), q.aliases) {
            (false, true, _) => "1",
            (true, true, _) => "pos IN (SELECT pos FROM files)",
            (true, false, true) => {
                "pos IN (SELECT pos FROM files WHERE file IN (SELECT file FROM aliases WHERE instr(lower(name),lower(?1))>0))"
            }
            (true, false, false) => {
                "pos IN (SELECT pos FROM files WHERE instr(lower(name),lower(?1))>0)"
            }
            (_, _, true) => {
                "file IN (SELECT file FROM aliases WHERE instr(lower(name),lower(?1))>0)"
            }
            _ => "instr(lower(name),lower(?1))>0",
        };
        let order = match q.sort.as_str() {
            "date+" => "stamp ASC NULLS LAST,usn,pos",
            "usn+" => "usn,pos",
            "usn-" => "usn DESC,pos DESC",
            "name+" => "name COLLATE NOCASE,usn,pos",
            "name-" => "name COLLATE NOCASE DESC,usn DESC,pos DESC",
            _ => "stamp DESC NULLS LAST,usn DESC,pos DESC",
        };
        let mut filter = format!("WHERE ({predicate}) AND ?1 IS NOT NULL");
        if let Some(n) = q.usn {
            filter.push_str(&format!(" AND usn={n}"));
        }
        if q.reasons != 0 {
            filter.push_str(&format!(" AND (reason & {})!=0", q.reasons));
        }
        let criteria = &q.conditions;
        let [from, to] = criteria.filetimes()?;
        if let Some(n) = from {
            filter.push_str(&format!(" AND stamp>={n}"));
        }
        if let Some(n) = to {
            filter.push_str(&format!(" AND stamp<{n}"));
        }
        for (column, value) in [("file", criteria.file), ("parent", criteria.parent)] {
            if let Some(n) = value {
                // V2 stores eight bytes, V3 stores sixteen. The inspector displays both numerically.
                let little = n.to_le_bytes();
                let hex = little
                    .iter()
                    .map(|b| format!("{b:02X}"))
                    .collect::<String>();
                if n <= u64::MAX.into() {
                    filter.push_str(&format!(" AND {column} IN (X'{}',X'{hex}')", &hex[..16]));
                } else {
                    filter.push_str(&format!(" AND {column}=X'{hex}'"));
                }
            }
        }
        if !criteria.path.trim().is_empty() {
            let needle = criteria.path.trim().replace('/', "\\").to_lowercase();
            let key = (filter.clone(), q.text.trim().to_owned(), needle);
            if self.path_cache.borrow().as_ref() != Some(&key) {
                // The evidence DB is read-only. Cache just matching offsets on the scratch connection.
                let tx = self.db.unchecked_transaction()?;
                tx.execute_batch("CREATE TEMP TABLE IF NOT EXISTS matched_path(pos INTEGER PRIMARY KEY);DELETE FROM temp.matched_path;")?;
                {
                    let mut add = tx.prepare("INSERT INTO temp.matched_path VALUES (?1)")?;
                    let mut stmt =
                        tx.prepare(&format!("SELECT {COLUMNS} FROM records {filter}"))?;
                    for item in stmt.query_map([q.text.trim()], record)? {
                        let r = item?;
                        let path = crate::paths::resolve(&tx, self.snapshot.as_ref(), &r)?;
                        if path.display.to_lowercase().contains(&key.2) {
                            add.execute([r.pos])?;
                        }
                    }
                }
                tx.commit()?;
                self.path_cache.replace(Some(key));
            }
            filter.push_str(" AND pos IN (SELECT pos FROM temp.matched_path)");
        }
        Ok((filter, order))
    }
    pub fn search(&self, q: &Query) -> Result<Page<Record>> {
        self.anchored(q, None)
    }
    pub fn anchored(&self, q: &Query, anchor: Option<u64>) -> Result<Page<Record>> {
        ensure!(
            q.limit > 0,
            tr("페이지 크기를 확인하세요.", "Check the page size.")
        );
        let (filter, order) = self.statement(q)?;
        let start = if let Some(pos) = anchor {
            let rank:usize=self.db.query_row(
                &format!("SELECT rank FROM (SELECT pos, row_number() OVER (ORDER BY {order})-1 AS rank FROM records {filter}) WHERE pos=?2"),
                params![q.text.trim(),pos], |r|r.get(0))?;
            rank / q.limit * q.limit
        } else {
            q.start
        };
        let distinct = if q.nearby.is_some() {
            "count(DISTINCT file)"
        } else {
            "NULL"
        };
        let (total, distinct_files) = self.db.query_row(
            &format!("SELECT count(*), {distinct} FROM records {filter}"),
            [q.text.trim()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let mut stmt = self.db.prepare(&format!(
            "SELECT {COLUMNS} FROM records {filter} ORDER BY {order} LIMIT ?2 OFFSET ?3"
        ))?;
        let mut rows = stmt
            .query_map(params![q.text.trim(), q.limit, start], record)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for row in &mut rows {
            row.resolved = crate::paths::resolve(&self.db, self.snapshot.as_ref(), row)?;
        }
        Ok(Page {
            distinct_files,
            start,
            total,
            unavailable: 0,
            rows,
        })
    }
    pub fn history(&self, r: &Record) -> Result<Vec<Activity>> {
        let mut stmt = self.db.prepare(&format!(
            "SELECT {COLUMNS} FROM records WHERE file=?1 ORDER BY usn,pos"
        ))?;
        let mut items = stmt
            .query_map([&r.file], record)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for item in &mut items {
            item.resolved = crate::paths::resolve(&self.db, self.snapshot.as_ref(), item)?;
        }
        Ok(group(items))
    }
    pub fn evidence(&mut self, r: &Record) -> Result<Evidence> {
        ensure!(
            (8..=1024 * 1024).contains(&r.size)
                && r.pos
                    .checked_add(r.size as u64)
                    .is_some_and(|end| end <= self.info.sources[0].length),
            tr(
                "레코드 위치를 확인할 수 없습니다.",
                "Unknown record offset."
            )
        );
        self.source.seek(SeekFrom::Start(r.pos))?;
        let mut bytes = vec![0; r.size];
        self.source.read_exact(&mut bytes)?;
        ensure!(
            u32::from_le_bytes(bytes[..4].try_into()?) as usize == r.size
                && u16::from_le_bytes(bytes[4..6].try_into()?) == r.version,
            tr("색인과 원본이 다릅니다.", "Index differs from the source.")
        );
        let mut e = Evidence {
            origin: Origin::Source {
                sha256: self.info.sources[0].sha256.clone(),
            },
            base: r.pos,
            bytes,
            cursor: 0,
            length: 4,
        };
        if matches!(r.version, 2 | 3) {
            let p = if r.version == 2 { 56 } else { 72 };
            let range = e
                .bytes
                .get(p..p + 4)
                .context(tr("FileName 범위가 없습니다.", "Missing FileName range."))?;
            let length = u16::from_le_bytes(range[..2].try_into()?) as usize;
            let off = u16::from_le_bytes(range[2..].try_into()?);
            if length > 0 {
                e.select(r.pos + off as u64, length)?;
            }
        }
        Ok(e)
    }
    pub fn export(&self, q: &Query, file: Option<&Record>, path: &Path) -> Result<()> {
        save_new(path, |output| {
            let mut w = csv::Writer::from_writer(output);
            w.write_record([
                "SourceSHA256",
                "Offset",
                "RecordLength",
                "USN",
                "TimeUTC",
                "FILETIME",
                "FileReferenceNumber",
                "ParentFileReferenceNumber",
                "FileName",
                "Reason",
                "Escaped",
                "Path",
                "PathBasis",
                "PathNotes",
                "MftSHA256",
                "MftAttributes",
            ])?;
            let mut emit = |mut r: Record| -> Result<()> {
                if r.resolved.basis.is_empty() {
                    r.resolved = crate::paths::resolve(&self.db, self.snapshot.as_ref(), &r)?;
                }
                w.write_record([
                    self.info.sources[0].sha256.clone(),
                    r.pos.to_string(),
                    r.size.to_string(),
                    r.usn.to_string(),
                    r.date(),
                    r.stamp.map(|v| v.to_string()).unwrap_or_default(),
                    reference(&r.file),
                    reference(&r.parent),
                    r.name.unwrap_or_default(),
                    format!("0x{:08X}", r.reason),
                    r.escaped.map(|v| v.to_string()).unwrap_or_default(),
                    r.resolved.display,
                    r.resolved.basis.to_string(),
                    r.resolved.notes.join(" "),
                    self.info
                        .sources
                        .get(1)
                        .map(|s| s.sha256.clone())
                        .unwrap_or_default(),
                    r.resolved
                        .snapshot
                        .iter()
                        .map(|a| format!("{} @ 0x{:X}", a.name, a.pos + a.attr_offset as u64))
                        .collect::<Vec<_>>()
                        .join(" | "),
                ])?;
                Ok(())
            };
            if let Some(r) = file {
                for entry in self.history(r)?.into_iter().flat_map(|a| a.sources) {
                    emit(entry)?;
                }
            } else {
                let (filter, order) = self.statement(q)?;
                let mut stmt = self.db.prepare(&format!(
                    "SELECT {COLUMNS} FROM records {filter} ORDER BY {order}"
                ))?;
                for entry in stmt.query_map([q.text.trim()], record)? {
                    emit(entry?)?;
                }
            }
            w.flush()?;
            Ok(())
        })
    }
}

pub(crate) fn record_json(record: &impl Serialize) -> String {
    let mut bytes = Vec::new();
    record
        .serialize(&mut serde_json::Serializer::with_formatter(
            &mut bytes,
            RecordFormat::default(),
        ))
        .expect("serializable NTFS row");
    String::from_utf8(bytes).expect("UTF-8 JSON")
}

// Keep a file reference's bytes together. JSON objects retain serde's field order and indentation.
#[derive(Default)]
struct RecordFormat(serde_json::ser::PrettyFormatter<'static>);
impl serde_json::ser::Formatter for RecordFormat {
    fn begin_object<W: std::io::Write + ?Sized>(&mut self, w: &mut W) -> std::io::Result<()> {
        self.0.begin_object(w)
    }
    fn begin_object_key<W: std::io::Write + ?Sized>(
        &mut self,
        w: &mut W,
        first: bool,
    ) -> std::io::Result<()> {
        self.0.begin_object_key(w, first)
    }
    fn begin_object_value<W: std::io::Write + ?Sized>(&mut self, w: &mut W) -> std::io::Result<()> {
        self.0.begin_object_value(w)
    }
    fn end_object_value<W: std::io::Write + ?Sized>(&mut self, w: &mut W) -> std::io::Result<()> {
        self.0.end_object_value(w)
    }
    fn end_object<W: std::io::Write + ?Sized>(&mut self, w: &mut W) -> std::io::Result<()> {
        self.0.end_object(w)
    }
    fn begin_array_value<W: std::io::Write + ?Sized>(
        &mut self,
        w: &mut W,
        first: bool,
    ) -> std::io::Result<()> {
        if first { Ok(()) } else { w.write_all(b", ") }
    }
}
impl Record {
    fn fields(&self, e: &Evidence) -> Option<Vec<(usize, usize, &'static str)>> {
        let w = if self.version == 2 { 8 } else { 16 };
        let t = 8 + 2 * w;
        let flags = if self.version == 4 { 48 } else { t + 16 };
        let mut fields = vec![
            (0, 4, "RecordLength"),
            (4, 2, "MajorVersion"),
            (6, 2, "MinorVersion"),
            (8, w, "FileReferenceNumber"),
            (8 + w, w, "ParentFileReferenceNumber"),
            (t, 8, "USN"),
            (flags, 4, "Reason"),
            (flags + 4, 4, "SourceInfo"),
        ];
        if self.version == 4 {
            fields.extend([
                (56, 4, "RemainingExtents"),
                (60, 2, "NumberOfExtents"),
                (62, 2, "ExtentSize"),
            ]);
        } else {
            fields.extend([
                (t + 8, 8, "TimeStamp"),
                (flags + 8, 4, "SecurityId"),
                (flags + 12, 4, "FileAttributes"),
                (flags + 16, 2, "FileNameLength"),
                (flags + 18, 2, "FileNameOffset"),
            ]);
            let name = e.bytes.get(flags + 16..flags + 20)?;
            fields.push((
                u16::from_le_bytes(name[2..].try_into().ok()?) as usize,
                u16::from_le_bytes(name[..2].try_into().ok()?) as usize,
                "FileName",
            ));
        }
        fields.retain(|(start, len, _)| *len > 0 && *start + *len <= e.bytes.len());
        Some(fields)
    }
    pub fn field_at(&self, e: &Evidence) -> Option<(&'static str, u64, usize)> {
        self.fields(e)?
            .into_iter()
            .find(|(p, len, _)| (*p..*p + *len).contains(&e.cursor))
            .map(|(p, len, name)| (name, self.pos + p as u64, len))
    }
}
