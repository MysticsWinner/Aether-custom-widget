// Copyright (c) Aether Platform. Licensed under the MIT License.

using System;
using System.Collections.Generic;
using System.IO;
using System.Text.Json;
using System.Threading.Tasks;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using CustomWidget.Dashboard.Models;
using CustomWidget.Dashboard.Services;
using CustomWidget.Dashboard.Services.Interfaces;
using Microsoft.UI.Xaml;

namespace CustomWidget.Dashboard.ViewModels;

/// <summary>
/// ViewModel for the Overview (dashboard home) page.
/// Displays real-time gauges, engine status, and quick actions.
/// All telemetry values are REAL — sourced from the Rust daemon.
/// </summary>
public partial class OverviewViewModel : ObservableObject, IDisposable
{
    private const string LogSource = "OverviewViewModel";
    private readonly ITelemetryPollerService _poller;
    private readonly IAetherIpcService _ipc;
    private readonly IThemeManagerService _themeManager;
    private readonly ITelemetryAlertService _alertService;
    private bool _disposed;

    // Ping result timer — clears the ping banner after 8 seconds
    private DispatcherTimer? _pingClearTimer;

    [ObservableProperty] private float _cpuPct;
    [ObservableProperty] private float _gpuPct;
    [ObservableProperty] private float _memoryUsedGb;
    [ObservableProperty] private float _memoryTotalGb;
    [ObservableProperty] private float _memoryPct;
    [ObservableProperty] private string _memoryText = "0 / 0 GB";
    [ObservableProperty] private ulong _netRecvBytesPerSec;
    [ObservableProperty] private ulong _netSentBytesPerSec;

    [ObservableProperty] private bool _isConnected;
    [ObservableProperty] private string _engineVersion = "—";
    [ObservableProperty] private int _activeWidgetCount;
    [ObservableProperty] private string _activeWidgetsText = "No active widgets";
    [ObservableProperty] private string _statusText = "Engine Offline";
    [ObservableProperty] private bool _isBusy;
    [ObservableProperty] private string _pingResultText = "";
    [ObservableProperty] private string _activeThemeBadge = "Theme: Dark";
    [ObservableProperty] private string _activeAlertText = "";
    [ObservableProperty] private bool _hasActiveAlert;

    public OverviewViewModel(
        ITelemetryPollerService poller,
        IAetherIpcService ipc,
        IThemeManagerService? themeManager = null,
        ITelemetryAlertService? alertService = null)
    {
        _poller = poller;
        _ipc = ipc;
        _themeManager = themeManager ?? new ThemeManagerService();
        _alertService = alertService ?? new TelemetryAlertService();
        _themeManager.OnThemeChanged += OnThemeChanged;
        ActiveThemeBadge = $"Theme: {_themeManager.ActiveTheme.DisplayName}";

        _poller.OnNewSample += OnNewSample;
        _poller.OnConnectionChanged += OnConnectionChanged;
        HydrateFromLatest();
        DashboardLogger.Debug(LogSource, "OverviewViewModel initialized");
    }

    private void OnThemeChanged(AetherThemeDefinition palette)
    {
        ActiveThemeBadge = $"Theme: {palette.DisplayName}";
    }

    public void HydrateFromLatest()
    {
        if (_poller.Latest is { } latest)
        {
            OnNewSample(latest);
        }
        else
        {
            IsConnected = _ipc.IsConnected;
            StatusText = IsConnected ? "Engine Online" : "Engine Offline";
            EngineVersion = string.IsNullOrEmpty(_ipc.LastEngineVersion) ? "—" : $"v{_ipc.LastEngineVersion}";
        }
    }

    private void OnConnectionChanged(bool connected)
    {
        IsConnected = connected;
        StatusText = connected ? "Engine Online" : "Engine Offline";
    }

    private void OnNewSample(TelemetrySample sample)
    {
        CpuPct = sample.CpuPct;
        GpuPct = sample.GpuPct;
        MemoryUsedGb = sample.MemoryUsedGb;
        MemoryTotalGb = sample.MemoryTotalGb;
        MemoryPct = sample.MemoryPct;
        MemoryText = $"{sample.MemoryUsedGb:F1} / {sample.MemoryTotalGb:F1} GB";
        NetRecvBytesPerSec = sample.NetRecvBytesPerSec;
        NetSentBytesPerSec = sample.NetSentBytesPerSec;

        IsConnected = _ipc.IsConnected;
        EngineVersion = string.IsNullOrEmpty(_ipc.LastEngineVersion) ? "—" : $"v{_ipc.LastEngineVersion}";
        StatusText = _ipc.IsConnected ? "Engine Online" : "Engine Offline";

        if (_poller.LastStatus is { } status)
        {
            ActiveWidgetCount = status.ActiveWidgets.Length;
            ActiveWidgetsText = status.ActiveWidgets.Length > 0
                ? string.Join(", ", status.ActiveWidgets)
                : "No active widgets";
        }

        // FR-086: Evaluate live telemetry alerts
        var alerts = _alertService.EvaluateSample(sample);
        HasActiveAlert = alerts.Count > 0;
        ActiveAlertText = alerts.Count > 0 ? string.Join(" | ", alerts.Select(a => a.Message)) : "";
    }

