// Copyright (c) Aether Platform. Licensed under the MIT License.

using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using CustomWidget.Dashboard.Models;
using CustomWidget.Dashboard.Services;
using CustomWidget.Dashboard.Services.Interfaces;
using Microsoft.UI.Dispatching;

namespace CustomWidget.Dashboard.ViewModels;

/// <summary>
/// ViewModel for the Services page — engine lifecycle control, live IPC diagnostics,
/// and UI-thread-safe subsystem health monitoring.
/// </summary>
public partial class ServicesViewModel : ObservableObject, IDisposable
{
    private const string LogSource = "ServicesViewModel";
    private readonly IProcessManagerService _processManager;
    private readonly IAetherIpcService _ipc;
    private readonly ITelemetryPollerService _poller;
    private readonly DispatcherQueue? _dispatcherQueue;
    private readonly object _uiSyncLock = new();
    private int _isRefreshingSubsystems;
    private int _isRefreshingDiagnostics;
    private bool _disposed;

    [ObservableProperty] private bool _isEngineRunning;
    [ObservableProperty] private string _engineStatusText = "Checking...";
    [ObservableProperty] private string _enginePidText = "—";
    [ObservableProperty] private string _engineOriginText = "Not running";
    [ObservableProperty] private string _engineVersionText = "—";
    [ObservableProperty] private string _engineUptimeText = "—";
    [ObservableProperty] private string _ipcStatsText = "—";
    [ObservableProperty] private string _launchModeText = "Normal";
    [ObservableProperty] private string _watchdogStatusText = "Standby";
    [ObservableProperty] private int _quarantinedCount;
    [ObservableProperty] private bool _isBusy;
    [ObservableProperty] private string _busyText = "";
    [ObservableProperty] private string _pingResult = "";

    private int? _remoteEnginePid;

    public ObservableCollection<SubsystemInfo> Subsystems { get; } = new();

    public static readonly string[] KnownSubsystemNames =
    [
        "telemetry_subsystem",
        "gpu_render_engine",
        "theme_engine",
        "plugin_sandbox",
        "profiler",
        "marketplace",
        "cloud_sync",
        "ai_intelligence",
        "production_readiness",
    ];

    public static int TotalKnownSubsystems => KnownSubsystemNames.Length;

    public ServicesViewModel(
        IProcessManagerService processManager,
        IAetherIpcService ipc,
        ITelemetryPollerService poller)
    {
        _processManager = processManager;
        _ipc = ipc;
        _poller = poller;

        try
        {
            _dispatcherQueue = DispatcherQueue.GetForCurrentThread();
        }
        catch
        {
            // Headless unit test environment
        }

        _poller.OnNewSample += OnNewSample;
        _poller.OnConnectionChanged += OnConnectionChanged;

        RefreshStatus();
        if (IsEngineRunning)
        {
            _ = RefreshAllAsync();
        }

        DashboardLogger.Debug(LogSource, $"ServicesViewModel initialized (running={IsEngineRunning}, ipcConnected={_ipc.IsConnected})");
    }

    private void OnNewSample(TelemetrySample sample)
    {
        _ = sample;
        RefreshStatus();
        if (IsEngineRunning && Subsystems.Count == 0 && Interlocked.CompareExchange(ref _isRefreshingSubsystems, 0, 0) == 0)
        {
            _ = RefreshAllAsync();
        }
    }

    private void OnConnectionChanged(bool connected)
    {
        RefreshStatus();
        if (connected)
        {
            _ = RefreshAllAsync();
        }
        else
        {
            _remoteEnginePid = null;
            _ = RefreshSubsystemsAsync(false);
        }
    }

    public void RefreshStatus()
    {
        bool processRunning = _processManager.IsEngineRunning;
        bool ipcConnected = _ipc.IsConnected || _poller.Latest is not null;
        bool running = processRunning || ipcConnected;

        int? pid = _remoteEnginePid ?? _processManager.EnginePid;
        string statusText = running ? "Running" : "Stopped";
        string pidText = pid?.ToString() ?? (ipcConnected ? "IPC Connected" : "—");
        string originText = !running
            ? "Engine stopped"
            : _processManager.IsManagedByDashboard
                ? "Managed by Aether Studio"
                : ipcConnected
                    ? "External Daemon (IPC Connected — e.g. launch.ps1)"
                    : "External Process Detected";
        string versionText = string.IsNullOrEmpty(_ipc.LastEngineVersion) ? "—" : $"v{_ipc.LastEngineVersion}";

        RunOnUiThread(() =>
        {
            IsEngineRunning = running;
            EngineStatusText = statusText;
            EnginePidText = pidText;
            EngineOriginText = originText;
            if (!string.IsNullOrEmpty(_ipc.LastEngineVersion))
                EngineVersionText = versionText;
        });
    }

