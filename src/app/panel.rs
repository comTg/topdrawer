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
    drag: Option<Drag>,
}

/// 正从面板往外拖东西。
#[derive(Clone, Copy, Default)]
struct Drag {
    /// 指针出过面板，或者面板失了焦，松手后就该收起。
    close_after: bool,
}

impl PanelState {
    pub fn new() -> Self {
        Self {
            phase: Phase::Closed,
            slide: Slide::at_rest(0.),
            drag: None,
        }
    }

    pub fn toggle(&mut self, now: Instant) -> Effect {
        match self.phase {
            Phase::Open => self.dismiss(now),
            Phase::Closed | Phase::Closing => self.open(now),
        }
    }

    pub fn open(&mut self, now: Instant) -> Effect {
        match self.phase {
            Phase::Closed => {
                self.phase = Phase::Open;
                // 建窗口要时间，等第一帧出来再开始滑，见 `window_shown`。
                self.slide = Slide::at_rest(0.);
                Effect::OpenWindow
            }
            Phase::Open => Effect::None,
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

    /// 面板失焦：平时直接收起，拖拽中先记着。
    pub fn blur(&mut self, now: Instant) -> Effect {
        match &mut self.drag {
            Some(drag) => {
                drag.close_after = true;
                Effect::None
            }
            None => self.dismiss(now),
        }
    }

    pub fn drag_started(&mut self) {
        self.drag = Some(Drag::default());
    }

    pub fn drag_left_panel(&mut self) {
        if let Some(drag) = &mut self.drag {
            drag.close_after = true;
        }
    }

    /// 拖出去又拖回来，在面板里松手，等于没拖。
    pub fn drag_returned(&mut self) {
        if let Some(drag) = &mut self.drag {
            drag.close_after = false;
        }
    }

    pub fn drag_ended(&mut self, now: Instant) -> Effect {
        match self.drag.take() {
            Some(Drag { close_after: true }) => self.dismiss(now),
            _ => Effect::None,
        }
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

    /// 完全展开，而且停稳了。
    pub fn is_settled(&self, now: Instant) -> bool {
        // 不看现在的位置：半路折返的话，浮点数加出来不一定正好是 1。
        self.slide.to == 1. && !self.is_sliding(now)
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
    fn settles_only_when_fully_open_and_still() {
        let start = Instant::now();
        let mut panel = PanelState::new();
        panel.toggle(start);
        assert!(!panel.is_settled(start), "窗口还没出来");
        panel.window_shown(start);
        assert!(!panel.is_settled(start));
        let open = start + SLIDE;
        assert!(panel.is_settled(open));

        panel.dismiss(open);
        assert!(!panel.is_settled(open));
        assert!(!panel.is_settled(open + SLIDE), "已经收起");

        // 在各种位置折返，最后都要算停稳。
        for step in 1..50 {
            let mut panel = open_panel(start);
            panel.dismiss(open);
            let turned = open + SLIDE * step / 50;
            panel.open(turned);
            assert!(!panel.is_settled(turned));
            assert!(panel.is_settled(turned + SLIDE), "{step}");
        }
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
    fn open_never_closes() {
        let start = Instant::now();
        let mut panel = PanelState::new();
        assert_eq!(panel.open(start), Effect::OpenWindow);
        assert_eq!(panel.open(start), Effect::None);
        panel.window_shown(start);
        panel.dismiss(start + SLIDE);
        assert_eq!(panel.open(start + SLIDE), Effect::CancelClosing);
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

    #[test]
    fn dragging_out_keeps_the_panel_until_release() {
        let now = Instant::now();
        let mut panel = open_panel(now);
        panel.drag_started();
        panel.drag_left_panel();
        assert_eq!(panel.blur(now), Effect::None);
        assert_eq!(panel.drag_ended(now), Effect::StartClosing);
    }

    #[test]
    fn dragging_within_the_panel_does_not_close_it() {
        let now = Instant::now();
        let mut panel = open_panel(now);
        panel.drag_started();
        panel.drag_left_panel();
        panel.drag_returned();
        assert_eq!(panel.drag_ended(now), Effect::None);
        // 拖完以后，失焦照常收起。
        assert_eq!(panel.blur(now), Effect::StartClosing);
    }
}
