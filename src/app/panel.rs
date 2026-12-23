//! 面板开合状态机。时间都由调用方传入，方便测试。

use std::time::{Duration, Instant};

pub const SLIDE: Duration = Duration::from_millis(150);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Closed,
    Open,
    /// 正在滑出，窗口还在。
    Closing,
}

/// 状态变化后，调用方要做的事。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    None,
    OpenWindow,
    /// 过 [`SLIDE`] 之后调用 [`PanelState::finish_closing`]。
    StartClosing,
    CancelClosing,
}

pub struct PanelState {
    phase: Phase,
    slide: Slide,
}

impl PanelState {
    pub fn new() -> Self {
        Self {
            phase: Phase::Closed,
            slide: Slide::at_rest(0.),
        }
    }

    pub fn toggle(&mut self, now: Instant) -> Effect {
        match self.phase {
            Phase::Closed => {
                self.phase = Phase::Open;
                // 建窗口要时间，等第一帧出来再开始滑，见 `window_shown`。
                self.slide = Slide::at_rest(0.);
                Effect::OpenWindow
            }
            Phase::Open => self.dismiss(now),
            Phase::Closing => {
                self.phase = Phase::Open;
                self.slide.aim(1., now);
                Effect::CancelClosing
            }
        }
    }

    /// 失焦、`Esc`、点面板外。
    pub fn dismiss(&mut self, now: Instant) -> Effect {
        if self.phase != Phase::Open {
            return Effect::None;
        }
        self.phase = Phase::Closing;
        self.slide.aim(0., now);
        Effect::StartClosing
    }

    pub fn window_shown(&mut self, now: Instant) {
        if self.phase == Phase::Open {
            self.slide.aim(1., now);
        }
    }

    pub fn finish_closing(&mut self) {
        if self.phase == Phase::Closing {
            self.phase = Phase::Closed;
        }
    }

    pub fn is_closed(&self) -> bool {
        self.phase == Phase::Closed
    }

    /// 面板露出来的比例，0 是完全收起，1 是完全展开。
    pub fn visible_fraction(&self, now: Instant) -> f32 {
        self.slide.position(now)
    }

    pub fn is_sliding(&self, now: Instant) -> bool {
        self.slide.is_moving(now)
    }
}

struct Slide {
    from: f32,
    to: f32,
    started: Option<Instant>,
}

impl Slide {
    fn at_rest(position: f32) -> Self {
        Self {
            from: position,
            to: position,
            started: None,
        }
    }

    /// 从当前位置滑向 `to`，半路折返时不会跳。
    fn aim(&mut self, to: f32, now: Instant) {
        self.from = self.position(now);
        self.to = to;
        self.started = Some(now);
    }

    fn progress(&self, now: Instant) -> f32 {
        self.started.map_or(1., |started| {
            let elapsed = now.saturating_duration_since(started);
            (elapsed.as_secs_f32() / SLIDE.as_secs_f32()).min(1.)
        })
    }

    fn position(&self, now: Instant) -> f32 {
        let eased = 1. - (1. - self.progress(now)).powi(3);
        self.from + (self.to - self.from) * eased
    }

    fn is_moving(&self, now: Instant) -> bool {
        self.progress(now) < 1.
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open_panel(now: Instant) -> PanelState {
        let mut panel = PanelState::new();
        assert_eq!(panel.toggle(now), Effect::OpenWindow);
        panel.window_shown(now);
        panel
    }

    #[test]
    fn stays_hidden_until_the_window_is_shown() {
        let start = Instant::now();
        let mut panel = PanelState::new();
        panel.toggle(start);
        assert_eq!(panel.visible_fraction(start + SLIDE), 0.);

        let shown = start + SLIDE;
        panel.window_shown(shown);
        assert!(panel.is_sliding(shown));
        assert_eq!(panel.visible_fraction(shown + SLIDE), 1.);
        assert!(!panel.is_sliding(shown + SLIDE));
    }

    #[test]
    fn toggle_closes_an_open_panel() {
        let start = Instant::now();
        let mut panel = open_panel(start);
        let later = start + SLIDE;
        assert_eq!(panel.toggle(later), Effect::StartClosing);
        assert!(!panel.is_closed());
        assert_eq!(panel.visible_fraction(later + SLIDE), 0.);
        panel.finish_closing();
        assert!(panel.is_closed());
    }

    #[test]
    fn toggle_while_closing_reverses_from_the_current_position() {
        let start = Instant::now();
        let mut panel = open_panel(start);
        let closing = start + SLIDE;
        panel.dismiss(closing);
        let halfway = closing + SLIDE / 2;
        let before = panel.visible_fraction(halfway);
        assert!(before > 0. && before < 1.);

        assert_eq!(panel.toggle(halfway), Effect::CancelClosing);
        assert_eq!(panel.visible_fraction(halfway), before);
        assert_eq!(panel.visible_fraction(halfway + SLIDE), 1.);
        // 已经取消的收起计时器就算晚到，也不能把面板关掉。
        panel.finish_closing();
        assert!(!panel.is_closed());
    }

    #[test]
    fn dismiss_only_acts_on_an_open_panel() {
        let now = Instant::now();
        let mut panel = PanelState::new();
        assert_eq!(panel.dismiss(now), Effect::None);

        let mut panel = open_panel(now);
        assert_eq!(panel.dismiss(now), Effect::StartClosing);
        assert_eq!(panel.dismiss(now), Effect::None);
    }
}
