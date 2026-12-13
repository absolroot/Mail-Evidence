use crate::Record;
use crate::Wording;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use std::collections::HashSet;

#[derive(Clone, Debug, Default, Serialize)]
pub struct PathInfo {
    pub display: String,
    pub basis: Wording<&'static str>,
    pub notes: Vec<Wording<String>>,
    pub directory_offsets: Vec<u64>,
    pub snapshot: Vec<crate::NameProof>,
}

fn valid(name: &str) -> bool {
    !matches!(name, "" | "." | "..") && !name.contains(['\\', '/', '\0'])
}
fn root(id: &[u8]) -> bool {
    id.len() == 8 && id[..6] == [5, 0, 0, 0, 0, 0]
}
struct Link {
    reason: u32,
    parent: Vec<u8>,
    name: String,
    pos: u64,
}

fn neighbor(
    db: &Connection,
    id: &[u8],
    r: &Record,
    before: bool,
) -> rusqlite::Result<Option<Link>> {
    let sql = if before {
        "SELECT reason,parent,name,pos FROM records WHERE file=?1 AND (attr & 16)!=0 AND segment=?2 AND (usn,pos)<=(?3,?4) ORDER BY usn DESC,pos DESC LIMIT 1"
    } else {
        "SELECT reason,parent,name,pos FROM records WHERE file=?1 AND (attr & 16)!=0 AND segment=?2 AND (usn,pos)>(?3,?4) ORDER BY usn,pos LIMIT 1"
    };
    db.prepare_cached(sql)?
        .query_row(params![id, r.segment, r.usn, r.pos], |row| {
            Ok(Link {
                reason: row.get(0)?,
                parent: row.get(1)?,
                name: row.get(2)?,
                pos: row.get(3)?,
            })
        })
        .optional()
}

