//! Short, event-driven transitions. No work is scheduled after a transition settles.
use gpui_kit::Window;
use std::time::{Duration, Instant};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW,
};

pub fn system_allows_motion() -> bool {
    let mut enabled: i32 = 0;
    // SPI_GETCLIENTAREAANIMATION writes one Win32 BOOL and changes no user setting.
    unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            (&mut enabled as *mut i32).cast(),
            0,
        ) != 0
            && enabled != 0
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cue {
    Menu,
    Workspace,
    Detail,
    Filter,
    Feedback,
}
impl Cue {
    pub const fn millis(self) -> u64 {
        match self {
            Self::Menu => 120,
            Self::Workspace => 167,
            Self::Detail => 120,
            Self::Filter => 140,
            Self::Feedback => 100,
        }
    }
    pub fn progress(self, elapsed: Duration) -> f32 {
        let x = elapsed.as_secs_f32() * 1000. / self.millis() as f32;
        if x >= 1. {
            return 1.;
        }
        if x == 0. {
            return 0.;
        }
        let (a, b, c, d) = match self {
            Self::Workspace | Self::Detail => (0.33, 0., 0.1, 1.),
            _ => (0.1, 0.9, 0.2, 1.),
        };
        let curve = |t: f32, p: f32, q: f32| {
            3. * (1. - t) * (1. - t) * t * p + 3. * (1. - t) * t * t * q + t * t * t
        };
        let (mut lo, mut hi) = (0., 1.);
        for _ in 0..14 {
            let mid = (lo + hi) * 0.5;
            if curve(mid, a, c) < x {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        curve((lo + hi) * 0.5, b, d).clamp(0., 1.)
    }
}
#[derive(Clone, Copy, Default)]
pub struct Frame(Option<(Cue, f32)>);
impl Frame {
    pub fn value(self, cue: Cue) -> f32 {
        self.0.filter(|(k, _)| *k == cue).map_or(1., |(_, v)| v)
    }
    pub fn active(self) -> bool {
        self.0.is_some()
    }
}
#[derive(Default)]
pub struct Motion(Option<(Cue, Instant)>);
impl Motion {
    pub fn start(&mut self, cue: Cue, reduced: bool) {
        self.0 = (!reduced).then(|| (cue, Instant::now()));
    }
    pub fn finish(&mut self) {
        self.0 = None;
    }
    pub fn sample(&mut self, now: Instant, reduced: bool) -> Frame {
        if let Some((cue, at)) = self.0
            && !reduced
        {
            let x = cue.progress(now.saturating_duration_since(at));
            if x < 1. {
                return Frame(Some((cue, x)));
            }
        }
        self.finish();
        Frame::default()
    }
    pub fn frame(&mut self, w: &mut Window, reduced: bool) -> Frame {
        let f = self.sample(Instant::now(), reduced);
        if f.active() {
            w.request_animation_frame();
        }
        f
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finite_monotone_curves() {
        for cue in [
            Cue::Menu,
            Cue::Workspace,
            Cue::Detail,
            Cue::Filter,
            Cue::Feedback,
        ] {
            let mut prev = 0.;
            for ms in 0..=cue.millis() {
                let x = cue.progress(Duration::from_millis(ms));
                assert!(x >= prev && x <= 1.);
                prev = x;
            }
            assert_eq!(prev, 1.);
        }
    }
    #[test]
    fn interrupt_reduce_and_stop() {
        let mut m = Motion::default();
        let t = Instant::now();
        m.0 = Some((Cue::Detail, t));
        assert!(m.sample(t + Duration::from_millis(50), false).active());
        assert!(!m.sample(t + Duration::from_millis(120), false).active());
        m.start(Cue::Menu, false);
        m.start(Cue::Workspace, false);
        assert_eq!(m.sample(Instant::now(), false).value(Cue::Menu), 1.);
        assert!(!m.sample(Instant::now(), true).active());
        assert!(!m.sample(Instant::now(), false).active());
        m.start(Cue::Feedback, true);
        assert!(!m.sample(Instant::now(), false).active());
    }
}
