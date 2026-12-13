use forensic_locale::tr;
mod browse;
use super::{
    Cancel, Evidence, Origin, Source,
    process::{Guard, command},
};
use anyhow::{Context, Result, ensure};
pub use browse::{MftIndex, MftRow};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde::Serialize;
use std::{
    fs::{File, OpenOptions},
    io::{Read, Seek, SeekFrom},
    os::windows::fs::OpenOptionsExt,
    path::Path,
    time::Duration,
};

pub(crate) struct Snapshot {
    pub(crate) db: Connection,
    file: File,
    record_size: usize,
    hash: String,
}
#[derive(Debug, Serialize, Clone)]
pub struct NameProof {
    pub name: String,
    pub parent: Vec<u8>,
    pub id: Vec<u8>,
    pub pos: u64,
    pub attr_offset: usize,
    pub namespace: u8,
}
impl Snapshot {
    pub fn index(path: &Path, scratch: &Path, cancel: &Cancel) -> Result<(Self, Source, usize)> {
        let file = OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(path)
            .context(tr("$MFT를 열 수 없습니다.", "Cannot open $MFT."))?;
        let output = scratch.join("mft.db");
        let mut child = Guard(
            command("ntfstracer-cli.exe")?
                .arg("mft")
                .arg(path)
                .arg(&output)
                .spawn()?,
        );
        child.finish(cancel, Duration::from_secs(3600))?;
        let db = Connection::open_with_flags(output, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let (hash,length,count,skipped,record_size,engine):(String,u64,usize,usize,usize,String)=db.query_row(
            "SELECT hash,bytes,records,skipped,record_size,engine_version FROM artifact_meta,mft_summary,pragma_application_id,pragma_user_version
             WHERE application_id=0x4A44534B AND user_version=1 AND module='mft' AND schema_version=1
             AND source_sha256=hash AND source_size=bytes AND (SELECT count(*) FROM artifact_meta)=1 AND (SELECT count(*) FROM mft_summary)=1",
            [],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?))).context(tr("$MFT 색인 버전이나 원본 정보가 다릅니다.", "$MFT index version or source mismatch."))?;
        ensure!(
            hash.len() == 64
                && hash.bytes().all(|b| b.is_ascii_hexdigit())
                && length == file.metadata()?.len()
                && count > 0
                && (512..=65536).contains(&record_size),
            tr(
                "$MFT의 원본 정보와 레코드 크기를 확인하세요.",
                "Check $MFT source details and record size."
            )
        );
        let source = Source {
            image_origin: None,
            selected_path: None,
            first_issue: None,
            id: hash.clone(),
            path: path.to_owned(),
            length,
            sha256: hash.clone(),
            format: "Master File Table ($MFT)".into(),
            rows: count,
            issues: skipped,
            file_issues: skipped,
            rule: crate::Wording(
                format!("MFT 색인 형식 1  ·  레코드 {record_size}바이트"),
                format!("MFT index format 1  ·  Record {record_size} bytes"),
            ),
            engine,
        };
        Ok((
            Self {
                db,
                file,
                record_size,
                hash,
            },
            source,
            skipped,
        ))
    }

    pub fn root_matches(&self, id: &[u8]) -> rusqlite::Result<bool> {
        self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM mft_entries WHERE id=? AND directory=1 AND in_use=1)",
            [id],
            |r| r.get(0),
        )
    }
    pub fn directory(
        &self,
        id: &[u8],
    ) -> rusqlite::Result<Result<NameProof, crate::Wording<&'static str>>> {
        let entry: Option<(bool, bool, bool)> = self
            .db
            .prepare_cached("SELECT directory,in_use,names_complete FROM mft_entries WHERE id=?")?
            .query_row([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .optional()?;
        match entry {
            None => {
                let mut lo = id.to_vec();
                let mut hi = id.to_vec();
                lo[6..].fill(0);
                hi[6..].fill(255);
                let reused: bool = self.db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM mft_entries WHERE id BETWEEN ? AND ?)",
                    params![lo, hi],
                    |r| r.get(0),
                )?;
                return Ok(Err(if reused {
                    crate::Wording(
                        "$MFT 항목의 사용 회차가 달라 이전 폴더로 연결할 수 없습니다.",
                        "$MFT sequence number changed. Cannot link the previous folder.",
                    )
                } else {
                    crate::Wording(
                        "$MFT에 해당 상위 폴더 참조가 없습니다.",
                        "Parent reference missing from $MFT.",
                    )
                }));
            }
            Some((false, _, _)) => {
                return Ok(Err(crate::Wording(
                    "$MFT 항목이 폴더가 아닙니다.",
                    "$MFT entry is not a folder.",
                )));
            }
            Some((_, false, _)) => {
                return Ok(Err(crate::Wording(
                    "수집 시점에 할당이 해제된 폴더입니다.",
                    "Folder unallocated at collection.",
                )));
            }
            Some((_, _, false)) => {
                return Ok(Err(crate::Wording(
                    "$MFT의 이름 목록을 모두 읽을 수 없습니다.",
                    "Incomplete $MFT name list.",
                )));
            }
            _ => {}
        }
        let mut stmt = self.db.prepare_cached(
            "SELECT name,parent,pos,attr_offset,namespace FROM mft_names n
            WHERE file=?1 AND (namespace!=2 OR NOT EXISTS(SELECT 1 FROM mft_names other
                 WHERE other.file=n.file AND other.parent=n.parent AND other.namespace!=2))
            ORDER BY pos,attr_offset",
        )?;
        let rows = stmt.query_map([id], |r| {
            Ok(NameProof {
                name: r.get(0)?,
                parent: r.get(1)?,
                id: id.to_vec(),
                pos: r.get(2)?,
                attr_offset: r.get(3)?,
                namespace: r.get(4)?,
            })
        })?;
        let mut chosen: Option<NameProof> = None;
        for row in rows {
            let next = row?;
            if let Some(ref previous) = chosen {
                if previous.parent != next.parent || previous.name != next.name {
                    return Ok(Err(crate::Wording(
                        "$MFT에 서로 다른 폴더 이름이나 위치가 남아 있습니다.",
                        "Multiple folder names or locations in $MFT.",
                    )));
                }
            } else {
                chosen = Some(next);
            }
        }
        Ok(chosen.ok_or(crate::Wording(
            "$MFT에 폴더 이름이 없습니다.",
            "No folder name in $MFT.",
        )))
    }

    pub fn read(&mut self, proof: &NameProof) -> Result<Evidence> {
        let mut bytes = vec![0; self.record_size];
        self.file.seek(SeekFrom::Start(proof.pos))?;
        self.file.read_exact(&mut bytes)?;
        // Raw on-disk FILE records retain the update sequence markers. Select the
        // attribute header, not an inferred contiguous name across a sector tail.
        let at = proof.attr_offset;
        ensure!(
            bytes.starts_with(b"FILE") && bytes.get(at..at + 4) == Some(&[0x30, 0, 0, 0]),
            tr(
                "원본의 $FILE_NAME 속성 시작을 확인할 수 없습니다.",
                "Cannot locate the original $FILE_NAME attribute."
            )
        );
        Ok(Evidence {
            origin: Origin::Mft {
                sha256: self.hash.clone(),
                reference: proof.id.clone(),
            },
            base: proof.pos,
            bytes,
            cursor: at,
            length: 4,
        })
    }
}
