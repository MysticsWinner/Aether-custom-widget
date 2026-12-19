//! Focus Clock & Pomodoro Widget (`aether.plugin.focus_clock`).
//!
//! Renders real system wall-clock time alongside an interactive Pomodoro work/break
//! timer with hit-tested controls and glassmorphic Direct2D draw command batches.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};
use theme_engine::MaterialSpec;
use tracing::{debug, info};
use widget_sdk::{
    BatchRenderCanvas, Color, ContrastGuard, HitTarget, HitTestTree, PerformanceBudget, RectF,
    RenderCanvas, RenderEffect, TickContext, WidgetLifecycle, WidgetState,
};

/// Active phase of the Pomodoro focus timer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PomodoroPhase {
    Idle,
    Focus,
    ShortBreak,
    LongBreak,
}

/// Interactive wall-clock and Pomodoro focus timer widget.
pub struct FocusClockWidget {
    state: WidgetState,
    phase: PomodoroPhase,
    focus_duration_secs: u64,
    short_break_secs: u64,
    remaining_secs: u64,
    running: bool,
    completed_sessions: u32,
    material: MaterialSpec,
    budget: PerformanceBudget,
    hit_tree: HitTestTree,
    tick_count: u64,
}

impl FocusClockWidget {
    pub fn new() -> Self {
        let mut hit_tree = HitTestTree::new();
        hit_tree.register_target(HitTarget::new(
            "btn_start_pause",
            RectF::new(16.0, 132.0, 120.0, 32.0),
        ));
        hit_tree.register_target(HitTarget::new(
            "btn_reset",
            RectF::new(148.0, 132.0, 120.0, 32.0),
        ));

        Self {
            state: WidgetState::Unloaded,
            phase: PomodoroPhase::Idle,
            focus_duration_secs: 25 * 60,
            short_break_secs: 5 * 60,
            remaining_secs: 25 * 60,
            running: false,
            completed_sessions: 0,
            material: MaterialSpec::default(),
            budget: PerformanceBudget::default(),
            hit_tree,
            tick_count: 0,
        }
    }

    pub fn material(&self) -> &MaterialSpec {
        &self.material
    }

    pub fn budget(&self) -> &PerformanceBudget {
        &self.budget
    }

    pub fn phase(&self) -> PomodoroPhase {
        self.phase
    }

    pub fn remaining_secs(&self) -> u64 {
        self.remaining_secs
    }

    pub fn is_running(&self) -> bool {
        self.running
    }

    pub fn completed_sessions(&self) -> u32 {
        self.completed_sessions
    }

    pub fn hit_test(&self, x: f32, y: f32) -> Option<&str> {
        self.hit_tree.hit_test(x, y).map(|t| t.element_id.as_str())
    }

    /// Starts (or resumes) a focus session.
    pub fn start_focus(&mut self) {
        if self.phase == PomodoroPhase::Idle {
            self.phase = PomodoroPhase::Focus;
            self.remaining_secs = self.focus_duration_secs;
        }
        self.running = true;
    }

    /// Pauses the active countdown without losing remaining seconds.
    pub fn pause(&mut self) {
        self.running = false;
    }

    /// Resets the timer back to `Idle`.
    pub fn reset(&mut self) {
        self.running = false;
        self.phase = PomodoroPhase::Idle;
        self.remaining_secs = self.focus_duration_secs;
    }

    /// Advances the countdown by `secs` seconds and handles phase rollover.
    pub fn advance_seconds(&mut self, secs: u64) {
        if !self.running {
            return;
        }
        if secs < self.remaining_secs {
            self.remaining_secs -= secs;
            return;
        }

        match self.phase {
            PomodoroPhase::Focus => {
                self.completed_sessions += 1;
                if self.completed_sessions % 4 == 0 {
                    self.phase = PomodoroPhase::LongBreak;
                    self.remaining_secs = self.short_break_secs * 3;
                } else {
                    self.phase = PomodoroPhase::ShortBreak;
                    self.remaining_secs = self.short_break_secs;
                }
            }
            PomodoroPhase::ShortBreak | PomodoroPhase::LongBreak => {
                self.phase = PomodoroPhase::Focus;
                self.remaining_secs = self.focus_duration_secs;
            }
            PomodoroPhase::Idle => {
                self.remaining_secs = self.focus_duration_secs;
            }
        }
    }

    /// Formats current UTC HH:MM:SS time from the OS clock.
    pub fn current_utc_hms() -> String {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let day_secs = secs % 86_400;
        let h = day_secs / 3_600;
        let m = (day_secs % 3_600) / 60;
        let s = day_secs % 60;
        format!("{h:02}:{m:02}:{s:02} UTC")
    }

