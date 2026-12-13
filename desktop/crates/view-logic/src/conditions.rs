use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveTime, Timelike, Utc};
use forensic_locale::tr;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Boundary {
    pub day: String,
    pub time: String,
}

#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct Conditions {
    pub bounds: [Boundary; 2],
    pub offset_minutes: i32,
    pub file: Option<u128>,
    pub parent: Option<u128>,
    pub path: String,
    pub mail_field: usize,
    pub sender: String,
    pub recipient: String,
    pub subject: String,
    pub attachment: Option<bool>,
    pub clues: u8,
}

pub fn mail_fields() -> [(&'static str, &'static str); 10] {
    [
        ("Any", tr("전체", "All")),
        ("Subject", tr("제목", "Subject")),
        ("From", tr("보낸 사람", "From")),
        ("To", tr("받는 사람", "To")),
        ("Cc", tr("참조", "Cc")),
        ("Bcc", tr("숨은참조", "Bcc")),
        ("Body", tr("본문", "Body")),
        ("AttachmentName", tr("첨부 이름", "Attachment")),
        ("MessageId", "Message-ID"),
        ("SourcePath", tr("원본 경로", "Source path")),
    ]
}

pub fn reference_number(text: &str) -> Result<Option<u128>> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let (digits, base) = text
        .strip_prefix("0x")
        .or_else(|| text.strip_prefix("0X"))
        .map_or((text, 10), |s| (s, 16));
    ensure!(
        !digits.starts_with('+'),
        tr(
            "참조 번호에 부호를 쓸 수 없습니다.",
            "Reference numbers cannot have a sign."
        )
    );
    Ok(Some(u128::from_str_radix(digits, base).context(tr(
        "참조 번호는 10진수 또는 0x로 시작하는 16진수로 입력하세요.",
        "Enter a decimal reference or hex starting with 0x.",
    ))?))
}

pub fn parse_offset(s: &str) -> Result<i32> {
    let s = s.trim();
    if matches!(s, "" | "Z" | "UTC" | "0") {
        return Ok(0);
    }
    let sign = if s.starts_with('-') { -1 } else { 1 };
    let rest = s.trim_start_matches(['-', '+']);
    let (h, m) = rest.split_once(':').unwrap_or((rest, "00"));
    let err = tr(
        "시간대를 +09:00 또는 -05:00 형식으로 입력하세요.",
        "Use an offset such as +09:00 or -05:00.",
    );
    ensure!(
        rest.len() + 1 == s.len()
            && (1..=2).contains(&h.len())
            && m.len() == 2
            && h.bytes().chain(m.bytes()).all(|b| b.is_ascii_digit()),
        err
    );
    let (h, m) = (h.parse::<i32>()?, m.parse::<i32>()?);
    ensure!(
        m < 60 && h * 60 + m <= 840,
        tr(
            "UTC와의 시차는 14시간 이내로 입력하세요.",
            "Use a UTC offset within 14 hours."
        )
    );
    Ok(sign * (h * 60 + m))
}

pub fn offset_text(minutes: i32) -> String {
    format!(
        "{}{:02}:{:02}",
        if minutes < 0 { "-" } else { "+" },
        minutes.abs() / 60,
        minutes.abs() % 60
    )
}

