use super::*;
use anyhow::{bail, ensure};
use forensic_locale::tr;
use std::path::Path;

pub(super) struct Editor {
    pub input: Entity<InputState>,
    _subscription: Subscription,
}
pub(super) fn pasted(value: &str) -> &str {
    let s = value.trim();
    s.strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(s)
}
pub(super) fn path_key(p: &Path) -> String {
    let value = p.to_string_lossy();
    let p = Path::new(pasted(&value));
    std::path::absolute(p)
        .unwrap_or_else(|_| p.to_owned())
        .to_string_lossy()
        .replace('/', "\\")
        .to_uppercase()
}
fn validate(paths: &[PathBuf], product: Product) -> Result<Vec<PathBuf>> {
    let mut values = Vec::new();
    let mut keys = std::collections::HashSet::new();
    for (i, path) in paths.iter().enumerate() {
        let path = path
            .to_str()
            .map_or_else(|| path.clone(), |s| PathBuf::from(pasted(s)));
        if path.as_os_str().is_empty() {
            if i == 0 && product == Product::Ntfs && paths.len() == 2 {
                values.push(PathBuf::new());
            }
            if product == Product::Mail && i + 1 < paths.len() {
                bail!(forensic_locale::ui_format!(
                    "{}번째 메일 경로를 입력하거나 목록에서 제외하세요.",
                    "Enter a path for message file {} or remove it.",
                    i + 1
                ));
            }
            continue;
        }
        ensure!(
            keys.insert(path_key(&path)),
            forensic_locale::ui_format!(
                "{}번째 경로가 다른 원본과 같습니다.",
                "Path {} duplicates another source.",
                i + 1
            )
        );
        ensure!(
            path.is_absolute(),
            forensic_locale::ui_format!(
                "{}번째 원본의 전체 경로를 입력하세요.",
                "Enter the full path for source {}.",
                i + 1
            )
        );
        values.push(path);
    }
    ensure!(
        !keys.is_empty(),
        tr("분석할 파일의 경로를 입력하세요.", "Enter a file path.")
    );
    Ok(source_slots(product, values))
}

pub(super) fn source_slots(product: Product, mut paths: Vec<PathBuf>) -> Vec<PathBuf> {
    if product == Product::Ntfs && paths.len() == 1 && view_logic::is_mft(&paths[0]) {
        paths.insert(0, PathBuf::new());
    }
    paths
}

pub(super) fn source_hint(mail: bool, i: usize) -> &'static str {
    if mail {
        tr("메일 파일의 전체 경로", "Full path to mail file")
    } else if i == 0 {
        tr("변경 저널 파일의 전체 경로", "Full path to change journal")
    } else {
        tr(
            "마스터 파일 테이블의 전체 경로",
            "Full path to master file table",
        )
    }
}

