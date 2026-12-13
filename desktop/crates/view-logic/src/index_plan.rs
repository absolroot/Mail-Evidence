use crate::{Cancel, Source};
use anyhow::{Context, Result, ensure};
use forensic_locale::tr;
use sha2::{Digest, Sha256};
use std::{fs::OpenOptions, io::Read, os::windows::fs::OpenOptionsExt, path::PathBuf};

#[derive(Debug, Default, Copy, Clone, PartialEq, Eq)]
pub enum IndexMode {
    #[default]
    Auto,
    Sequential,
    Parallel,
}
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct IndexPlan {
    pub mode: IndexMode,
    pub folder: Option<PathBuf>,
}
impl IndexPlan {
    pub fn parallel(&self) -> bool {
        match self.mode {
            IndexMode::Auto => std::thread::available_parallelism().is_ok_and(|n| n.get() > 1),
            IndexMode::Parallel => true,
            IndexMode::Sequential => false,
        }
    }
    pub fn validate(&self) -> Result<()> {
        if let Some(p) = &self.folder {
            ensure!(
                p.is_absolute() && p.is_dir(),
                tr(
                    "임시 색인을 만들 폴더의 전체 경로를 확인하세요.",
                    "Check the full temporary index folder path."
                )
            );
        }
        Ok(())
    }
    pub(crate) fn scratch(&self) -> Result<tempfile::TempDir> {
        self.validate()?;
        let mut temp = tempfile::Builder::new();
        temp.prefix("ntfs-desktop-");
        match &self.folder {
            Some(p) => temp.tempdir_in(p),
            None => temp.tempdir(),
        }
        .context(tr(
            "임시 색인 폴더에 쓰기 권한이 있는지 확인하세요.",
            "Check write access to the temporary index folder.",
        ))
    }
    // A live case keeps its original handles. Never trust an arbitrary SQLite file in the chosen folder.
    pub fn same_inputs(
        &self,
        paths: &[PathBuf],
        sources: &[Source],
        cancel: &Cancel,
    ) -> Result<bool> {
        self.validate()?;
        cancel.check()?;
        let paths = paths
            .iter()
            .filter(|p| !p.as_os_str().is_empty())
            .collect::<Vec<_>>();
        if paths.len() != sources.len() || !paths.iter().zip(sources).all(|(p, s)| **p == s.path) {
            return Ok(false);
        }
        let mut buffer = vec![0u8; 1024 * 1024];
        for source in sources {
            let mut file = OpenOptions::new()
                .read(true)
                .share_mode(1)
                .open(&source.path)
                .context(tr(
                    "색인을 재사용할 원본을 열 수 없습니다.",
                    "Cannot open the source for index reuse.",
                ))?;
            if file.metadata()?.len() != source.length {
                return Ok(false);
            }
            let mut hash = Sha256::new();
            loop {
                cancel.check()?;
                let n = file.read(&mut buffer)?;
                if n == 0 {
                    break;
                }
                hash.update(&buffer[..n]);
            }
            if !format!("{:x}", hash.finalize()).eq_ignore_ascii_case(&source.sha256) {
                return Ok(false);
            }
        }
        Ok(true)
    }
}
