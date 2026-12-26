// Copyright (c) Aether Platform. Licensed under the MIT License.

using System.Collections.Generic;
using System.Threading;
using System.Threading.Tasks;
using CustomWidget.Dashboard.Models;

namespace CustomWidget.Dashboard.Services.Interfaces;

/// <summary>
/// Service abstraction for IPC communication with the Aether Core Engine.
/// Includes lock-free request telemetry and typed command wrappers.
/// </summary>
public interface IAetherIpcService
{
    bool IsConnected { get; }
    string LastEngineVersion { get; }

    // FR-044: Atomic IPC request telemetry (default implementations preserve test stub compatibility)
    long TotalRequests => 0;
    long FailedRequests => 0;
    double AverageLatencyMs => 0.0;
    string LastErrorMessage => "";

    Task<EngineStatus?> GetStatusAsync(CancellationToken ct = default);
    Task<bool> PingAsync(CancellationToken ct = default);
    Task<string> SendRawCommandAsync(string commandJson, CancellationToken ct = default);

    Task<string> LoadWidgetAsync(string manifestPath, CancellationToken ct = default);
    Task<string> UnloadWidgetAsync(string widgetId, CancellationToken ct = default);
    Task<string> SetThemeModeAsync(string mode, CancellationToken ct = default);
    Task<string> ReloadAllAsync(CancellationToken ct = default);
    Task<string> ToggleDesktopWidgetAsync(CancellationToken ct = default);

    Task<string> SetWidgetPositionAsync(string widgetId, int x, int y, CancellationToken ct = default);
    Task<string> SetWidgetLockAsync(string widgetId, bool locked, CancellationToken ct = default);
    Task<string> ToggleWidgetLockAsync(string widgetId, CancellationToken ct = default);

    Task<List<WidgetInfo>> DiscoverWidgetsAsync(List<string>? searchPaths = null, CancellationToken ct = default);
    Task<string> SearchMarketplaceAsync(string query, string? category = null, CancellationToken ct = default);

    Task<string> CreateSnapshotAsync(string name, CancellationToken ct = default);
    Task<string> ListSnapshotsAsync(CancellationToken ct = default);
    Task<string> RestoreSnapshotAsync(string snapshotId, CancellationToken ct = default);
    Task<string> DeleteSnapshotAsync(string snapshotId, CancellationToken ct = default);
    Task<string> ExportSnapshotAsync(string snapshotId, string path, CancellationToken ct = default);
    Task<string> ImportSnapshotAsync(string path, CancellationToken ct = default);

    Task<string> GetSecurityAuditLogsAsync(CancellationToken ct = default);
    Task<string> GetDiagnosticsAsync(CancellationToken ct = default);
    Task<string> GetSubsystemHealthAsync(CancellationToken ct = default);
    Task<string> GetCrashHistoryAsync(string? widgetId = null, CancellationToken ct = default);
    Task<string> GetLaunchModeAsync(CancellationToken ct = default);
    Task<string> ExitSafeModeAsync(CancellationToken ct = default);
    Task<string> GetQuarantineListAsync(CancellationToken ct = default);
    Task<string> ReleaseQuarantineAsync(string widgetId, CancellationToken ct = default);

    Task<string> ListWidgetsAsync(CancellationToken ct = default);
    Task<string> UpdateWidgetDisplayOptionsAsync(string widgetId, double? opacity = null, double? scale = null, bool? locked = null, bool? enabled = null, CancellationToken ct = default);
    Task<string> QuickSwapWidgetAsync(string fromId, string toId, string mode = "position", CancellationToken ct = default);
    Task<string> EnableWidgetAsync(string widgetId, CancellationToken ct = default);
    Task<string> DisableWidgetAsync(string widgetId, CancellationToken ct = default);
    Task<string> SetWidgetOpacityAsync(string widgetId, double opacity, CancellationToken ct = default);
    Task<string> ResetWidgetConfigAsync(string widgetId, CancellationToken ct = default);

