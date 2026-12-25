// Copyright (c) Aether Platform. Licensed under the MIT License.

using System;
using System.Collections.Generic;
using CustomWidget.Dashboard.Models;

namespace CustomWidget.Dashboard.Services.Interfaces;

public enum AlertSeverity
{
    Info = 0,
    Warning = 1,
    Critical = 2,
}

public sealed record TelemetryAlertEvent(
    string Metric,
    AlertSeverity Severity,
    double CurrentValue,
    double Threshold,
    string Message,
    DateTime Timestamp);

/// <summary>
/// Interface-isolated live hardware telemetry alert evaluator with hysteresis cooldown (FR-086).
/// </summary>
public interface ITelemetryAlertService
{
    double CpuWarningPct { get; set; }
    double CpuCriticalPct { get; set; }
    double GpuWarningPct { get; set; }
    double GpuCriticalPct { get; set; }
    double MemoryWarningPct { get; set; }
    double MemoryCriticalPct { get; set; }
    TimeSpan Cooldown { get; set; }

    IReadOnlyList<TelemetryAlertEvent> ActiveAlerts { get; }
    event Action<TelemetryAlertEvent>? OnAlertRaised;

    IReadOnlyList<TelemetryAlertEvent> EvaluateSample(TelemetrySample sample, DateTime? nowUtc = null);
    void ClearAlerts();
}
