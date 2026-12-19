//! System Pulse Telemetry Widget (`aether.plugin.system_pulse`).
//!
//! Reads once-per-tick hardware snapshots from `SharedTelemetryCache`, evaluates
//! configurable threshold alerts, and emits GPU-ready `BatchRenderCanvas` draw commands.

pub mod renderer;

use anyhow::Result;
use renderer::{render_system_pulse_card, render_system_pulse_card_with_config};
use system_providers::{
    AlertMetric, SharedTelemetryCache, TelemetryAlert, TelemetryAlertEvaluator,
    TelemetryAlertRule, TelemetrySnapshot,
};
use theme_engine::MaterialSpec;
use tracing::{debug, info};
use widget_sdk::{
    BatchRenderCanvas, PerformanceBudget, RenderCanvas, RenderConfig, Signal, TickContext,
    WidgetLifecycle, WidgetState,
};

/// Live system telemetry pulse card widget.
pub struct SystemPulseWidget {
    state: WidgetState,
    cache: SharedTelemetryCache,
    cpu_signal: Signal<f32>,
    gpu_signal: Signal<f32>,
    ram_mb_signal: Signal<f32>,
    material: MaterialSpec,
    budget: PerformanceBudget,
    config: RenderConfig,
    evaluator: TelemetryAlertEvaluator,
    last_alerts: Vec<TelemetryAlert>,
    tick_count: u64,
}

impl SystemPulseWidget {
    pub fn new(cache: SharedTelemetryCache) -> Self {
        let mut evaluator = TelemetryAlertEvaluator::new();
        evaluator.add_rule(TelemetryAlertRule {
            metric: AlertMetric::CpuUsagePct,
            warning_threshold: 80.0,
            critical_threshold: 95.0,
        });
        evaluator.add_rule(TelemetryAlertRule {
            metric: AlertMetric::GpuUsagePct,
            warning_threshold: 85.0,
            critical_threshold: 98.0,
        });

        Self {
            state: WidgetState::Unloaded,
            cache,
            cpu_signal: Signal::new("pulse.cpu_pct", 0.0),
            gpu_signal: Signal::new("pulse.gpu_pct", 0.0),
            ram_mb_signal: Signal::new("pulse.ram_mb", 0.0),
            material: MaterialSpec::default(),
            budget: PerformanceBudget::default(),
            config: RenderConfig::default(),
            evaluator,
            last_alerts: Vec::new(),
            tick_count: 0,
        }
    }

    pub fn material(&self) -> &MaterialSpec {
        &self.material
    }

    pub fn budget(&self) -> &PerformanceBudget {
        &self.budget
    }

    pub fn set_render_config(&mut self, config: RenderConfig) {
        self.config = config;
    }

    pub fn cpu_pct(&self) -> f32 {
        *self.cpu_signal.get()
    }

    pub fn active_alerts(&self) -> &[TelemetryAlert] {
        &self.last_alerts
    }

    pub fn render_snapshot(&self, snapshot: &TelemetrySnapshot, frame_idx: u64) -> BatchRenderCanvas {
        render_system_pulse_card_with_config(snapshot, &self.last_alerts, frame_idx, &self.config)
    }
}

impl WidgetLifecycle for SystemPulseWidget {
    fn on_load(&mut self) -> Result<()> {
        self.state = WidgetState::Loaded;
        info!("SystemPulseWidget loaded");
        Ok(())
    }

    fn on_mount(&mut self) -> Result<()> {
        self.state = WidgetState::Mounted;
        info!("SystemPulseWidget mounted");
        Ok(())
    }

    fn on_update(&mut self, ctx: &TickContext) -> Result<()> {
        self.tick_count += 1;
        let snap = self.cache.get_snapshot();
        self.cpu_signal.set(snap.cpu_usage_pct);
        self.gpu_signal.set(snap.gpu_usage_pct);
        self.ram_mb_signal.set(snap.memory_used_mb);
        self.last_alerts = self.evaluator.evaluate(&snap);

        let canvas = render_system_pulse_card(&snap, &self.last_alerts, ctx.frame_index);
        debug!(
            tick = self.tick_count,
            cmds = canvas.commands().len(),
            alerts = self.last_alerts.len(),
            "SystemPulseWidget updated"
        );
        Ok(())
    }

    fn on_unmount(&mut self) -> Result<()> {
        self.state = WidgetState::Unmounted;
        info!("SystemPulseWidget unmounted");
        Ok(())
    }

    fn on_unload(&mut self) -> Result<()> {
        self.state = WidgetState::Unloaded;
        info!("SystemPulseWidget unloaded");
        Ok(())
    }

    fn state(&self) -> WidgetState {
        self.state
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use system_providers::{sample_live_or_authentic_snapshot, AlertSeverity};
    use widget_sdk::RenderCanvas;

    #[test]
    fn test_system_pulse_widget_lifecycle() {
        let cache = SharedTelemetryCache::new();
        cache.update_snapshot(sample_live_or_authentic_snapshot());

        let mut widget = SystemPulseWidget::new(cache);
        assert_eq!(widget.state(), WidgetState::Unloaded);

        widget.on_load().unwrap();
        assert_eq!(widget.state(), WidgetState::Loaded);

        widget.on_mount().unwrap();
        assert_eq!(widget.state(), WidgetState::Mounted);

        widget
            .on_update(&TickContext {
                timestamp_ms: 1_000,
                delta_time_ms: 16.6,
                frame_index: 1,
            })
            .unwrap();
        assert!(widget.cpu_pct() >= 0.0);

        widget.on_unmount().unwrap();
        assert_eq!(widget.state(), WidgetState::Unmounted);

        widget.on_unload().unwrap();
        assert_eq!(widget.state(), WidgetState::Unloaded);
    }

    #[test]
    fn test_system_pulse_renderer_draw_commands() {
        let mut snap = TelemetrySnapshot::default();
        snap.cpu_usage_pct = 42.5;
        snap.gpu_usage_pct = 61.0;
        snap.memory_used_mb = 8_192.0;
        snap.memory_total_mb = 32_768.0;
        snap.net_recv_bytes_per_sec = 4096;

        let canvas = render_system_pulse_card(&snap, &[], 5);
        assert!(canvas.commands().len() >= 12);
    }

    #[test]
    fn test_system_pulse_empty_cache_safety() {
        let cache = SharedTelemetryCache::new();
        let mut widget = SystemPulseWidget::new(cache);
        widget.on_load().unwrap();
        widget.on_mount().unwrap();
        widget
            .on_update(&TickContext {
                timestamp_ms: 0,
                delta_time_ms: 16.6,
                frame_index: 0,
            })
            .unwrap();
        assert_eq!(widget.cpu_pct(), 0.0);
        assert!(widget.active_alerts().is_empty());
    }

    #[test]
    fn test_system_pulse_alert_evaluation() {
        let cache = SharedTelemetryCache::new();
        let mut snap = TelemetrySnapshot::default();
        snap.cpu_usage_pct = 97.5;
        snap.gpu_usage_pct = 88.0;
        cache.update_snapshot(snap);

        let mut widget = SystemPulseWidget::new(cache);
        widget.on_load().unwrap();
        widget.on_mount().unwrap();
        widget
            .on_update(&TickContext {
                timestamp_ms: 500,
                delta_time_ms: 16.6,
                frame_index: 2,
            })
            .unwrap();

        assert_eq!(widget.active_alerts().len(), 2);
        assert_eq!(widget.active_alerts()[0].severity, AlertSeverity::Critical);
        assert_eq!(widget.active_alerts()[1].severity, AlertSeverity::Warning);
    }
}