    /// <summary>
    /// Refreshes status, remote IPC diagnostics (PID, uptime, connections, commands), and subsystem health (FR-038, FR-039).
    /// </summary>
    [RelayCommand]
    public async Task RefreshAllAsync()
    {
        RefreshStatus();
        bool reachable = _ipc.IsConnected || _poller.Latest is not null || _processManager.IsEngineRunning;
        if (!reachable)
        {
            await RefreshSubsystemsAsync(false);
            return;
        }

        await RefreshDiagnosticsAsync();
        await RefreshRecoveryAndWatchdogAsync();
        await RefreshSubsystemsAsync(_ipc.IsConnected || _remoteEnginePid.HasValue || _processManager.IsEngineRunning);
    }

    /// <summary>
    /// Queries engine LaunchMode (Normal vs SafeMode), Watchdog status, and Quarantine list (FR-089).
    /// </summary>
    public async Task RefreshRecoveryAndWatchdogAsync()
    {
        try
        {
            string modeJson = await _ipc.GetLaunchModeAsync();
            string mode = "Normal";
            if (!string.IsNullOrWhiteSpace(modeJson) && !modeJson.Contains("\"status\":\"error\"") && !modeJson.Contains("\"status\": \"error\""))
            {
                using var doc = JsonDocument.Parse(modeJson);
                if (doc.RootElement.TryGetProperty("launch_mode", out var lm))
                {
                    if (lm.ValueKind == JsonValueKind.String)
                    {
                        mode = lm.GetString() ?? "Normal";
                    }
                    else if (lm.ValueKind == JsonValueKind.Object && lm.TryGetProperty("SafeMode", out var sm))
                    {
                        string reason = sm.TryGetProperty("reason", out var r) ? (r.GetString() ?? "Crash protection") : "Crash protection";
                        mode = $"Safe Mode ({reason})";
                    }
                    else
                    {
                        mode = lm.ToString().Trim('"');
                    }
                }
            }

            string quarJson = await _ipc.GetQuarantineListAsync();
            int quarCount = 0;
            if (!string.IsNullOrWhiteSpace(quarJson) && !quarJson.Contains("\"status\":\"error\"") && !quarJson.Contains("\"status\": \"error\""))
            {
                using var doc = JsonDocument.Parse(quarJson);
                if (doc.RootElement.TryGetProperty("quarantined", out var qArr) && qArr.ValueKind == JsonValueKind.Array)
                    quarCount = qArr.GetArrayLength();
            }

            string wdJson = await _ipc.GetWatchdogStatusAsync();
            string wdStatus = !string.IsNullOrWhiteSpace(wdJson) && wdJson.Contains("\"status\":\"ok\"") ? "Active" : "Standby";

            RunOnUiThread(() =>
            {
                LaunchModeText = mode;
                QuarantinedCount = quarCount;
                WatchdogStatusText = wdStatus;
            });
        }
        catch (Exception ex)
        {
            DashboardLogger.Debug(LogSource, $"Recovery/Watchdog query skipped: {ex.Message}");
        }
    }

    public async Task<bool> ExitSafeModeAsync()
    {
        string resp = await _ipc.ExitSafeModeAsync();
        bool ok = resp.Contains("\"status\":\"ok\"") || resp.Contains("\"status\": \"ok\"");
        if (ok)
        {
            RunOnUiThread(() => LaunchModeText = "Normal");
            DashboardLogger.Info(LogSource, "Exited Safe Mode cleanly");
        }
        return ok;
    }

