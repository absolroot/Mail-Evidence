use super::Cancel;
use anyhow::{Context, Result, bail};
use forensic_locale::tr;
use std::{
    env,
    os::windows::process::CommandExt,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

pub fn command(name: &str) -> Result<Command> {
    let mut dir = env::current_exe()?;
    dir.pop();
    if dir.ends_with("deps") {
        dir.pop();
    } else if dir.ends_with("out")
        && dir
            .ancestors()
            .nth(2)
            .is_some_and(|p| p.ends_with("build/view-logic") || p.ends_with("build/desktop-shell"))
    {
        dir = dir.ancestors().nth(4).unwrap().to_owned();
    }
    let exe = dir.join(name);
    if !exe.is_file() {
        bail!(forensic_locale::ui_format!(
            "필요한 분석 프로그램을 찾을 수 없습니다. {name}",
            "Required analysis tool missing. {name}"
        ))
    }
    let mut c = Command::new(exe);
    c.creation_flags(0x08000000)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    Ok(c)
}

pub struct Guard(pub Child);
impl Guard {
    pub fn finish(&mut self, cancel: &Cancel, timeout: Duration) -> Result<()> {
        let start = Instant::now();
        loop {
            cancel.check()?;
            if let Some(status) = self
                .0
                .try_wait()
                .context(tr("분석 상태 확인 실패", "Failed to check analysis status"))?
            {
                if !status.success() {
                    bail!(forensic_locale::ui_format!(
                        "분석 프로그램이 실패했습니다. {status}",
                        "Analysis tool failed. {status}"
                    ))
                }
                return Ok(());
            }
            if start.elapsed() >= timeout {
                bail!(tr("분석 시간 제한을 초과했습니다.", "Analysis timed out."))
            }
            thread::sleep(Duration::from_millis(25));
        }
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            let _ = self.0.kill();
        }
        let _ = self.0.wait();
    }
}
