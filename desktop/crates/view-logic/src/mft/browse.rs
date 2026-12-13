use super::Snapshot;
use crate::{
    Cancel, Evidence, Manifest, Origin, Page, Query, ReadProblem, Span, reference, save_new,
};
use anyhow::{Context, Result, ensure};
use forensic_locale::tr;
use rusqlite::{Row, params};
use serde::Serialize;
use std::{
    collections::HashSet,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

pub struct MftIndex {
    snapshot: Snapshot,
    pub info: Manifest,
    _scratch: tempfile::TempDir,
}

#[derive(Clone, Debug, Serialize)]
pub struct MftRow {
    pub id: Vec<u8>,
    pub in_use: bool,
    pub directory: bool,
    pub complete: bool,
    pub links: usize,
    pub base: u64,
    pub name: Option<String>,
    pub parent: Option<Vec<u8>>,
    pub namespace: Option<u8>,
    pub pos: u64,
    pub attr: Option<usize>,
    pub path: String,
    pub note: Option<crate::Wording<&'static str>>,
}

impl MftRow {
    pub fn location(&self) -> (u64, Option<usize>) {
        (self.pos, self.attr)
    }
    pub fn name(&self) -> &str {
        self.name
            .as_deref()
            .unwrap_or(tr("이름 기록 없음", "No recorded name"))
    }
    pub fn scope(&self) -> &'static str {
        match self.namespace {
            Some(0) => "POSIX",
            Some(1) => "Win32",
            Some(2) => "DOS",
            Some(3) => "Win32 + DOS",
            Some(_) => tr("미상", "Unknown"),
            None => tr("해당 없음", "N/A"),
        }
    }
    pub fn status(&self) -> &'static str {
        if self.in_use {
            tr("할당", "Allocated")
        } else {
            tr("할당 해제", "Unallocated")
        }
    }
    pub fn json(&self) -> String {
        crate::ntfs::record_json(self)
    }
    fn from_sql(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            in_use: row.get(1)?,
            directory: row.get(2)?,
            complete: row.get(3)?,
            links: row.get(4)?,
            base: row.get(5)?,
            name: row.get(6)?,
            parent: row.get(7)?,
            namespace: row.get(8)?,
            pos: row.get(9)?,
            attr: row.get(10)?,
            path: String::new(),
            note: None,
        })
    }
}

// A FILE record can contain multiple names, including a DOS alias, or no surviving name.
// Attribute offsets are relative to the owning segment, which can be an extension record.
const ROWS: &str = "SELECT e.id,e.in_use,e.directory,e.names_complete,e.link_count,e.pos AS base,
 n.name,n.parent,n.namespace,coalesce(n.pos,e.pos) AS segment,n.attr_offset
 FROM mft_entries e LEFT JOIN mft_names n ON n.file=e.id
 WHERE (?1='' OR instr(lower(n.name),lower(?1))>0)";

fn order(q: &Query) -> Result<&'static str> {
    Ok(match q.sort.as_str() {
        "" => "base,segment,attr_offset",
        "name+" => "name COLLATE NOCASE,base,segment,attr_offset",
        "name-" => "name COLLATE NOCASE DESC,base,segment,attr_offset",
        "pos+" => "segment,attr_offset",
        "pos-" => "segment DESC,attr_offset DESC",
        "use+" => "in_use,base,segment,attr_offset",
        "use-" => "in_use DESC,base,segment,attr_offset",
        _ => anyhow::bail!(tr("지원하지 않는 MFT 정렬입니다.", "Unsupported MFT sort.")),
    })
}