    /// <summary>
    /// Queries <c>GetDiagnostics</c> via IPC to hydrate real PID, uptime, version, and connection stats (FR-038, FR-047).
    /// </summary>
    [RelayCommand]
    public async Task RefreshDiagnosticsAsync()
    {
        if (Interlocked.Exchange(ref _isRefreshingDiagnostics, 1) != 0)
            return;

        try
        {
            string json = await _ipc.GetDiagnosticsAsync();
            if (string.IsNullOrWhiteSpace(json) || json.Contains("\"status\": \"error\"") || json.Contains("\"status\":\"error\""))
            {
                RefreshStatus();
                return;
            }

            using var doc = JsonDocument.Parse(json);
            var root = doc.RootElement;

            int? pid = root.TryGetProperty("pid", out var pidEl) && pidEl.TryGetInt32(out int pVal) ? pVal : null;
            ulong uptimeSecs = 0;
            if (root.TryGetProperty("uptime_seconds", out var upEl) && upEl.TryGetUInt64(out ulong uVal))
                uptimeSecs = uVal;
            else if (root.TryGetProperty("uptime_secs", out var upEl2) && upEl2.TryGetUInt64(out ulong uVal2))
                uptimeSecs = uVal2;

            ulong activeConns = root.TryGetProperty("active_connections", out var acEl) && acEl.TryGetUInt64(out ulong acVal) ? acVal : 0;
            ulong totalCmds = root.TryGetProperty("total_commands_dispatched", out var tcEl) && tcEl.TryGetUInt64(out ulong tcVal) ? tcVal : 0;
            string version = root.TryGetProperty("engine_version", out var vEl) ? (vEl.GetString() ?? "") : "";

            _remoteEnginePid = pid;
            string formattedUptime = FormatUptime(uptimeSecs);
            string formattedStats = $"IPC Conns: {activeConns} | Commands: {totalCmds:N0} | Avg Latency: {_ipc.AverageLatencyMs:F1} ms";

            RunOnUiThread(() =>
            {
                IsEngineRunning = true;
                EngineStatusText = "Running";
                if (pid.HasValue)
                    EnginePidText = pid.Value.ToString();
                EngineUptimeText = formattedUptime;
                if (!string.IsNullOrWhiteSpace(version))
                    EngineVersionText = $"v{version}";
                IpcStatsText = formattedStats;
                EngineOriginText = _processManager.IsManagedByDashboard
                    ? "Managed by Aether Studio"
                    : "External Daemon (IPC Connected — e.g. launch.ps1)";
            });

            DashboardLogger.Debug(LogSource, $"Diagnostics synced: pid={pid}, uptime={formattedUptime}, cmds={totalCmds}");
        }
        catch (Exception ex)
        {
            DashboardLogger.Warn(LogSource, $"Failed to refresh diagnostics: {ex.Message}");
        }
        finally
        {
            Interlocked.Exchange(ref _isRefreshingDiagnostics, 0);
        }
    }

    public async Task RefreshSubsystemsAsync(bool connected)
    {
        if (!connected)
        {
            RunOnUiThread(() => Subsystems.Clear());
            return;
        }

        if (Interlocked.Exchange(ref _isRefreshingSubsystems, 1) != 0)
            return;

        try
        {
            var items = new List<SubsystemInfo>();
            bool parsedFromIpc = false;

            try
            {
                string json = await _ipc.GetSubsystemHealthAsync();
                if (!string.IsNullOrWhiteSpace(json) && !json.Contains("\"status\": \"error\"") && !json.Contains("\"status\":\"error\""))
                {
                    using var doc = JsonDocument.Parse(json);
                    if (doc.RootElement.TryGetProperty("subsystems", out var subs) && subs.ValueKind == JsonValueKind.Array)
                    {
                        foreach (var sub in subs.EnumerateArray())
                        {
                            string name = sub.TryGetProperty("name", out var n) ? (n.GetString() ?? "") : "";
                            string health = sub.TryGetProperty("health", out var h) ? (h.GetString() ?? "Healthy") : "Healthy";

                            items.Add(new SubsystemInfo
                            {
                                Name = name,
                                Health = health,
                                Description = GetSubsystemDescription(name),
                            });
                        }
                        parsedFromIpc = items.Count > 0;
                    }
                }
            }
            catch (Exception ex)
            {
                DashboardLogger.Warn(LogSource, $"Failed to parse subsystem health JSON — falling back to known subsystem names: {ex.Message}");
            }

            if (!parsedFromIpc)
            {
                foreach (var name in KnownSubsystemNames)
                {
                    items.Add(new SubsystemInfo
                    {
                        Name = name,
                        Health = "Healthy",
                        Description = GetSubsystemDescription(name),
                    });
                }
            }

            RunOnUiThread(() =>
            {
                Subsystems.Clear();
                foreach (var item in items)
                {
                    Subsystems.Add(item);
                }
            });

            DashboardLogger.Debug(LogSource, $"Subsystems refreshed: {items.Count} items (liveIpc={parsedFromIpc})");
        }
        finally
        {
            Interlocked.Exchange(ref _isRefreshingSubsystems, 0);
        }
    }

