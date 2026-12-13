use super::*;
use forensic_locale::tr;

#[derive(Debug)]
pub struct ChangeField {
    pub key: &'static str,
    pub values: [Option<String>; 2],
    pub equal: Option<bool>,
    ranges: [Option<(usize, usize)>; 2],
}
#[derive(Debug)]
pub struct ChangePair {
    pub records: [Record; 2],
    pub fields: Vec<ChangeField>,
    sources: [Evidence; 2],
}
impl Activity {
    pub fn is_rename(&self) -> bool {
        matches!(&self.sources[..],[before,after,..] if before.reason==0x1000 && after.reason==0x2000 && before.file==after.file && before.related(after))
    }
}
impl Journal {
    pub fn comparison(&mut self, event: &Activity) -> Result<ChangePair> {
        ensure!(
            event.is_rename(),
            tr(
                "변경 전후를 확인하려면 같은 파일의 이전 이름과 새 이름 기록이 필요합니다.",
                "Comparison requires old and new names for the same file."
            )
        );
        let records = [event.sources[0].clone(), event.sources[1].clone()];
        let sources = [self.evidence(&records[0])?, self.evidence(&records[1])?];
        let layouts = [
            records[0].fields(&sources[0]),
            records[1].fields(&sources[1]),
        ];
        let mut keys = vec!["FileName", "ParentFileReferenceNumber", "Reason"];
        for &(_, _, key) in layouts.iter().flatten().flatten() {
            if !keys.contains(&key) {
                keys.push(key)
            }
        }
        let mut fields = vec![];
        for key in keys {
            let ranges = [0, 1].map(|i| {
                layouts[i]
                    .as_ref()?
                    .iter()
                    .find(|(_, _, name)| *name == key)
                    .map(|&(at, n, _)| (at, n))
            });
            let slices = [0, 1].map(|i| {
                let (at, n) = ranges[i]?;
                sources[i].bytes.get(at..at + n)
            });
            let equal = slices[0].zip(slices[1]).map(|(a, b)| a == b);
            if key == "FileReferenceNumber" {
                ensure!(
                    equal == Some(true)
                        && slices[0].is_some_and(|b| reference(b) == reference(&records[0].file)),
                    tr(
                        "두 원본에서 같은 파일 참조 번호를 확인할 수 없습니다.",
                        "Cannot confirm a common file reference."
                    )
                );
            }
            let values = [0, 1].map(|i| {
                let bytes = slices[i]?;
                let r = &records[i];
                Some(match key {
                    "FileName" => r.name.clone()?,
                    "Reason" => format!("{}  ·  0x{:08X}", r.reason(), r.reason),
                    "SourceInfo" | "FileAttributes" => {
                        format!("0x{:08X}", u32::from_le_bytes(bytes.try_into().ok()?))
                    }
                    "USN" => r.usn.to_string(),
                    "TimeStamp" => format!("{} UTC", r.date()),
                    "RecordLength" | "FileNameLength" | "FileNameOffset" => {
                        forensic_locale::ui_format!("{} 바이트", "{} bytes", reference(bytes))
                    }
                    _ => reference(bytes),
                })
            });
            fields.push(ChangeField {
                key,
                values,
                equal,
                ranges,
            });
        }
        Ok(ChangePair {
            records,
            fields,
            sources,
        })
    }
}
impl ChangePair {
    pub fn initial(&self) -> usize {
        usize::from(self.fields[0].equal == Some(true) && self.fields[1].equal == Some(false))
    }
    pub fn selected(&self, index: usize, side: usize) -> Option<Evidence> {
        let (at, n) = self
            .fields
            .get(index)?
            .ranges
            .get(side)
            .copied()
            .flatten()?;
        let mut e = self.sources[side].clone();
        e.select(e.base + at as u64, n).ok()?;
        Some(e)
    }
}
