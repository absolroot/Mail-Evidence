use crate::{
    Cancel, Evidence, Origin,
    process::{Guard, command},
    save_new,
};
use anyhow::{Context, Result, ensure};
use forensic_locale::tr;
use rusqlite::{Connection, OpenFlags, params, types::ValueRef};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    time::Duration,
};

mod tracker;
pub use tracker::{TrackerTable, tracker_display};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Analysis {
    Transactions,
    JournalTime,
    JournalFragments,
    LogPages,
    Tracker,
}

impl Analysis {
    pub fn title(self) -> &'static str {
        match self {
            Self::Transactions => tr("트랜잭션 로그", "Transactions"),
            Self::JournalTime => tr("USN 시각 후보", "USN times"),
            Self::JournalFragments => tr("USN 카빙", "USN carving"),
            Self::LogPages => tr("로그 카빙", "Log carving"),
            Self::Tracker => tr("Tracker 결과", "Tracker results"),
        }
    }
    fn spec(self) -> (&'static str, &'static str, u32, &'static str) {
        match self {
            Self::Tracker => unreachable!(),
            Self::JournalTime => ("", "usn", 3, "summary"),
            Self::Transactions => ("logfile", "ntfs_log", 2, "tx_summary"),
            Self::JournalFragments => ("carve", "usn_carve", 3, "summary"),
            Self::LogPages => ("logcarve", "ntfs_log_carve", 1, "carve_summary"),
        }
    }
    pub fn columns(self, headers: bool) -> (&'static str, &'static str) {
        match self {
            Self::Transactions if headers => (
                tr("이후 시각 (UTC)", "Later time (UTC)"),
                tr("시각 차이", "Time delta"),
            ),
            Self::Tracker => (tr("값", "Value"), tr("자료형", "Type")),
            Self::JournalTime => (
                tr("이후 기록의 이름", "Later name"),
                tr("시각 차이", "Time delta"),
            ),
            Self::Transactions => (tr("Redo 작업", "Redo action"), "LSN"),
            Self::JournalFragments => (tr("기록된 이름", "Recorded name"), "USN"),
            Self::LogPages if headers => (tr("페이지 영역", "Page range"), "LSN"),
            Self::LogPages => (tr("페이지 상태", "Page state"), "LastEndLSN"),
        }
    }
    // The first four results are a physical byte offset, label, identifier and raw inspection length.
    // File bytes are read from the held handle, never reconstructed from decoded redo or fixups.
    fn projection(self, headers: bool) -> &'static str {
        match self{
            Self::Tracker=>unreachable!(),
            Self::Transactions if headers=>"SELECT r.pos AS OffsetBytes,CASE l.field WHEN 0 THEN '만든 시각' WHEN 1 THEN '내용 수정 시각' WHEN 2 THEN '메타데이터 변경' ELSE '마지막 접근' END AS FieldName,r.lsn AS LSN,48 AS HeaderBytes,
                CASE l.field WHEN 0 THEN u.created WHEN 1 THEN u.modified WHEN 2 THEN u.changed ELSE u.accessed END AS UndoTicks,
                CASE l.field WHEN 0 THEN d.created WHEN 1 THEN d.modified WHEN 2 THEN d.changed ELSE d.accessed END AS RedoTicks,
                r.mft_slot AS MftSlot,l.field AS FieldIndex,l.before_bytes AS UndoLocationsLE,l.after_bytes AS RedoLocationsLE,r.id AS RecordId
                FROM tx_time_locations l JOIN tx_records r ON l.id=r.id JOIN tx_times u ON u.id=l.id AND u.side='undo'
                JOIN tx_times d ON d.id=l.id AND d.side='redo'",
            Self::Transactions=>"SELECT r.pos AS OffsetBytes,r.redo AS Redo,r.lsn AS LSN,48 AS HeaderBytes,
            r.txid AS TransactionId,r.prev AS PreviousLSN,r.undo_next AS UndoNextLSN,r.undo AS Undo,
            r.redo_len AS RedoLength,r.undo_len AS UndoLength,r.mft_slot AS MftSlot,r.lcns AS LCN,
            p.kind AS Provenance,r.id AS RecordId FROM tx_records r LEFT JOIN tx_provenance p ON p.id=r.id",
            // Compare consecutive records before applying filters, including missing times and segment boundaries.
            Self::JournalTime=>"SELECT r.pos AS OffsetBytes,r.name AS FileName,r.usn AS USN,r.size AS RecordLength,
            b.pos AS EarlierOffset,b.usn AS EarlierUSN,b.stamp AS EarlierFileTime,r.stamp AS LaterFileTime,
            b.name AS EarlierName,b.version AS EarlierVersion,r.version AS MajorVersion,r.attr AS FileAttributes,
            r.segment AS Segment,r.stamp-b.stamp AS Delta100ns
            FROM (SELECT pos,lag(pos) OVER (ORDER BY pos) AS prev FROM records) e
            JOIN records r ON r.pos=e.pos JOIN records b ON b.pos=e.prev
            WHERE b.segment=r.segment AND b.usn<r.usn
            AND b.stamp BETWEEN 1 AND 2650467743999999999 AND r.stamp BETWEEN 1 AND 2650467743999999999
            AND b.stamp-r.stamp>=600000000",
            Self::JournalFragments=>"SELECT pos AS OffsetBytes,name AS FileName,usn AS USN,size AS RecordLength,
            version AS MajorVersion,minor AS MinorVersion,stamp AS FileTimeUTC,file AS FileReference,
            parent AS ParentReference,reason AS Reason,source AS SourceInfo,security AS SecurityId,
            attr AS FileAttributes,segment AS Segment,resynced AS Resynced,escaped AS Escaped FROM records",
            Self::LogPages if headers=>"SELECT pos AS OffsetBytes,region AS Region,lsn AS LSN,length(raw_header) AS HeaderBytes,
            page_pos AS PageStart,page_offset AS PageOffset,previous_lsn AS PreviousLSN,undo_lsn AS UndoLSN,
            client_bytes AS ClientBytes,kind AS RecordType,txid AS TransactionId FROM carved_headers",
            Self::LogPages=>"SELECT pos AS OffsetBytes,status AS Status,last_end_lsn AS LastEndLSN,size AS PageBytes,
            bad_stride AS BadStride,next_offset AS NextOffset,length(raw_header) AS HeaderBytes FROM carved_pages"
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct LogQuery {
    pub table: usize,
    pub column: usize,
    pub by_value: bool,
    pub text: String,
    pub headers: bool,
    pub start: usize,
    pub order: i8,
}
pub const LOG_LIMIT: usize = 100;
pub struct TimePair {
    pub undo: i64,
    pub redo: i64,
    pub positions: [Vec<u8>; 2],
}
pub struct TimeSpan {
    pub side: &'static str,
    pub bytes: Evidence,
}
pub struct LogEntry {
    pub types: Vec<&'static str>,
    pub times: Option<TimePair>,
    pub at: u64,
    pub size: usize,
    pub title: String,
    pub key: String,
    pub directory: Option<bool>,
    pub fields: Vec<(String, String)>,
}
pub struct LogPage {
    pub total: usize,
    pub rows: Vec<LogEntry>,
}
pub struct LogIndex {
    pub tables: Vec<TrackerTable>,
    source: File,
    db_path: PathBuf,
    _scratch: tempfile::TempDir,
    pub path: PathBuf,
    pub kind: Analysis,
    pub hash: String,
    pub length: u64,
    pub version: u32,
    pub engine: String,
    pub issues: usize,
    pub warnings: Vec<(u64, String)>,
    pub header_count: usize,
    pub total: usize,
}
fn utc(ticks: i64, offset: i64) -> String {
    chrono::DateTime::from_timestamp(
        ticks.div_euclid(10_000_000) - offset,
        (ticks.rem_euclid(10_000_000) * 100) as u32,
    )
    .map(|d| {
        format!(
            "{}.{:07}",
            d.format("%Y-%m-%d %H:%M:%S"),
            ticks.rem_euclid(10_000_000)
        )
    })
    .unwrap_or_else(|| tr("시각 범위 초과", "Time out of range").into())
}
fn value(v: ValueRef<'_>) -> String {
    match v {
        ValueRef::Null => "".into(),
        ValueRef::Integer(n) => n.to_string(),
        ValueRef::Real(n) => n.to_string(),
        ValueRef::Text(s) => String::from_utf8_lossy(s).into_owned(),
        ValueRef::Blob(b) => b.iter().map(|n| format!("{n:02X}")).collect(),
    }
}

fn stamp_positions(pos: u64, version: u32) -> Result<Vec<u8>> {
    let field = match version {
        2 => 32,
        3 => 48,
        _ => anyhow::bail!(tr(
            "시각 위치를 지원하지 않는 USN 버전입니다.",
            "USN version lacks supported timestamp offsets."
        )),
    };
    let end = pos
        .checked_add(field + 8)
        .context(tr("USN 기록 위치 오류", "Invalid USN record offset"))?;
    Ok((end - 8..end).flat_map(u64::to_le_bytes).collect())
}

impl LogIndex {
    pub fn open(path: &Path, kind: Analysis, cancel: &Cancel) -> Result<Self> {
        cancel.check()?;
        let source = OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(path)
            .map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound => {
                    anyhow::anyhow!(tr(
                        "파일을 찾을 수 없습니다. 원본 경로를 확인하세요.",
                        "File not found. Check the source path."
                    ))
                }
                std::io::ErrorKind::PermissionDenied => {
                    anyhow::anyhow!(tr(
                        "원본에 대한 읽기 권한을 확인하세요.",
                        "Check source read permissions."
                    ))
                }
                _ => anyhow::anyhow!(forensic_locale::ui_format!(
                    "원본을 열 수 없습니다. {e}",
                    "Cannot open source. {e}"
                )),
            })?;
        let length = source.metadata()?.len();
        ensure!(
            length > 0 && source.metadata()?.is_file(),
            tr(
                "원본 파일이 비어 있거나 일반 파일이 아닙니다.",
                "Source is empty or not a regular file."
            )
        );
        let scratch = tempfile::Builder::new()
            .prefix("trace-analysis-")
            .tempdir()?;
        if kind == Analysis::Tracker {
            return tracker::open(source, path, scratch, cancel);
        }
        let db_path = scratch.path().join("index.db");
        let (mode, module, version, summary) = kind.spec();
        let mut cli = command("ntfstracer-cli.exe")?;
        if !mode.is_empty() {
            cli.arg(mode);
        }
        let mut job = Guard(cli.arg(path).arg(&db_path).spawn()?);
        job.finish(cancel, Duration::from_secs(3600))
            .with_context(|| {
                forensic_locale::ui_format!(
                    "{} 분석에 실패했습니다. 원본 종류와 파일 크기를 확인하세요.",
                    "Could not analyze {}. Check file type and size.",
                    kind.title()
                )
            })?;
        cancel.check()?;
        let db = Connection::open_with_flags(&db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let (count, issues) = match kind {
            Analysis::Tracker => unreachable!(),
            Analysis::Transactions => ("records", "warnings"),
            Analysis::JournalTime | Analysis::JournalFragments => ("records", "skipped"),
            Analysis::LogPages => ("(SELECT count(*) FROM carved_pages)", "rejected"),
        };
        let sql=format!("SELECT engine_version,source_sha256,{count},{issues} FROM artifact_meta,{summary},pragma_application_id,pragma_user_version
          WHERE application_id=0x4A44534B AND module=?1 AND user_version=?2 AND schema_version=?2
          AND source_size=?3 AND source_size=bytes AND source_sha256=hash AND (SELECT count(*) FROM artifact_meta)=1 AND (SELECT count(*) FROM {summary})=1");
        let (engine, hash, total, issues): (String, String, usize, usize) = db
            .query_row(&sql, params![module, version, length], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })
            .context(tr(
                "색인 형식이 원본과 일치하지 않습니다.",
                "Index format does not match the source.",
            ))?;
        ensure!(
            hash.len() == 64 && hash.bytes().all(|c| c.is_ascii_hexdigit()),
            tr(
                "원본 SHA-256을 확인할 수 없습니다.",
                "Cannot verify source SHA-256."
            )
        );
        let total = if kind == Analysis::JournalTime {
            db.query_row(
                &format!("SELECT count(*) FROM ({})", kind.projection(false)),
                [],
                |r| r.get(0),
            )?
        } else {
            total
        };
        cancel.check()?;
        let warnings = match kind {
            Analysis::LogPages => vec![],
            _ => {
                let sql = if kind == Analysis::Transactions {
                    "SELECT pos,reason FROM tx_warnings ORDER BY pos LIMIT 100"
                } else {
                    tr(
                        "SELECT pos,kind || ' · ' || size || ' 바이트' FROM warnings ORDER BY pos LIMIT 100",
                        "SELECT pos,kind || ' · ' || size || ' bytes' FROM warnings ORDER BY pos LIMIT 100",
                    )
                };
                let mut stmt = db.prepare(sql)?;
                stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                    .collect::<rusqlite::Result<Vec<_>>>()?
            }
        };
        let header_count = if kind == Analysis::LogPages {
            db.query_row("SELECT count(*) FROM carved_headers", [], |r| r.get(0))?
        } else if kind == Analysis::Transactions {
            db.query_row("SELECT count(*) FROM tx_time_locations", [], |r| r.get(0))?
        } else {
            0
        };
        Ok(Self {
            tables: vec![],
            source,
            db_path,
            _scratch: scratch,
            warnings,
            path: path.to_owned(),
            kind,
            hash,
            length,
            version,
            engine,
            issues,
            header_count,
            total,
        })
    }
    fn select(&self, q: &LogQuery) -> String {
        let (title, key) = match self.kind {
            Analysis::Tracker => unreachable!(),
            Analysis::Transactions if q.headers => ("FieldName", "LSN"),
            Analysis::Transactions => ("Redo", "LSN"),
            Analysis::JournalTime | Analysis::JournalFragments => ("FileName", "USN"),
            Analysis::LogPages if q.headers => ("Region", "LSN"),
            Analysis::LogPages => ("Status", "LastEndLSN"),
        };
        let earlier = if self.kind == Analysis::JournalTime {
            " OR instr(lower(EarlierName),lower(?1))>0 OR instr(CAST(EarlierUSN AS TEXT),?1)>0 OR lower(printf('0x%X',EarlierOffset))=lower(?1)"
        } else {
            ""
        };
        format!(
            "SELECT * FROM ({}) WHERE ?1='' OR instr(lower({title}),lower(?1))>0 OR instr(lower(CAST({key} AS TEXT)),lower(?1))>0 OR lower(printf('0x%X',OffsetBytes))=lower(?1){earlier}",
            self.kind.projection(q.headers)
        )
    }
    fn ordered(&self, q: &LogQuery) -> String {
        let order = match q.order {
            1 => " ASC",
            -1 => " DESC",
            _ => " ASC",
        };
        let secondary = if self.kind == Analysis::LogPages && q.headers {
            if q.order < 0 {
                ", PageStart DESC"
            } else {
                ", PageStart"
            }
        } else if self.kind == Analysis::Transactions && q.headers {
            if q.order < 0 {
                ", FieldIndex DESC"
            } else {
                ", FieldIndex"
            }
        } else {
            ""
        };
        format!("{} ORDER BY OffsetBytes{order}{secondary}", self.select(q))
    }
    pub fn page(&self, q: &LogQuery) -> Result<LogPage> {
        if self.kind == Analysis::Tracker {
            return self.tracker_page(q);
        }
        let db = Connection::open_with_flags(&self.db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let total = if q.text.is_empty() {
            if q.headers {
                self.header_count
            } else {
                self.total
            }
        } else {
            db.query_row(
                &format!("SELECT count(*) FROM ({})", self.select(q)),
                [&q.text],
                |r| r.get(0),
            )?
        };
        let mut stmt = db.prepare(&format!("{} LIMIT ?2 OFFSET ?3", self.ordered(q)))?;
        let names = stmt
            .column_names()
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>();
        let mut rows = vec![];
        let mut data = stmt.query(params![q.text, LOG_LIMIT, q.start])?;
        while let Some(r) = data.next()? {
            let mut fields = Vec::new();
            for (i, k) in names.iter().enumerate() {
                let v = r.get_ref(i)?;
                let text = match v {
                    ValueRef::Null => "NULL".into(),
                    ValueRef::Text(b"") => tr("빈 문자열", "Empty string").into(),
                    ValueRef::Blob(b) if b.len() <= 16 => crate::reference(b),
                    ValueRef::Integer(n) if k == "Reason" || k == "FileAttributes" => {
                        format!("0x{n:08X}")
                    }
                    _ => value(v),
                };
                fields.push((k.clone(), text));
            }
            let pair = if self.kind == Analysis::Transactions && q.headers {
                Some(TimePair {
                    undo: r.get("UndoTicks")?,
                    redo: r.get("RedoTicks")?,
                    positions: [r.get("UndoLocationsLE")?, r.get("RedoLocationsLE")?],
                })
            } else if self.kind == Analysis::JournalTime {
                Some(TimePair {
                    undo: r.get::<_, i64>("EarlierFileTime")? - 116_444_736_000_000_000,
                    redo: r.get::<_, i64>("LaterFileTime")? - 116_444_736_000_000_000,
                    positions: [
                        stamp_positions(r.get("EarlierOffset")?, r.get("EarlierVersion")?)?,
                        stamp_positions(r.get("OffsetBytes")?, r.get("MajorVersion")?)?,
                    ],
                })
            } else {
                None
            };
            let mut title = fields[1].1.clone();
            let mut key = fields[2].1.clone();
            if let Some(TimePair { undo, redo, .. }) = pair {
                let delta = i128::from(redo) - i128::from(undo);
                let diff = forensic_locale::ui_format!(
                    "{}{}.{:07}초",
                    "{}{}.{:07} s",
                    if delta < 0 { "−" } else { "+" },
                    delta.abs() / 10_000_000,
                    delta.abs() % 10_000_000
                );
                if self.kind == Analysis::Transactions {
                    title = utc(redo, 0);
                }
                key = diff.clone();
                fields.retain(|(k, _)| !k.ends_with("LocationsLE"));
                fields.splice(
                    0..0,
                    [
                        (tr("이전 (UTC)", "Before (UTC)").into(), utc(undo, 0)),
                        (tr("이후 (UTC)", "After (UTC)").into(), utc(redo, 0)),
                        (tr("시각 차이", "Time delta").into(), diff),
                    ],
                );
            }
            rows.push(LogEntry {
                types: vec![],
                times: pair,
                at: r.get(0)?,
                size: r.get(3)?,
                title,
                directory: if matches!(
                    self.kind,
                    Analysis::JournalTime | Analysis::JournalFragments
                ) && matches!(r.get_ref(1)?,ValueRef::Text(b) if !b.is_empty())
                {
                    r.get::<_, Option<u32>>("FileAttributes")?
                        .map(|v| v & 16 != 0)
                } else {
                    None
                },
                key,
                fields,
            });
        }
        Ok(LogPage { total, rows })
    }
    pub fn spans(&self, item: &LogEntry) -> Result<Vec<TimeSpan>> {
        let Some(pair) = &item.times else {
            return Ok(vec![]);
        };
        let mut spans = Vec::new();
        for (j, (side, time)) in [
            (tr("이전", "Previous"), pair.undo),
            (tr("이후", "Later"), pair.redo),
        ]
        .into_iter()
        .enumerate()
        {
            let loc = &pair.positions[j];
            ensure!(
                loc.len() == 64,
                tr(
                    "시각을 기록한 위치를 확인할 수 없습니다.",
                    "Cannot verify timestamp offset."
                )
            );
            let positions = loc
                .as_chunks::<8>()
                .0
                .iter()
                .map(|b| u64::from_le_bytes(*b))
                .collect::<Vec<_>>();
            let mut stamp = [0u8; 8];
            let mut i = 0;
            while i < 8 {
                let start = i;
                let at = positions[start];
                ensure!(
                    at < self.length,
                    tr(
                        "원본 범위를 벗어난 위치입니다.",
                        "Outside the source range."
                    )
                );
                i += 1;
                while i < 8 && positions[i] == at + (i - start) as u64 {
                    i += 1;
                }
                let mut input = &self.source;
                input.seek(SeekFrom::Start(at))?;
                input.read_exact(&mut stamp[start..i])?;
                spans.push(TimeSpan {
                    side,
                    bytes: Evidence {
                        origin: Origin::Source {
                            sha256: self.hash.clone(),
                        },
                        base: at,
                        bytes: stamp[start..i].to_vec(),
                        cursor: 0,
                        length: i - start,
                    },
                });
            }
            ensure!(
                i128::from(u64::from_le_bytes(stamp)) == i128::from(time) + 116_444_736_000_000_000,
                tr(
                    "기록 위치의 시각 바이트가 색인과 다릅니다.",
                    "Timestamp bytes differ from the index."
                )
            );
        }
        Ok(spans)
    }
    pub fn detail(&self, item: &LogEntry) -> Result<Vec<(String, String)>> {
        let mut fields = item.fields.clone();
        if self.kind == Analysis::JournalFragments
            && let Some(timestamp) = fields
                .iter()
                .find(|(k, _)| k == "FileTimeUTC")
                .and_then(|(_, s)| s.parse::<i64>().ok())
        {
            fields.insert(
                3,
                (
                    tr("기록 시각 (UTC)", "Time (UTC)").into(),
                    utc(timestamp, 11_644_473_600),
                ),
            );
        }
        if self.kind == Analysis::Transactions && item.times.is_none() {
            let db = Connection::open_with_flags(&self.db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            let id = item
                .fields
                .last()
                .context(tr("레코드 번호가 없습니다.", "Missing record number."))?
                .1
                .parse::<i64>()?;
            for sql in [
                "SELECT side,name,file,parent,short_name FROM tx_names WHERE id=? ORDER BY rowid",
                "SELECT side,created,modified,changed,accessed FROM tx_times WHERE id=? ORDER BY rowid",
            ] {
                let mut stmt = db.prepare(sql)?;
                let keys = stmt
                    .column_names()
                    .iter()
                    .map(|s| s.to_string())
                    .collect::<Vec<_>>();
                let mut result = stmt.query([id])?;
                while let Some(r) = result.next()? {
                    let side: String = r.get(0)?;
                    for (i, k) in keys.iter().enumerate().skip(1) {
                        let v = r.get_ref(i)?;
                        let text = match v {
                            ValueRef::Null => "NULL".into(),
                            ValueRef::Blob(b) if b.len() <= 16 => crate::reference(b),
                            _ => value(v),
                        };
                        if let ValueRef::Integer(ticks) = v
                            && matches!(k.as_str(), "created" | "modified" | "changed" | "accessed")
                        {
                            fields.push((
                                format!("{side} · {k}"),
                                format!("{} UTC  ·  {ticks}", utc(ticks, 0)),
                            ));
                        } else {
                            fields.push((format!("{side} · {k}"), text));
                        }
                    }
                }
            }
        }
        Ok(fields)
    }
    pub fn raw(&self, item: &LogEntry, relative: usize) -> Result<Evidence> {
        let mut source = &self.source;
        ensure!(
            relative < item.size,
            tr("선택 범위를 확인하세요.", "Check the selection.")
        );
        let base = item
            .at
            .checked_add(relative as u64)
            .context(tr("원본 위치를 확인하세요.", "Check the source offset."))?;
        ensure!(
            base < self.length,
            tr(
                "이 구간은 원본에 남아 있지 않습니다.",
                "This region is missing from the source."
            )
        );
        let len = (item.size - relative)
            .min(64)
            .min((self.length - base) as usize);
        let mut bytes = vec![0u8; len];
        source.seek(SeekFrom::Start(base))?;
        source.read_exact(&mut bytes)?;
        Ok(Evidence {
            origin: Origin::Source {
                sha256: self.hash.clone(),
            },
            base,
            bytes,
            cursor: 0,
            length: 1,
        })
    }
    pub fn csv(&self, q: &LogQuery, dest: &Path, cancel: &Cancel) -> Result<usize> {
        if self.kind == Analysis::Tracker {
            return self.tracker_csv(q, dest, cancel);
        }
        let db = Connection::open_with_flags(&self.db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let mut stmt = db.prepare(&self.ordered(q))?;
        let mut count = 0;
        save_new(dest, |file| {
            file.write_all(&[0xef, 0xbb, 0xbf])?;
            let mut writer = csv::Writer::from_writer(file);
            let mut names = vec!["SourcePath", "SourceSHA256", "Module"];
            names.extend(stmt.column_names());
            writer.write_record(names)?;
            let mut data = stmt.query([&q.text])?;
            while let Some(row) = data.next()? {
                cancel.check()?;
                let mut values = vec![
                    self.path.to_string_lossy().into_owned(),
                    self.hash.clone(),
                    self.kind.spec().1.to_owned(),
                ];
                for i in 0..row.as_ref().column_count() {
                    values.push(value(row.get_ref(i)?));
                }
                writer.write_record(values)?;
                count += 1;
            }
            writer.flush()?;
            cancel.check()
        })?;
        Ok(count)
    }
}