pub fn resolve(
    db: &Connection,
    snapshot: Option<&crate::mft::Snapshot>,
    r: &Record,
) -> rusqlite::Result<PathInfo> {
    let mut path = PathInfo::default();
    let Some(leaf) = r.name.as_deref().filter(|s| !s.is_empty()) else {
        path.basis = Wording("이름 기록 없음", "No recorded name");
        return Ok(path);
    };
    if leaf == "." && r.parent == r.file && root(&r.file) && r.file[6..] != [0, 0] {
        path.display = "\\".into();
        path.basis = Wording("USN", "USN");
        return Ok(path);
    }
    if !valid(leaf) {
        path.basis = Wording("이름 확인 필요", "Verify name");
        path.display = leaf.into();
        return Ok(path);
    }
    let mut pieces = vec![leaf.to_string()];
    let mut seen = HashSet::from([r.file.clone()]);
    let mut id = r.parent.clone();
    let issue = loop {
        if id.len() != 8 {
            break Some(Wording(
                "128비트 식별자는 64비트 폴더 참조와 직접 연결할 수 없습니다.",
                "Cannot directly link 128-bit IDs to 64-bit folder references.",
            ));
        }
        if !seen.insert(id.clone()) {
            break Some(Wording(
                "상위 폴더 참조가 순환합니다.",
                "Circular parent reference.",
            ));
        }
        if root(&id) {
            if let Some(mft) = snapshot
                && !mft.root_matches(&id)?
            {
                break Some(Wording(
                    "루트 폴더 참조가 연결한 $MFT와 일치하지 않습니다.",
                    "Root reference differs from linked $MFT.",
                ));
            }
            break (id[6..] == [0, 0]).then_some(Wording(
                "루트 참조에 사용 회차가 없습니다.",
                "Root reference lacks a sequence number.",
            ));
        }
        if pieces.len() >= 128 {
            break Some(Wording(
                "상위 폴더가 128단계를 넘습니다.",
                "More than 128 parent levels.",
            ));
        }
        let before = neighbor(db, &id, r, true)?;
        let after = neighbor(db, &id, r, false)?;
        let link = match (before, after) {
            (Some(a), _) if a.reason & 0x1200 != 0 => {
                break Some(Wording(
                    "이전 이름이나 삭제 기록 이후의 위치를 확인할 수 없습니다.",
                    "Location unknown after a rename or deletion.",
                ));
            }
            (Some(a), Some(b)) if a.name != b.name || a.parent != b.parent => {
                break Some(Wording(
                    "사건 전후의 폴더 이름 또는 위치가 서로 다릅니다.",
                    "Folder name or location differs across the event.",
                ));
            }
            (Some(a), _) if a.reason & 0x10000 != 0 => {
                break Some(Wording(
                    "폴더에 여러 이름이 연결되어 있습니다.",
                    "Multiple folder names.",
                ));
            }
            (Some(a), b) => {
                if b.is_none() {
                    path.notes.push(crate::Wording(
                        format!("{}은 사건 이전의 마지막 기록에서 확인했습니다.", a.name),
                        format!("{} appears in the last record before the event.", a.name),
                    ));
                }
                a
            }
            (None, Some(b)) if b.reason & 0x2100 != 0 => {
                break Some(Wording(
                    "폴더의 생성 또는 새 이름 기록이 사건보다 늦습니다.",
                    "Folder creation or new name follows the event.",
                ));
            }
            (None, Some(b)) if b.reason & 0x1000 != 0 && b.reason & 0x10000 == 0 => {
                path.notes.push(crate::Wording(
                    format!("{}은 이후의 이름 변경 기록에 남은 이전 이름입니다.", b.name),
                    format!("{} is the previous name in a later rename.", b.name),
                ));
                b
            }
            _ => {
                let Some(mft) = snapshot else {
                    break Some(Wording(
                        "같은 저널 구간에 연결할 수 있는 상위 폴더 기록이 없습니다.",
                        "No matching parent in this journal segment.",
                    ));
                };
                let proof = match mft.directory(&id)? {
                    Ok(proof) => proof,
                    Err(reason) => break Some(reason),
                };
                if !valid(&proof.name) {
                    break Some(Wording(
                        "$MFT 폴더 이름을 확인할 수 없습니다.",
                        "Cannot verify $MFT folder name.",
                    ));
                }
                pieces.push(proof.name.clone());
                id = proof.parent.clone();
                path.snapshot.push(proof);
                continue;
            }
        };
        if !valid(&link.name) {
            break Some(Wording(
                "상위 폴더의 이름을 확인할 수 없습니다.",
                "Cannot verify parent name.",
            ));
        }
        path.directory_offsets.push(link.pos);
        pieces.push(link.name);
        id = link.parent;
    };
    path.basis = match (issue, pieces.len()) {
        (None, _) if !path.snapshot.is_empty() => Wording("USN + MFT 추정", "USN + MFT"),
        (Some(_), _) if !path.snapshot.is_empty() => Wording("일부 MFT 추정", "Partial MFT"),
        (None, _) => Wording("USN", "USN"),
        (Some(_), 1) => Wording("상위 폴더 미상", "Parent unknown"),
        _ => Wording("일부 경로", "Partial path"),
    };
    if !path.snapshot.is_empty() {
        path.notes.push(
            Wording(
                "수집 시점의 $MFT로 추정한 폴더가 있습니다. 동일 볼륨 여부를 확인하세요.",
                "Some folders are inferred from $MFT at collection. Verify the volume.",
            )
            .into(),
        );
    }
    if let Some(reason) = issue {
        path.notes.push(reason.into());
    }
    if r.resynced {
        path.notes.push(
            Wording(
                "손상 구간 직후 다시 판독한 기록입니다.",
                "Record recovered immediately after a damaged region.",
            )
            .into(),
        );
    }
    pieces.reverse();
    path.display = format!(
        "{}\\{}",
        if issue.is_some() { "…" } else { "" },
        pieces.join("\\")
    );
    Ok(path)
}
