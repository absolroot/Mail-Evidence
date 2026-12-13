use super::{Desktop, Product};
use anyhow::{Result, ensure};
use forensic_locale::tr;
use std::{env, path::PathBuf, process::Command};

fn classic_executable(product: Product, mut current: PathBuf) -> PathBuf {
    current.set_file_name(match product {
        Product::Ntfs => "NtfsTracer.exe",
        Product::Mail => "MailEvidence.exe",
    });
    current
}

impl Desktop {
    pub(super) fn can_reopen_classic(&self) -> bool {
        self.case.as_ref().is_some_and(|case| {
            let sources = &case.info.sources;
            !sources.is_empty()
                && (self.product == Product::Mail || sources.len() <= 2)
                && sources.iter().all(|s| s.image_origin.is_none())
        })
    }

    pub(super) fn open_classic(&self, with_sources: bool) -> Result<()> {
        let exe = classic_executable(self.product, env::current_exe()?);
        ensure!(
            exe.is_file(),
            "{}",
            tr(
                "배포 ZIP의 모든 파일을 같은 폴더에 풀어 주세요.",
                "Extract the entire release ZIP into one folder."
            )
        );
        let mut app = Command::new(&exe);
        app.current_dir(exe.parent().unwrap());
        if with_sources {
            ensure!(
                self.can_reopen_classic(),
                "{}",
                tr("원본을 다시 선택해 주세요.", "Select the sources again.")
            );
            // Never pass uncommitted input fields, skipped files or temporary image extracts.
            for source in &self.case.as_ref().unwrap().info.sources {
                let path = source.selected_path.as_ref().unwrap_or(&source.path);
                let path = std::path::absolute(path)?;
                ensure!(
                    path.is_file(),
                    "{}",
                    tr("원본 파일을 찾을 수 없습니다.", "Source file not found.")
                );
                app.arg(path);
            }
        }
        app.spawn()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn classic_uses_the_installed_sibling() {
        let dir = PathBuf::from(r"C:\Program Files\Desktop");
        for (product, expected) in [
            (Product::Ntfs, "NtfsTracer.exe"),
            (Product::Mail, "MailEvidence.exe"),
        ] {
            assert_eq!(
                classic_executable(product, dir.join("desktop.exe")),
                dir.join(expected)
            );
        }
    }
}
