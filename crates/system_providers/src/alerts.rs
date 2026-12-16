//! Real-time Telemetry Threshold & Alert Evaluator (FR-011).
//!
//! Evaluates `TelemetrySnapshot` samples against configurable `Warning` and
//! `Critical` threshold rules without allocating per-widget OS queries.

use crate::shared_cache::TelemetrySnapshot;
use serde::{Deserialize, Serialize};

/// Hardware metric targeted by an alert rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AlertMetric {
    CpuUsagePct,
    GpuUsagePct,
    MemoryUsedMb,
    NetRecvBytesPerSec,
}

/// Severity level triggered by a threshold breach.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum AlertSeverity {
    Warning,
    Critical,
}

/// Rule defining warning and critical thresholds for a telemetry metric.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TelemetryAlertRule {
    pub metric: AlertMetric,
    pub warning_threshold: f64,
    pub critical_threshold: f64,
}

/// Alert emitted when a telemetry sample crosses a rule threshold.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TelemetryAlert {
    pub metric: AlertMetric,
    pub severity: AlertSeverity,
    pub observed_value: f64,
    pub threshold: f64,
}

/// Evaluates `TelemetrySnapshot`s against registered `TelemetryAlertRule`s.
#[derive(Debug, Default, Clone)]
pub struct TelemetryAlertEvaluator {
    rules: Vec<TelemetryAlertRule>,
}

impl TelemetryAlertEvaluator {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a threshold alert rule.
    pub fn add_rule(&mut self, rule: TelemetryAlertRule) {
        self.rules.push(rule);
    }

    /// Returns registered rules.
    pub fn rules(&self) -> &[TelemetryAlertRule] {
        &self.rules
    }

    /// Evaluates `snapshot` against all rules and returns triggered alerts.
    pub fn evaluate(&self, snapshot: &TelemetrySnapshot) -> Vec<TelemetryAlert> {
        let mut alerts = Vec::new();
        for rule in &self.rules {
            let value = match rule.metric {
                AlertMetric::CpuUsagePct => snapshot.cpu_usage_pct as f64,
                AlertMetric::GpuUsagePct => snapshot.gpu_usage_pct as f64,
                AlertMetric::MemoryUsedMb => snapshot.memory_used_mb as f64,
                AlertMetric::NetRecvBytesPerSec => snapshot.net_recv_bytes_per_sec as f64,
            };

            if value >= rule.critical_threshold {
                alerts.push(TelemetryAlert {
                    metric: rule.metric,
                    severity: AlertSeverity::Critical,
                    observed_value: value,
                    threshold: rule.critical_threshold,
                });
            } else if value >= rule.warning_threshold {
                alerts.push(TelemetryAlert {
                    metric: rule.metric,
                    severity: AlertSeverity::Warning,
                    observed_value: value,
                    threshold: rule.warning_threshold,
                });
            }
        }
        alerts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fr011_telemetry_alert_evaluator_triggers_warning_and_critical() {
        let mut evaluator = TelemetryAlertEvaluator::new();
        evaluator.add_rule(TelemetryAlertRule {
            metric: AlertMetric::CpuUsagePct,
            warning_threshold: 75.0,
            critical_threshold: 90.0,
        });
        evaluator.add_rule(TelemetryAlertRule {
            metric: AlertMetric::MemoryUsedMb,
            warning_threshold: 12_000.0,
            critical_threshold: 15_000.0,
        });
        evaluator.add_rule(TelemetryAlertRule {
            metric: AlertMetric::GpuUsagePct,
            warning_threshold: 80.0,
            critical_threshold: 95.0,
        });

        let mut snap = TelemetrySnapshot::default();
        snap.cpu_usage_pct = 94.5;
        snap.memory_used_mb = 13_250.0;
        snap.gpu_usage_pct = 40.0;

        let alerts = evaluator.evaluate(&snap);
        assert_eq!(alerts.len(), 2);

        assert_eq!(alerts[0].metric, AlertMetric::CpuUsagePct);
        assert_eq!(alerts[0].severity, AlertSeverity::Critical);
        assert_eq!(alerts[0].threshold, 90.0);

        assert_eq!(alerts[1].metric, AlertMetric::MemoryUsedMb);
        assert_eq!(alerts[1].severity, AlertSeverity::Warning);
        assert_eq!(alerts[1].threshold, 12_000.0);
    }
}