    // FR-054, FR-055, FR-058, FR-062, FR-063 typed helpers (default implementations delegate to SendRawCommandAsync)
    Task<string> VerifyAuditChainAsync(CancellationToken ct = default)
        => SendRawCommandAsync("\"VerifyAuditChain\"", ct);

    Task<string> GetActiveProfileAsync(CancellationToken ct = default)
        => SendRawCommandAsync("\"GetActiveProfile\"", ct);

    Task<string> SetDesktopProfileAsync(string profileId, CancellationToken ct = default)
        => SendRawCommandAsync(System.Text.Json.JsonSerializer.Serialize(new { SetDesktopProfile = new { profile_id = profileId } }), ct);

    Task<string> ValidateWidgetManifestAsync(string manifestPath, CancellationToken ct = default)
        => SendRawCommandAsync(System.Text.Json.JsonSerializer.Serialize(new { ValidateWidgetManifest = new { manifest_path = manifestPath } }), ct);

    Task<string> LintWidgetDirectoryAsync(string dirPath, CancellationToken ct = default)
        => SendRawCommandAsync(System.Text.Json.JsonSerializer.Serialize(new { LintWidgetDirectory = new { dir_path = dirPath } }), ct);

    Task<string> InspectWidgetAsync(string widgetId, CancellationToken ct = default)
        => SendRawCommandAsync(System.Text.Json.JsonSerializer.Serialize(new { InspectWidget = new { widget_id = widgetId } }), ct);

    Task<string> HotReloadWidgetAsync(string widgetId, CancellationToken ct = default)
        => SendRawCommandAsync(System.Text.Json.JsonSerializer.Serialize(new { HotReloadWidget = new { widget_id = widgetId } }), ct);

    Task<string> EvaluateTelemetryAlertsAsync(double cpuWarn = 80.0, double cpuCrit = 95.0, double memWarnMb = 12000.0, double memCritMb = 15000.0, CancellationToken ct = default)
        => SendRawCommandAsync(System.Text.Json.JsonSerializer.Serialize(new { EvaluateTelemetryAlerts = new { cpu_warn = cpuWarn, cpu_crit = cpuCrit, mem_warn_mb = memWarnMb, mem_crit_mb = memCritMb } }), ct);

    Task<string> CheckNetworkFirewallAsync(string widgetId, string domain, uint maxRequestsPerMin = 60, CancellationToken ct = default)
        => SendRawCommandAsync(System.Text.Json.JsonSerializer.Serialize(new { CheckNetworkFirewall = new { widget_id = widgetId, domain, max_requests_per_min = maxRequestsPerMin } }), ct);

    // FR-089, FR-095, FR-096: Watchdog, Event Recorder & Observability typed helpers
    Task<string> GetWatchdogStatusAsync(CancellationToken ct = default)
        => SendRawCommandAsync("\"GetWatchdogStatus\"", ct);

    Task<string> StartRecordingAsync(CancellationToken ct = default)
        => SendRawCommandAsync("\"StartRecording\"", ct);

    Task<string> StopRecordingAsync(CancellationToken ct = default)
        => SendRawCommandAsync("\"StopRecording\"", ct);

    Task<string> GetRecordingAsync(CancellationToken ct = default)
        => SendRawCommandAsync("\"GetRecording\"", ct);

    Task<string> ReplayRecordingAsync(ulong fromSeq = 0, CancellationToken ct = default)
        => SendRawCommandAsync(System.Text.Json.JsonSerializer.Serialize(new { ReplayRecording = new { from_seq = fromSeq } }), ct);

    Task<string> GetPrometheusMetricsAsync(CancellationToken ct = default)
        => SendRawCommandAsync("\"GetPrometheusMetrics\"", ct);

    Task<string> GetObservabilityStatusAsync(CancellationToken ct = default)
        => SendRawCommandAsync("\"GetObservabilityStatus\"", ct);

    Task<string> GetSchedulerStatusAsync(CancellationToken ct = default)
        => SendRawCommandAsync("\"GetSchedulerStatus\"", ct);
}