impl Desktop {
    pub(super) fn sync_sources(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let mail = self.product == Product::Mail;
        let n = self.paths.len().max(if mail { 1 } else { 2 });
        self.editors.truncate(n);
        for i in 0..n {
            let value = self
                .paths
                .get(i)
                .map(|p| p.to_string_lossy())
                .unwrap_or_default();
            if self
                .editors
                .get(i)
                .is_some_and(|e| e.input.read(cx).value().as_ref() == value.as_ref())
            {
                continue;
            }
            let hint = source_hint(mail, i);
            let input = cx.new(|cx| {
                InputState::new(w, cx)
                    .placeholder(hint)
                    .default_value(value.into_owned())
            });
            let subscription =
                cx.subscribe_in(&input, w, move |s, input, ev: &InputEvent, w, cx| {
                    if s.busy.is_some() || s.editors.get(i).is_none_or(|e| e.input != *input) {
                        return;
                    }
                    match ev {
                        InputEvent::Change => {
                            let next = input.read(cx).value();
                            if s.paths
                                .get(i)
                                .map(|p| p.to_string_lossy())
                                .unwrap_or_default()
                                .as_ref()
                                == next.as_ref()
                            {
                                return;
                            }
                            if i >= s.paths.len() {
                                s.paths.resize(i + 1, PathBuf::new());
                            }
                            s.discovered.remove(&s.paths[i]);
                            s.paths[i] = PathBuf::from(next.to_string());
                            s.changed_sources = true;
                            s.message.clear();
                            cx.notify();
                        }
                        InputEvent::PressEnter { .. } => s.command(Cmd::Open, w, cx),
                        _ => {}
                    }
                });
            let editor = Editor {
                input,
                _subscription: subscription,
            };
            if i < self.editors.len() {
                self.editors[i] = editor;
            } else {
                self.editors.push(editor);
            }
        }
    }
    pub(super) fn index_plan(&self, cx: &App) -> view_logic::IndexPlan {
        let value = self.index_folder.read(cx).value();
        let path = pasted(&value);
        view_logic::IndexPlan {
            mode: self.index_mode,
            folder: (!path.is_empty()).then(|| PathBuf::from(path)),
        }
    }
    pub(super) fn index_command(
        &mut self,
        action: IndexAction,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            IndexAction::Show => {
                self.index_before = Some((self.index_plan(cx), self.index_reuse));
                self.message.clear();
            }
            IndexAction::Close => {
                if let Some((plan, reuse)) = self.index_before.take() {
                    self.index_mode = plan.mode;
                    self.index_reuse = reuse;
                    let value = plan
                        .folder
                        .map(|d| d.display().to_string())
                        .unwrap_or_default();
                    self.index_folder
                        .update(cx, |s, cx| s.set_value(value, w, cx));
                }
                self.message.clear();
            }
            IndexAction::Apply => {
                if let Err(e) = self.index_plan(cx).validate() {
                    self.message = e.to_string();
                    self.index_folder.update(cx, |s, cx| s.focus(w, cx));
                    cx.notify();
                    return;
                }
                self.index_before = None;
                self.message.clear();
            }
            IndexAction::Mode(mode) => self.index_mode = mode,
            IndexAction::Reuse => self.index_reuse = !self.index_reuse,
            IndexAction::Folder => {
                let mut picker = rfd::FileDialog::new()
                    .set_title(tr("임시 색인 폴더 선택", "Select temporary index folder"))
                    .set_parent(&*w);
                if let Some(dir) = self.index_plan(cx).folder.filter(|d| d.is_dir()) {
                    picker = picker.set_directory(dir);
                }
                if let Some(dir) = picker.pick_folder() {
                    self.message.clear();
                    self.index_folder
                        .update(cx, |s, cx| s.set_value(dir.display().to_string(), w, cx));
                }
            }
        }
        w.focus(&self.focus, cx);
        cx.notify();
    }
    pub(super) fn analyze_locations(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        match validate(&self.paths, self.product) {
            Ok(paths) => {
                self.paths = paths;
                w.focus(&self.focus, cx);
                self.work(None, w, cx)
            }
            Err(e) => self.message = e.to_string(),
        }
    }
    pub(super) fn output_folder(&self, cx: &App) -> Option<PathBuf> {
        let value = self.output.read(cx).value();
        let path = pasted(&value);
        (!path.is_empty()).then(|| Path::new(path).to_owned())
    }
}
#[cfg(test)]
mod tests {
    use super::{Path, PathBuf, Product, validate};
    #[test]
    fn quoted_locations_keep_order_and_reject_partial_or_repeated_inputs() {
        let paths = [
            PathBuf::from(r#""C:\자료 폴더\$J""#),
            PathBuf::from(r"C:\자료 폴더\$MFT"),
        ];
        let normalized = validate(&paths, Product::Ntfs).unwrap();
        assert_eq!(normalized[0], Path::new(r"C:\자료 폴더\$J"));
        assert_eq!(normalized[1], paths[1]);
        let single = vec![PathBuf::new(), paths[1].clone()];
        assert_eq!(validate(&single, Product::Ntfs).unwrap(), single);
        assert_eq!(validate(&paths[1..], Product::Ntfs).unwrap(), single);
        assert!(validate(&[PathBuf::new(), PathBuf::new()], Product::Ntfs).is_err());
        assert!(validate(&[paths[0].clone(), normalized[0].clone()], Product::Mail).is_err());
        assert!(
            validate(
                &[
                    PathBuf::from(r"C:\Example\InBox.mbox"),
                    PathBuf::from("c:/example/inbox.MBOX")
                ],
                Product::Mail
            )
            .is_err()
        );
        assert!(validate(&[PathBuf::from("mail.eml")], Product::Mail).is_err());
    }
}