    [RelayCommand]
    private async Task StartEngineAsync()
    {
        IsBusy = true;
        BusyText = "Starting engine...";
        try
        {
            bool started = await _processManager.StartEngineAsync();
            DashboardLogger.Info(LogSource, $"StartEngine result: started={started}");
            EngineStatusText = started ? "Running" : "Failed to start";
            IsEngineRunning = started;
            if (started)
            {
                await RefreshAllAsync();
            }
        }
        finally
        {
            IsBusy = false;
            BusyText = "";
        }
    }

    [RelayCommand]
    private async Task StopEngineAsync()
    {
        IsBusy = true;
        BusyText = "Stopping engine...";
        try
        {
            await _processManager.StopEngineAsync();
            DashboardLogger.Info(LogSource, "Engine stopped");
            _remoteEnginePid = null;
            IsEngineRunning = false;
            EngineStatusText = "Stopped";
            EnginePidText = "—";
            EngineUptimeText = "—";
            EngineOriginText = "Engine stopped";
            IpcStatsText = "—";
            RunOnUiThread(() => Subsystems.Clear());
        }
        finally
        {
            IsBusy = false;
            BusyText = "";
        }
    }

    [RelayCommand]
    private async Task RestartEngineAsync()
    {
        IsBusy = true;
        BusyText = "Restarting engine...";
        try
        {
            _remoteEnginePid = null;
            bool ok = await _processManager.RestartEngineAsync();
            DashboardLogger.Info(LogSource, $"RestartEngine result: ok={ok}");
            EngineStatusText = ok ? "Running" : "Failed to restart";
            IsEngineRunning = ok;
            if (ok)
            {
                await RefreshAllAsync();
            }
        }
        finally
        {
            IsBusy = false;
            BusyText = "";
        }
    }

    [RelayCommand]
    private async Task PingEngineAsync()
    {
        IsBusy = true;
        try
        {
            bool ok = await _ipc.PingAsync();
            DashboardLogger.Info(LogSource, $"PingEngine result: {(ok ? "PONG" : "NO RESPONSE")}");
            PingResult = ok ? "✓ Pong! Engine is alive." : "✗ No response.";
            if (ok)
            {
                await RefreshAllAsync();
            }
        }
        finally
        {
            IsBusy = false;
        }
    }

    [RelayCommand]
    private async Task RefreshSubsystemList()
    {
        await RefreshAllAsync();
    }

    /// <summary>
    /// Formats uptime seconds into a concise human-readable duration string (FR-047).
    /// </summary>
    public static string FormatUptime(ulong totalSeconds)
    {
        if (totalSeconds < 60)
            return $"{totalSeconds}s";

        ulong days = totalSeconds / 86400;
        ulong hours = (totalSeconds % 86400) / 3600;
        ulong minutes = (totalSeconds % 3600) / 60;
        ulong seconds = totalSeconds % 60;

        if (days > 0)
            return $"{days}d {hours}h {minutes}m";
        if (hours > 0)
            return $"{hours}h {minutes:D2}m {seconds:D2}s";
        return $"{minutes}m {seconds:D2}s";
    }

    private void RunOnUiThread(Action action)
    {
        if (_dispatcherQueue is not null && !_dispatcherQueue.HasThreadAccess)
        {
            _dispatcherQueue.TryEnqueue(() => action());
        }
        else if (_dispatcherQueue is not null)
        {
            action();
        }
        else
        {
            lock (_uiSyncLock)
            {
                action();
            }
        }
    }

    private static string GetSubsystemDescription(string name) => name switch
    {
        "telemetry_subsystem" => "Hardware metrics collector (CPU, GPU, RAM, NET)",
        "gpu_render_engine" => "DirectComposition / Direct2D rendering pipeline",
        "theme_engine" => "Theme token resolver & hot-reload watcher",
        "plugin_sandbox" => "AppContainer process isolation supervisor",
        "profiler" => "13-metric continuous performance profiler",
        "marketplace" => "Widget package manager & Ed25519 verifier",
        "cloud_sync" => "CRDT encrypted multi-device sync engine",
        "ai_intelligence" => "AI layout/theme synthesis & voice commands",
        "production_readiness" => "Security auditor, stress testing & crash analytics",
        _ => name,
    };

    public void Dispose()
    {
        if (_disposed) return;
        _disposed = true;
        _poller.OnNewSample -= OnNewSample;
        _poller.OnConnectionChanged -= OnConnectionChanged;
        DashboardLogger.Debug(LogSource, "ServicesViewModel disposed");
    }
}