impl MftIndex {
    pub fn open(path: &Path, cancel: &Cancel) -> Result<Self> {
        Self::open_with_plan(path, &crate::IndexPlan::default(), cancel)
    }
    pub(crate) fn open_with_plan(
        path: &Path,
        plan: &crate::IndexPlan,
        cancel: &Cancel,
    ) -> Result<Self> {
        let scratch = plan.scratch()?;
        let (snapshot, source, issues) = Snapshot::index(path, scratch.path(), cancel)?;
        cancel.check()?;
        let info = Manifest {
            version: 1,
            engine: source.engine.clone(),
            total: source.rows,
            issues,
            folders: vec![],
            skipped: vec![],
            sources: vec![source],
        };
        Ok(Self {
            snapshot,
            info,
            _scratch: scratch,
        })
    }
    fn resolve(&self, r: &mut MftRow) -> Result<()> {
        let Some(mut parent) = r.parent.clone() else {
            r.note = Some(crate::Wording(
                "판독한 이름 속성이 없습니다.",
                "No readable name attribute.",
            ));
            return Ok(());
        };
        let mut names = vec![r.name().to_owned()];
        let mut seen = HashSet::from([r.id.clone()]);
        let warning = loop {
            if parent.len() != 8 || parent[6..] == [0, 0] {
                break Some(crate::Wording(
                    "상위 폴더의 참조 번호를 확인할 수 없습니다.",
                    "Unknown parent reference.",
                ));
            }
            if parent[..6] == [5, 0, 0, 0, 0, 0] && self.snapshot.root_matches(&parent)? {
                if r.id == parent && r.name() == "." {
                    names.clear();
                }
                break None;
            }
            if !seen.insert(parent.clone()) || seen.len() > 256 {
                break Some(crate::Wording(
                    "상위 폴더 참조가 반복되거나 너무 깊습니다.",
                    "Parent chain loops or is too deep.",
                ));
            }
            let p = match self.snapshot.directory(&parent)? {
                Ok(p) => p,
                Err(reason) => break Some(reason),
            };
            if p.name.is_empty()
                || p.name.contains(['\\', '/', '\0'])
                || matches!(p.name.as_str(), "." | "..")
            {
                break Some(crate::Wording(
                    "상위 폴더 이름을 경로로 연결할 수 없습니다.",
                    "Cannot build a path from parent names.",
                ));
            }
            names.push(p.name);
            parent = p.parent;
        };
        names.reverse();
        r.path = names.join("\\");
        if warning.is_none() {
            r.path.insert(0, '\\');
        }
        r.note = warning;
        Ok(())
    }
    pub fn search(&self, q: &Query, anchor: Option<&MftRow>) -> Result<Page<MftRow>> {
        ensure!(
            q.limit > 0,
            tr("페이지 크기를 확인하세요.", "Check the page size.")
        );
        let order = order(q)?;
        let text = q.text.trim();
        let db = &self.snapshot.db;
        let total: usize =
            db.query_row(&format!("SELECT count(*) FROM ({ROWS})"), [text], |r| {
                r.get(0)
            })?;
        let start = if let Some(a) = anchor {
            let rank:usize=db.query_row(&format!("SELECT n FROM (SELECT segment,attr_offset,row_number() OVER(ORDER BY {order})-1 n FROM ({ROWS})) WHERE segment=?2 AND attr_offset IS ?3"),params![text,a.pos,a.attr],|r|r.get(0))?;
            rank / q.limit * q.limit
        } else {
            q.start.min(total.saturating_sub(1) / q.limit * q.limit)
        };
        let mut stmt = db.prepare(&format!(
            "SELECT * FROM ({ROWS}) ORDER BY {order} LIMIT ?2 OFFSET ?3"
        ))?;
        let mut rows = stmt
            .query_map(params![text, q.limit, start], MftRow::from_sql)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for r in &mut rows {
            self.resolve(r)?;
        }
        Ok(Page {
            total,
            start,
            rows,
            distinct_files: None,
            unavailable: 0,
        })
    }
    pub fn evidence(&mut self, r: &MftRow) -> Result<Evidence> {
        let snap = &mut self.snapshot;
        let mut bytes = vec![0; snap.record_size];
        snap.file.seek(SeekFrom::Start(r.pos))?;
        snap.file.read_exact(&mut bytes)?;
        ensure!(
            bytes.starts_with(b"FILE"),
            tr(
                "FILE 서명을 확인할 수 없습니다.",
                "Cannot verify FILE signature."
            )
        );
        if let Some(at) = r.attr {
            ensure!(
                bytes.get(at..at.saturating_add(4)) == Some(&[0x30, 0, 0, 0]),
                tr(
                    "$FILE_NAME 속성 위치가 다릅니다.",
                    "$FILE_NAME offset mismatch."
                )
            );
        }
        Ok(Evidence {
            origin: Origin::Mft {
                sha256: snap.hash.clone(),
                reference: r.id.clone(),
            },
            base: r.pos,
            bytes,
            cursor: r.attr.unwrap_or(0),
            length: 4,
        })
    }
    pub fn export(&self, q: &Query, path: &Path) -> Result<()> {
        let order = order(q)?;
        let mut stmt = self
            .snapshot
            .db
            .prepare(&format!("SELECT * FROM ({ROWS}) ORDER BY {order}"))?;
        save_new(path, |out| {
            let mut writer = csv::Writer::from_writer(out);
            writer.write_record([
                "MftSHA256",
                "Reference",
                "BaseOffset",
                "SegmentOffset",
                "AttributeOffset",
                "InUse",
                "Directory",
                "LinkCount",
                "NamesComplete",
                "Namespace",
                "ParentReference",
                "FileName",
                "ResolvedPath",
                "PathIssue",
            ])?;
            for row in stmt.query_map([q.text.trim()], MftRow::from_sql)? {
                let mut r = row?;
                self.resolve(&mut r)?;
                writer.write_record([
                    self.snapshot.hash.clone(),
                    reference(&r.id),
                    r.base.to_string(),
                    r.pos.to_string(),
                    r.attr.map(|a| a.to_string()).unwrap_or_default(),
                    r.in_use.to_string(),
                    r.directory.to_string(),
                    r.links.to_string(),
                    r.complete.to_string(),
                    r.namespace.map(|n| n.to_string()).unwrap_or_default(),
                    r.parent.as_deref().map(reference).unwrap_or_default(),
                    r.name.unwrap_or_default(),
                    r.path,
                    r.note.unwrap_or_default().to_string(),
                ])?;
            }
            writer.flush().context(tr(
                "MFT 검색 결과를 저장하지 못했습니다.",
                "Could not save MFT results.",
            ))
        })
    }
    pub(crate) fn problems(&self, start: usize) -> Result<Vec<ReadProblem>> {
        let mut stmt = self
            .snapshot
            .db
            .prepare("SELECT pos,reason FROM mft_warnings ORDER BY pos LIMIT ?1 OFFSET ?2")?;
        let rows = stmt.query_map(params![crate::PROBLEM_PAGE, start], |row| {
            Ok(ReadProblem {
                code: row.get(1)?,
                detail: String::new(),
                record_id: None,
                field: None,
                folder: None,
                can_open: false,
                range: Some(Span {
                    offset: row.get(0)?,
                    length: 0,
                }),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}