    /// Generates batched Direct2D draw commands for the clock and Pomodoro bar.
    pub fn render_canvas(&self) -> BatchRenderCanvas {
        let mut canvas = BatchRenderCanvas::new();
        let bg = Color::rgba(0.08, 0.09, 0.13, 0.92);
        let accent = Color::rgba(0.22, 0.74, 0.97, 1.0);
        let fg = ContrastGuard::ensure_legible_fg(&Color::rgba(0.96, 0.97, 1.0, 1.0), &bg);

        let bounds = RectF::new(0.0, 0.0, 320.0, 180.0);
        canvas.draw_effect(RenderEffect::GaussianBlur { radius: 20.0 }, bounds);
        canvas.draw_rect(bounds, bg, 14.0);

        let clock_str = Self::current_utc_hms();
        canvas.draw_text(
            &clock_str,
            "Segoe UI Variable Display",
            26.0,
            RectF::new(16.0, 16.0, 288.0, 38.0),
            fg,
        );

        let mins = self.remaining_secs / 60;
        let secs = self.remaining_secs % 60;
        let timer_label = format!(
            "{:?}  {mins:02}:{secs:02}  (Sessions: {})",
            self.phase, self.completed_sessions
        );
        canvas.draw_text(
            &timer_label,
            "Cascadia Code",
            13.0,
            RectF::new(16.0, 64.0, 288.0, 22.0),
            accent,
        );

        let total = match self.phase {
            PomodoroPhase::ShortBreak => self.short_break_secs.max(1),
            PomodoroPhase::LongBreak => (self.short_break_secs * 3).max(1),
            _ => self.focus_duration_secs.max(1),
        };
        let frac = 1.0 - (self.remaining_secs as f32 / total as f32).clamp(0.0, 1.0);
        canvas.draw_rect(
            RectF::new(16.0, 96.0, 288.0, 8.0),
            Color::rgba(1.0, 1.0, 1.0, 0.14),
            4.0,
        );
        canvas.draw_rect(RectF::new(16.0, 96.0, 288.0 * frac, 8.0), accent, 4.0);

        canvas.draw_rect(
            RectF::new(16.0, 132.0, 120.0, 32.0),
            Color::rgba(0.22, 0.74, 0.97, 0.25),
            6.0,
        );
        canvas.draw_text(
            if self.running { "Pause" } else { "Start Focus" },
            "Segoe UI Variable",
            12.0,
            RectF::new(28.0, 138.0, 96.0, 20.0),
            fg,
        );

        canvas.draw_rect(
            RectF::new(148.0, 132.0, 120.0, 32.0),
            Color::rgba(1.0, 1.0, 1.0, 0.10),
            6.0,
        );
        canvas.draw_text(
            "Reset",
            "Segoe UI Variable",
            12.0,
            RectF::new(186.0, 138.0, 60.0, 20.0),
            fg,
        );

        canvas
    }
}

impl Default for FocusClockWidget {
    fn default() -> Self {
        Self::new()
    }
}

impl WidgetLifecycle for FocusClockWidget {
    fn on_load(&mut self) -> Result<()> {
        self.state = WidgetState::Loaded;
        info!("FocusClockWidget loaded");
        Ok(())
    }

    fn on_mount(&mut self) -> Result<()> {
        self.state = WidgetState::Mounted;
        info!("FocusClockWidget mounted");
        Ok(())
    }

    fn on_update(&mut self, ctx: &TickContext) -> Result<()> {
        self.tick_count += 1;
        let step_secs = (ctx.delta_time_ms / 1000.0).floor() as u64;
        if step_secs > 0 {
            self.advance_seconds(step_secs);
        }
        let canvas = self.render_canvas();
        debug!(
            tick = self.tick_count,
            cmds = canvas.commands().len(),
            "FocusClockWidget updated"
        );
        Ok(())
    }

    fn on_unmount(&mut self) -> Result<()> {
        self.state = WidgetState::Unmounted;
        Ok(())
    }

    fn on_unload(&mut self) -> Result<()> {
        self.state = WidgetState::Unloaded;
        Ok(())
    }

    fn state(&self) -> WidgetState {
        self.state
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_focus_clock_widget_lifecycle() {
        let mut widget = FocusClockWidget::new();
        assert_eq!(widget.state(), WidgetState::Unloaded);

        widget.on_load().unwrap();
        assert_eq!(widget.state(), WidgetState::Loaded);

        widget.on_mount().unwrap();
        assert_eq!(widget.state(), WidgetState::Mounted);

        widget
            .on_update(&TickContext {
                timestamp_ms: 1_000,
                delta_time_ms: 500.0,
                frame_index: 1,
            })
            .unwrap();

        widget.on_unmount().unwrap();
        assert_eq!(widget.state(), WidgetState::Unmounted);

        widget.on_unload().unwrap();
        assert_eq!(widget.state(), WidgetState::Unloaded);
    }

    #[test]
    fn test_focus_clock_pomodoro_phase_transitions() {
        let mut widget = FocusClockWidget::new();
        assert_eq!(widget.phase(), PomodoroPhase::Idle);

        widget.start_focus();
        assert_eq!(widget.phase(), PomodoroPhase::Focus);
        assert!(widget.is_running());

        widget.advance_seconds(25 * 60);
        assert_eq!(widget.phase(), PomodoroPhase::ShortBreak);
        assert_eq!(widget.completed_sessions(), 1);
        assert_eq!(widget.remaining_secs(), 5 * 60);
    }

    #[test]
    fn test_focus_clock_pause_and_reset() {
        let mut widget = FocusClockWidget::new();
        widget.start_focus();
        widget.advance_seconds(60);
        let before_pause = widget.remaining_secs();

        widget.pause();
        widget.advance_seconds(120);
        assert_eq!(widget.remaining_secs(), before_pause);

        widget.reset();
        assert_eq!(widget.phase(), PomodoroPhase::Idle);
        assert!(!widget.is_running());
        assert_eq!(widget.remaining_secs(), 25 * 60);
    }

    #[test]
    fn test_focus_clock_hit_testing_and_draw_commands() {
        let widget = FocusClockWidget::new();
        assert_eq!(widget.hit_test(50.0, 145.0), Some("btn_start_pause"));
        assert_eq!(widget.hit_test(180.0, 145.0), Some("btn_reset"));
        assert_eq!(widget.hit_test(5.0, 5.0), None);

        let canvas = widget.render_canvas();
        assert!(canvas.commands().len() >= 9);
    }
}