    [RelayCommand]
    private async Task ReloadAllAsync()
    {
        IsBusy = true;
        DashboardLogger.Info(LogSource, "ReloadAll triggered from Overview");
        try
        {
            await _ipc.ReloadAllAsync();
            PingResultText = "✓ Reload signal sent to all widgets.";
            SchedulePingClear();
        }
        catch (Exception ex)
        {
            DashboardLogger.Error(LogSource, "ReloadAll failed", ex);
            PingResultText = $"✗ Reload failed: {ex.Message}";
            SchedulePingClear();
        }
        finally
        {
            IsBusy = false;
        }
    }

    [RelayCommand]
    public async Task ToggleThemeAsync()
    {
        FrameworkElement? root = null;
        try
        {
            if (App.Current?.MainWindow is MainWindow mw)
            {
                root = mw.Content as FrameworkElement;
            }
        }
        catch
        {
            // Headless unit test run
        }

        string nextId = _themeManager.CycleNextTheme(root);
        var activeTheme = _themeManager.GetTheme(nextId) ?? _themeManager.ActiveTheme;

        // Persist theme choice so Settings and next launch stay synchronized
        PersistThemeId(nextId);

        // Sync theme mode polarity with Core Engine daemon via IPC
        string ipcMode = activeTheme.RequestedElementTheme switch
        {
            ElementTheme.Light => "light",
            ElementTheme.Default => "system",
            _ => "dark",
        };
        DashboardLogger.Info(LogSource, $"Theme cycled to '{nextId}' (IPC mode='{ipcMode}')");
        await _ipc.SetThemeModeAsync(ipcMode);

        PingResultText = $"🎨 Theme switched to '{activeTheme.DisplayName}'.";
        SchedulePingClear();
    }

    private static void PersistThemeId(string themeId)
    {
        try
        {
            string settingsPath = Path.Combine(AppContext.BaseDirectory, "settings.json");
            var dict = new Dictionary<string, string>();
            if (File.Exists(settingsPath))
            {
                try
                {
                    var existing = JsonSerializer.Deserialize<Dictionary<string, string>>(File.ReadAllText(settingsPath));
                    if (existing != null)
                        foreach (var kvp in existing) dict[kvp.Key] = kvp.Value;
                }
                catch { /* ignore corrupt file and overwrite cleanly */ }
            }
            dict["SelectedThemeId"] = themeId;
            string tmpPath = settingsPath + ".tmp";
            File.WriteAllText(tmpPath, JsonSerializer.Serialize(dict, new JsonSerializerOptions { WriteIndented = true }));
            File.Move(tmpPath, settingsPath, overwrite: true);
        }
        catch (Exception ex)
        {
            DashboardLogger.Warn(LogSource, $"Failed to persist cycled theme '{themeId}': {ex.Message}");
        }
    }

    [RelayCommand]
    private async Task PingEngineAsync()
    {
        IsBusy = true;
        try
        {
            bool ok = await _ipc.PingAsync();
            DashboardLogger.Info(LogSource, $"Ping result: {(ok ? "PONG" : "NO RESPONSE")}");
            PingResultText = ok ? "📡 Pong! Engine is alive ✓" : "📡 No response from engine ✗";
            SchedulePingClear();
            StatusText = ok ? "Engine Online — Pong received" : "Engine Offline";
        }
        finally
        {
            IsBusy = false;
        }
    }

    private void SchedulePingClear()
    {
        try
        {
            _pingClearTimer?.Stop();
            _pingClearTimer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(8) };
            _pingClearTimer.Tick += (_, _) =>
            {
                PingResultText = "";
                _pingClearTimer?.Stop();
            };
            _pingClearTimer.Start();
        }
        catch
        {
            // Headless unit test run without XAML dispatcher
        }
    }

    public void Dispose()
    {
        if (_disposed) return;
        _disposed = true;
        _poller.OnNewSample -= OnNewSample;
        _poller.OnConnectionChanged -= OnConnectionChanged;
        _themeManager.OnThemeChanged -= OnThemeChanged;
        _pingClearTimer?.Stop();
    }
}