impl Boundary {
    fn parse(&self, offset: i32, upper: bool) -> Result<Option<DateTime<Utc>>> {
        let time = self.time.trim();
        let day = self.day.trim();
        if day.is_empty() {
            ensure!(
                time.is_empty(),
                tr(
                    "시각에 해당하는 날짜도 선택하세요.",
                    "Select a date for the time."
                )
            );
            return Ok(None);
        }
        let day = NaiveDate::parse_from_str(day, "%Y-%m-%d")
            .context(tr("유효한 날짜를 선택하세요.", "Select a valid date."))?;
        let (clock, precision) = if time.is_empty() {
            (NaiveTime::MIN, Duration::days(1))
        } else {
            let err = tr(
                "시각은 14:30 또는 14:30:00.125 형식으로 입력하세요.",
                "Use 14:30 or 14:30:00.125.",
            );
            let (core, fraction) = time.split_once('.').unwrap_or((time, ""));
            ensure!(
                matches!(core.len(), 5 | 8)
                    && (time == core
                        || core.len() == 8
                            && (1..=7).contains(&fraction.len())
                            && fraction.bytes().all(|b| b.is_ascii_digit())),
                err
            );
            let clock = NaiveTime::parse_from_str(
                time,
                if core.len() == 5 {
                    "%H:%M"
                } else {
                    "%H:%M:%S%.f"
                },
            )
            .context(err)?;
            ensure!(clock.nanosecond() < 1_000_000_000, err);
            let precision = if core.len() == 5 {
                Duration::minutes(1)
            } else {
                Duration::nanoseconds(10_i64.pow(9 - fraction.len() as u32))
            };
            (clock, precision)
        };
        let utc = day.and_time(clock).and_utc() - Duration::minutes(offset.into())
            + if upper { precision } else { Duration::zero() };
        ensure!(
            (1..=9999).contains(&utc.year()),
            tr(
                "지원하는 날짜 범위를 벗어났습니다.",
                "Date outside the supported range."
            )
        );
        Ok(Some(utc))
    }
}

impl Conditions {
    pub fn range(&self) -> Result<[Option<DateTime<Utc>>; 2]> {
        ensure!(
            (-840..=840).contains(&self.offset_minutes),
            tr("시간대 범위를 확인하세요.", "Check the time zone range.")
        );
        let [from, to] = &self.bounds;
        let a = from.parse(self.offset_minutes, false)?;
        let b = to.parse(self.offset_minutes, true)?;
        if let (Some(start), Some(stop)) = (a, b) {
            ensure!(
                start < stop,
                tr("종료 시각이 시작 시각보다 빠릅니다.", "End precedes start.")
            );
        }
        Ok([a, b])
    }
    pub fn filetimes(&self) -> Result<[Option<i64>; 2]> {
        let values = self.range()?.map(|d| {
            d.map(|v| {
                (v.timestamp() + 11_644_473_600) * 10_000_000
                    + i64::from(v.timestamp_subsec_nanos() / 100)
            })
        });
        ensure!(
            values.iter().flatten().all(|v| *v >= 0),
            tr(
                "NTFS 시각은 1601년 이후로 지정하세요.",
                "NTFS dates start in 1601."
            )
        );
        Ok(values)
    }
    pub fn active(&self) -> bool {
        self.bounds.iter().any(|b| !b.day.is_empty())
            || self.file.is_some()
            || self.parent.is_some()
            || !self.path.is_empty()
            || self.mail_field != 0
            || !self.sender.is_empty()
            || !self.recipient.is_empty()
            || !self.subject.is_empty()
            || self.attachment.is_some()
            || self.clues != 0
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn upper_bound_includes_exactly_the_entered_precision() -> Result<()> {
        let mut c = Conditions {
            offset_minutes: parse_offset("+09:00")?,
            ..Default::default()
        };
        for (time, ticks) in [
            ("", 864_000_000_000),
            ("09:00", 600_000_000),
            ("09:00:00", 10_000_000),
            ("09:00:00.125", 10_000),
            ("09:00:00.1250001", 1),
        ] {
            let b = Boundary {
                day: "2026-01-15".into(),
                time: time.into(),
            };
            c.bounds = [b.clone(), b];
            let [a, z] = c.filetimes()?;
            assert_eq!(z.unwrap() - a.unwrap(), ticks);
            if time.starts_with("09") {
                assert_eq!(c.range()?[0].unwrap().hour(), 0);
            }
        }
        c.bounds[0].time = "09:01".into();
        assert!(c.range().is_err());
        c.bounds[0] = Boundary::default();
        assert!(c.range()?[0].is_none());
        c.bounds[1].day.clear();
        assert!(c.range().is_err());
        assert!(parse_offset("+14:01").is_err());
        assert_eq!(parse_offset("-00:30")?, -30);
        assert_eq!(
            reference_number("0x1ffffffffffffffff")?,
            Some(0x1ffffffffffffffff)
        );
        assert!(reference_number("12 ' OR 1").is_err());
        Ok(())
    }
}
