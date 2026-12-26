// Copyright (c) Aether Platform. Licensed under the MIT License.

using System;
using System.Collections.Generic;
using CustomWidget.Dashboard.Models;
using CustomWidget.Dashboard.Services.Interfaces;

namespace CustomWidget.Dashboard.Services;

/// <summary>
/// Real-time telemetry alert evaluator with per-metric cooldown hysteresis to prevent alert flapping (FR-086).
/// Evaluates CPU%, GPU%, and RAM% in O(1) time per sample (&lt;0.1ms).
/// </summary>
public sealed class TelemetryAlertService : ITelemetryAlertService
{
    private const string LogSource = "TelemetryAlerts";
    private readonly object _lock = new();
    private readonly Dictionary<string, DateTime> _lastEmittedByMetric = new(StringComparer.OrdinalIgnoreCase);
    private readonly List<TelemetryAlertEvent> _activeAlerts = new();

    public double CpuWarningPct { get; set; } = 85.0;
    public double CpuCriticalPct { get; set; } = 95.0;
    public double GpuWarningPct { get; set; } = 85.0;
    public double GpuCriticalPct { get; set; } = 95.0;
    public double MemoryWarningPct { get; set; } = 85.0;
    public double MemoryCriticalPct { get; set; } = 95.0;
    public TimeSpan Cooldown { get; set; } = TimeSpan.FromSeconds(15);

    public IReadOnlyList<TelemetryAlertEvent> ActiveAlerts
    {
        get { lock (_lock) return _activeAlerts.ToList(); }
    }

    public event Action<TelemetryAlertEvent>? OnAlertRaised;

    public IReadOnlyList<TelemetryAlertEvent> EvaluateSample(TelemetrySample sample, DateTime? nowUtc = null)
    {
        if (sample is null) return Array.Empty<TelemetryAlertEvent>();
        DateTime now = nowUtc ?? DateTime.UtcNow;
        var newlyRaised = new List<TelemetryAlertEvent>();

        lock (_lock)
        {
            _activeAlerts.Clear();
            CheckMetric("CPU", sample.CpuPct, CpuWarningPct, CpuCriticalPct, "%", now, newlyRaised);
            CheckMetric("GPU", sample.GpuPct, GpuWarningPct, GpuCriticalPct, "%", now, newlyRaised);
            CheckMetric("RAM", sample.MemoryPct, MemoryWarningPct, MemoryCriticalPct, "%", now, newlyRaised);
        }

        foreach (var alert in newlyRaised)
        {
            DashboardLogger.Warn(LogSource, alert.Message);
            OnAlertRaised?.Invoke(alert);
        }

        return ActiveAlerts;
    }

    private void CheckMetric(
        string metric,
        double value,
        double warn,
        double crit,
        string unit,
        DateTime now,
        List<TelemetryAlertEvent> newlyRaised)
    {
        AlertSeverity? severity = null;
        double threshold = 0;

        if (value >= crit)
        {
            severity = AlertSeverity.Critical;
            threshold = crit;
        }
        else if (value >= warn)
        {
            severity = AlertSeverity.Warning;
            threshold = warn;
        }

        if (severity is null) return;

        var ev = new TelemetryAlertEvent(
            Metric: metric,
            Severity: severity.Value,
            CurrentValue: Math.Round(value, 1),
            Threshold: threshold,
            Message: $"{severity.Value.ToString().ToUpperInvariant()}: {metric} usage at {value:F1}{unit} (threshold {threshold:F0}{unit})",
            Timestamp: now);

        _activeAlerts.Add(ev);

        string cooldownKey = $"{metric}:{severity.Value}";
        if (!_lastEmittedByMetric.TryGetValue(cooldownKey, out var lastTime) || (now - lastTime) >= Cooldown)
        {
            _lastEmittedByMetric[cooldownKey] = now;
            newlyRaised.Add(ev);
        }
    }

    public void ClearAlerts()
    {
        lock (_lock)
        {
            _activeAlerts.Clear();
            _lastEmittedByMetric.Clear();
        }
    }
}
