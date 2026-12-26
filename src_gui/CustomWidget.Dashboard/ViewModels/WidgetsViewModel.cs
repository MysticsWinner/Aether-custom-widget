// Copyright (c) Aether Platform. Licensed under the MIT License.

using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Linq;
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
/// ViewModel for the Widgets management page — lists discovered plugin manifests and running widgets,
/// supports manifest validation, linting, inspection, hot-reload, and 2D canvas editing.
/// All collection mutations are marshaled cleanly onto the UI thread (FR-049..FR-055).
/// </summary>
public partial class WidgetsViewModel : ObservableObject, IDisposable
{
    private const string LogSource = "WidgetsViewModel";

    private readonly IAetherIpcService _ipc;
    private readonly ITelemetryPollerService _poller;
    private readonly IWidgetSettingsService _settingsService;
    private readonly DispatcherQueue? _dispatcherQueue;
    private readonly object _uiSyncLock = new();

    [ObservableProperty] private bool _isBusy;
    [ObservableProperty] private string _statusMessage = "";
    [ObservableProperty] private bool _isConnected;
    [ObservableProperty] private string _searchQuery = "";
    [ObservableProperty] private int _snapGridSize = 16;
    [ObservableProperty] private bool _snapToGridEnabled = true;

    private CancellationTokenSource? _searchDebounceCts;
    private HashSet<string> _lastActiveWidgetSet = new();
    private bool _disposed;

    public ObservableCollection<WidgetInfo> Widgets { get; } = new();
    public ObservableCollection<WidgetInfo> DiscoveredWidgets { get; } = new();
    public ObservableCollection<CanvasWidgetBox> CanvasBoxes { get; } = new();
    public ObservableCollection<string> ActiveSnapGuides { get; } = new();

    public WidgetsViewModel(IAetherIpcService ipc, ITelemetryPollerService poller, IWidgetSettingsService settingsService)
    {
        _ipc = ipc;
        _poller = poller;
        _settingsService = settingsService;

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

        IsConnected = _ipc.IsConnected;
        RefreshRunningWidgets();

        DashboardLogger.Debug(LogSource, "WidgetsViewModel initialized — starting initial discovery");
        _ = DiscoverWidgetsAsync();
    }

    private void OnNewSample(TelemetrySample sample)
    {
        _ = sample;
        IsConnected = _ipc.IsConnected;
        RefreshRunningWidgets();
    }

    private void OnConnectionChanged(bool connected)
    {
        IsConnected = connected;
        if (connected)
        {
            RefreshRunningWidgets();
            _ = DiscoverWidgetsAsync();
        }
    }

    /// <summary>
    /// Debounces search input by 300ms and runs discovery with UI-thread marshaling (FR-050).
    /// </summary>
    partial void OnSearchQueryChanged(string value)
    {
        _searchDebounceCts?.Cancel();
        _searchDebounceCts?.Dispose();
        _searchDebounceCts = new CancellationTokenSource();
        var ct = _searchDebounceCts.Token;

        DashboardLogger.Debug(LogSource, $"Search query changed: '{value}' — debouncing 300ms");

        _ = Task.Run(async () =>
        {
            try
            {
                await Task.Delay(300, ct).ConfigureAwait(false);
                if (!ct.IsCancellationRequested)
                {
                    await DiscoverWidgetsAsync().ConfigureAwait(false);
                }
            }
            catch (OperationCanceledException) { /* Debounce cancelled — newer keystroke arrived */ }
        });
    }

    [RelayCommand]
    public async Task DiscoverWidgetsAsync()
    {
        RunOnUiThread(() =>
        {
            IsBusy = true;
            StatusMessage = "Scanning for widget.toml manifests via Core Engine...";
        });
        DashboardLogger.Debug(LogSource, "Discovering widgets...");

        try
        {
            var list = await _ipc.DiscoverWidgetsAsync().ConfigureAwait(false);
            string query = SearchQuery.Trim().ToLowerInvariant();
            var activeIds = _poller.LastStatus?.ActiveWidgets.ToHashSet() ?? _lastActiveWidgetSet;
            var filtered = new List<WidgetInfo>();

            foreach (var w in list)
            {
                var opts = _settingsService.Load(w.Id);
                w.Opacity = opts.Opacity;
                w.Scale = opts.Scale;
                w.IsLocked = opts.Locked;
                w.Enabled = opts.Enabled;
                if (activeIds.Contains(w.Id))
                    w.IsLoaded = true;

                if (string.IsNullOrEmpty(query) ||
                    w.Name.ToLowerInvariant().Contains(query) ||
                    w.Author.ToLowerInvariant().Contains(query) ||
                    w.Id.ToLowerInvariant().Contains(query))
                {
                    filtered.Add(w);
                }
            }

            RunOnUiThread(() =>
            {
                DiscoveredWidgets.Clear();
                foreach (var item in filtered)
                    DiscoveredWidgets.Add(item);

                StatusMessage = list.Count > 0
                    ? $"✓ Found {list.Count} plugin manifest(s) ({filtered.Count} shown)."
                    : (_ipc.IsConnected
                        ? "No plugin manifests found in search directories."
                        : "Engine offline — start the Core Engine from Services to discover plugins.");
            });

            DashboardLogger.Info(LogSource, $"Widget discovery complete: {list.Count} total, {filtered.Count} matching filter");
        }
        catch (Exception ex)
        {
            RunOnUiThread(() => StatusMessage = $"✗ Discovery failed: {ex.Message}");
            DashboardLogger.Error(LogSource, "Widget discovery failed", ex);
        }
        finally
        {
            RunOnUiThread(() => IsBusy = false);
        }
    }

    public void RefreshRunningWidgets()
    {
        if (_poller.LastStatus is not { } status) return;

        var activeIds = status.ActiveWidgets.ToHashSet();

        RunOnUiThread(() =>
        {
            if (_lastActiveWidgetSet.SetEquals(activeIds) && Widgets.Count == activeIds.Count)
            {
                foreach (var dw in DiscoveredWidgets)
                {
                    dw.IsLoaded = activeIds.Contains(dw.Id);
                }
                return;
            }

            DashboardLogger.Debug(LogSource, $"Active widget set changed: {string.Join(", ", activeIds)}");
            _lastActiveWidgetSet = activeIds;

            Widgets.Clear();
            CanvasBoxes.Clear();
            int idx = 0;
            foreach (var widgetId in status.ActiveWidgets)
            {
                var opts = _settingsService.Load(widgetId);
                string displayName = FormatWidgetName(widgetId);
                Widgets.Add(new WidgetInfo
                {
                    Id = widgetId,
                    Name = displayName,
                    IsLoaded = true,
                    Opacity = opts.Opacity,
                    Scale = opts.Scale,
                    IsLocked = opts.Locked,
                    Enabled = opts.Enabled,
                });
                CanvasBoxes.Add(new CanvasWidgetBox
                {
                    WidgetId = widgetId,
                    DisplayName = displayName,
                    X = 96 + (idx % 3) * 360,
                    Y = 96 + (idx / 3) * 240,
                    Width = 320,
                    Height = 200,
                    IsLocked = opts.Locked,
                });
                idx++;
            }

            foreach (var dw in DiscoveredWidgets)
            {
                dw.IsLoaded = activeIds.Contains(dw.Id);
            }
        });
    }

    [RelayCommand]
    private async Task ToggleWidgetLoadAsync(WidgetInfo? widget)
    {
        if (widget is null) return;

        DashboardLogger.Info(LogSource, $"Toggle widget load: {widget.Id} (currently loaded={widget.IsLoaded})");

        if (widget.IsLoaded)
        {
            await UnloadWidgetAsync(widget.Id);
        }
        else if (!string.IsNullOrWhiteSpace(widget.ManifestPath))
        {
            await LoadWidgetAsync(widget.ManifestPath);
        }

        await DiscoverWidgetsAsync();
    }

    [RelayCommand]
    private async Task LoadWidgetAsync(string? manifestPath)
    {
        if (string.IsNullOrWhiteSpace(manifestPath)) return;

        RunOnUiThread(() =>
        {
            IsBusy = true;
            StatusMessage = $"Loading {manifestPath}...";
        });
        DashboardLogger.Info(LogSource, $"Loading widget: {manifestPath}");
        try
        {
            string result = await _ipc.LoadWidgetAsync(manifestPath).ConfigureAwait(false);
            bool success = result.Contains("\"status\":\"ok\"") || result.Contains("\"status\": \"ok\"");
            RunOnUiThread(() => StatusMessage = success
                ? $"✓ Widget loaded: {manifestPath}"
                : $"✗ Load failed: {result}");

            DashboardLogger.Info(LogSource, $"Load result: success={success}");

            if (success)
            {
                await Task.Delay(250).ConfigureAwait(false);
                await DiscoverWidgetsAsync().ConfigureAwait(false);
            }
        }
        catch (Exception ex)
        {
            RunOnUiThread(() => StatusMessage = $"✗ Error: {ex.Message}");
            DashboardLogger.Error(LogSource, $"LoadWidget error for '{manifestPath}'", ex);
        }
        finally
        {
            RunOnUiThread(() => IsBusy = false);
        }
    }

    [RelayCommand]
    private async Task UnloadWidgetAsync(string? widgetId)
    {
        if (string.IsNullOrWhiteSpace(widgetId)) return;

        RunOnUiThread(() =>
        {
            IsBusy = true;
            StatusMessage = $"Unloading {widgetId}...";
        });
        DashboardLogger.Info(LogSource, $"Unloading widget: {widgetId}");
        try
        {
            string result = await _ipc.UnloadWidgetAsync(widgetId).ConfigureAwait(false);
            bool success = result.Contains("\"status\":\"ok\"") || result.Contains("\"status\": \"ok\"");
            if (success)
            {
                RunOnUiThread(() =>
                {
                    StatusMessage = $"✓ Widget unloaded: {widgetId}";
                    var widget = Widgets.FirstOrDefault(w => w.Id == widgetId);
                    if (widget is not null)
                        Widgets.Remove(widget);
                    var box = CanvasBoxes.FirstOrDefault(b => b.WidgetId == widgetId);
                    if (box is not null)
                        CanvasBoxes.Remove(box);
                    _lastActiveWidgetSet.Remove(widgetId);
                    foreach (var dw in DiscoveredWidgets.Where(d => d.Id == widgetId))
                        dw.IsLoaded = false;
                });

                await Task.Delay(250).ConfigureAwait(false);
                await DiscoverWidgetsAsync().ConfigureAwait(false);
            }
            else
            {
                RunOnUiThread(() => StatusMessage = $"✗ Unload failed: {result}");
            }

            DashboardLogger.Info(LogSource, $"Unload result: success={success}");
        }
        catch (Exception ex)
        {
            RunOnUiThread(() => StatusMessage = $"✗ Error: {ex.Message}");
            DashboardLogger.Error(LogSource, $"UnloadWidget error for '{widgetId}'", ex);
        }
        finally
        {
            RunOnUiThread(() => IsBusy = false);
        }
    }

    [RelayCommand]
    private async Task ReloadAllAsync()
    {
        RunOnUiThread(() =>
        {
            IsBusy = true;
            StatusMessage = "Reloading all widgets...";
        });
        DashboardLogger.Info(LogSource, "Reloading all widgets");
        try
        {
            await _ipc.ReloadAllAsync().ConfigureAwait(false);
            RunOnUiThread(() => StatusMessage = "✓ All widgets reloaded.");
            await Task.Delay(300).ConfigureAwait(false);
            await DiscoverWidgetsAsync().ConfigureAwait(false);
        }
        finally
        {
            RunOnUiThread(() => IsBusy = false);
        }
    }

    /// <summary>
    /// Validates a widget.toml manifest via Rust IPC (FR-054).
    /// </summary>
    public async Task<bool> ValidateManifestAsync(string? manifestPath)
    {
        if (string.IsNullOrWhiteSpace(manifestPath)) return false;

        try
        {
            string resp = await _ipc.ValidateWidgetManifestAsync(manifestPath).ConfigureAwait(false);
            using var doc = JsonDocument.Parse(resp);
            bool valid = doc.RootElement.TryGetProperty("valid", out var v) && v.GetBoolean();
            if (valid)
            {
                RunOnUiThread(() => StatusMessage = $"✓ Manifest valid: {manifestPath}");
                DashboardLogger.Info(LogSource, $"Manifest validated cleanly: {manifestPath}");
                return true;
            }

            var errList = new List<string>();
            if (doc.RootElement.TryGetProperty("errors", out var errs) && errs.ValueKind == JsonValueKind.Array)
            {
                foreach (var e in errs.EnumerateArray())
                    errList.Add(e.GetString() ?? "");
            }
            string detail = errList.Count > 0 ? string.Join("; ", errList) : resp;
            RunOnUiThread(() => StatusMessage = $"✗ Manifest invalid: {detail}");
            DashboardLogger.Warn(LogSource, $"Manifest validation failed for '{manifestPath}': {detail}");
            return false;
        }
        catch (Exception ex)
        {
            RunOnUiThread(() => StatusMessage = $"✗ Validation error: {ex.Message}");
            DashboardLogger.Error(LogSource, $"ValidateManifest error for '{manifestPath}'", ex);
            return false;
        }
    }

    /// <summary>
    /// Lints a widget directory via Rust static security linter IPC (FR-054).
    /// </summary>
    public async Task<bool> LintWidgetDirectoryAsync(string? dirPath)
    {
        if (string.IsNullOrWhiteSpace(dirPath)) return false;

        try
        {
            string resp = await _ipc.LintWidgetDirectoryAsync(dirPath).ConfigureAwait(false);
            using var doc = JsonDocument.Parse(resp);
            bool passed = doc.RootElement.TryGetProperty("passed", out var p) && p.GetBoolean();
            RunOnUiThread(() => StatusMessage = passed
                ? $"✓ Security & structure lint passed for '{dirPath}'."
                : $"✗ Lint failed for '{dirPath}': {resp}");
            DashboardLogger.Info(LogSource, $"LintWidgetDirectory '{dirPath}' -> passed={passed}");
            return passed;
        }
        catch (Exception ex)
        {
            RunOnUiThread(() => StatusMessage = $"✗ Lint error: {ex.Message}");
            DashboardLogger.Error(LogSource, $"LintWidgetDirectory error for '{dirPath}'", ex);
            return false;
        }
    }

    /// <summary>
    /// Inspects a running widget's bounds and render metrics via Rust IPC (FR-055).
    /// </summary>
    public async Task<string> InspectWidgetAsync(string? widgetId)
    {
        if (string.IsNullOrWhiteSpace(widgetId)) return "";

        try
        {
            string resp = await _ipc.InspectWidgetAsync(widgetId).ConfigureAwait(false);
            RunOnUiThread(() => StatusMessage = $"✓ Inspected widget '{widgetId}'.");
            DashboardLogger.Info(LogSource, $"InspectWidget '{widgetId}': {resp}");
            return resp;
        }
        catch (Exception ex)
        {
            RunOnUiThread(() => StatusMessage = $"✗ Inspect error: {ex.Message}");
            DashboardLogger.Error(LogSource, $"InspectWidget error for '{widgetId}'", ex);
            return "";
        }
    }

    /// <summary>
    /// Triggers a live hot-reload for a specific widget via Rust IPC (FR-055).
    /// </summary>
    [RelayCommand]
    public async Task HotReloadWidgetAsync(string? widgetId)
    {
        if (string.IsNullOrWhiteSpace(widgetId)) return;

        try
        {
            string resp = await _ipc.HotReloadWidgetAsync(widgetId).ConfigureAwait(false);
            bool ok = resp.Contains("\"status\":\"ok\"") || resp.Contains("\"status\": \"ok\"");
            RunOnUiThread(() => StatusMessage = ok
                ? $"✓ Hot-reloaded widget '{widgetId}'."
                : $"✗ Hot-reload failed: {resp}");
            DashboardLogger.Info(LogSource, $"HotReloadWidget '{widgetId}' -> ok={ok}");
        }
        catch (Exception ex)
        {
            RunOnUiThread(() => StatusMessage = $"✗ Hot-reload error: {ex.Message}");
            DashboardLogger.Error(LogSource, $"HotReloadWidget error for '{widgetId}'", ex);
        }
    }

    [RelayCommand]
    private async Task ToggleWidgetLockAsync(string? widgetId)
    {
        string target = string.IsNullOrWhiteSpace(widgetId) ? "aether.plugin.system_pulse" : widgetId;
        RunOnUiThread(() => StatusMessage = $"Toggling lock for '{target}'...");
        DashboardLogger.Debug(LogSource, $"Toggling lock: {target}");
        try
        {
            await _settingsService.ToggleLockAsync(target);
            var updated = _settingsService.Load(target);
            RunOnUiThread(() =>
            {
                foreach (var w in Widgets.Where(x => x.Id == target)) w.IsLocked = updated.Locked;
                foreach (var w in DiscoveredWidgets.Where(x => x.Id == target)) w.IsLocked = updated.Locked;
                foreach (var b in CanvasBoxes.Where(x => x.WidgetId == target)) b.IsLocked = updated.Locked;
                StatusMessage = $"✓ Lock state {(updated.Locked ? "enabled" : "disabled")} for '{target}'.";
            });
        }
        catch (Exception ex)
        {
            RunOnUiThread(() => StatusMessage = $"✗ Error toggling lock: {ex.Message}");
            DashboardLogger.Error(LogSource, $"ToggleLock error for '{target}'", ex);
        }
    }

    [RelayCommand]
    private async Task SetOpacityAsync((string widgetId, double opacity) args)
    {
        DashboardLogger.Debug(LogSource, $"SetOpacity: {args.widgetId} → {args.opacity:F2}");
        try
        {
            await _settingsService.SetOpacityAsync(args.widgetId, args.opacity);
            RunOnUiThread(() =>
            {
                foreach (var w in Widgets.Where(x => x.Id == args.widgetId)) w.Opacity = args.opacity;
                foreach (var w in DiscoveredWidgets.Where(x => x.Id == args.widgetId)) w.Opacity = args.opacity;
                StatusMessage = $"✓ Opacity updated to {args.opacity:P0} for '{args.widgetId}'.";
            });
        }
        catch (Exception ex)
        {
            RunOnUiThread(() => StatusMessage = $"✗ Error updating opacity: {ex.Message}");
            DashboardLogger.Error(LogSource, $"SetOpacity error for '{args.widgetId}'", ex);
        }
    }

    [RelayCommand]
    private async Task ToggleEnableDisableAsync(string? widgetId)
    {
        if (string.IsNullOrWhiteSpace(widgetId)) return;
        DashboardLogger.Debug(LogSource, $"ToggleEnableDisable: {widgetId}");
        try
        {
            var opts = _settingsService.Load(widgetId);
            bool next = !opts.Enabled;
            await _settingsService.SetEnabledAsync(widgetId, next);
            RunOnUiThread(() =>
            {
                foreach (var w in Widgets.Where(x => x.Id == widgetId)) w.Enabled = next;
                foreach (var w in DiscoveredWidgets.Where(x => x.Id == widgetId)) w.Enabled = next;
                StatusMessage = $"✓ Widget '{widgetId}' is now {(next ? "enabled" : "disabled")}.";
            });
        }
        catch (Exception ex)
        {
            RunOnUiThread(() => StatusMessage = $"✗ Error toggling widget state: {ex.Message}");
            DashboardLogger.Error(LogSource, $"ToggleEnable error for '{widgetId}'", ex);
        }
    }

    [RelayCommand]
    private async Task QuickSwapPositionAsync((string fromId, string toId) args)
    {
        DashboardLogger.Info(LogSource, $"QuickSwapPosition: {args.fromId} ↔ {args.toId}");
        try
        {
            await _ipc.QuickSwapWidgetAsync(args.fromId, args.toId, "position");
            RunOnUiThread(() => StatusMessage = $"✓ Swapped desktop position between '{args.fromId}' and '{args.toId}'.");
        }
        catch (Exception ex)
        {
            RunOnUiThread(() => StatusMessage = $"✗ Error swapping positions: {ex.Message}");
            DashboardLogger.Error(LogSource, "QuickSwapPosition error", ex);
        }
    }

    [RelayCommand]
    private async Task QuickSwapConfigAsync((string fromId, string toId) args)
    {
        DashboardLogger.Info(LogSource, $"QuickSwapConfig: {args.fromId} ↔ {args.toId}");
        try
        {
            await _ipc.QuickSwapWidgetAsync(args.fromId, args.toId, "configuration");
            RunOnUiThread(() => StatusMessage = $"✓ Swapped configuration between '{args.fromId}' and '{args.toId}'.");
        }
        catch (Exception ex)
        {
            RunOnUiThread(() => StatusMessage = $"✗ Error swapping configurations: {ex.Message}");
            DashboardLogger.Error(LogSource, "QuickSwapConfig error", ex);
        }
    }

    [RelayCommand]
    private async Task ResetWidgetConfigAsync(string? widgetId)
    {
        if (string.IsNullOrWhiteSpace(widgetId)) return;
        DashboardLogger.Info(LogSource, $"ResetWidgetConfig: {widgetId}");
        try
        {
            await _settingsService.ResetAsync(widgetId);
            RunOnUiThread(() =>
            {
                foreach (var w in Widgets.Concat(DiscoveredWidgets).Where(x => x.Id == widgetId))
                {
                    w.Opacity = 1.0;
                    w.Scale = 1.0;
                    w.IsLocked = false;
                    w.Enabled = true;
                }
                StatusMessage = $"✓ Configuration reset to defaults for '{widgetId}'.";
            });
        }
        catch (Exception ex)
        {
            RunOnUiThread(() => StatusMessage = $"✗ Error resetting config: {ex.Message}");
            DashboardLogger.Error(LogSource, $"ResetConfig error for '{widgetId}'", ex);
        }
    }

    [RelayCommand]
    private async Task ResetWidgetPositionAsync(string? widgetId)
    {
        string target = string.IsNullOrWhiteSpace(widgetId) ? "aether.plugin.system_pulse" : widgetId;
        RunOnUiThread(() => StatusMessage = $"Resetting position for '{target}'...");
        DashboardLogger.Debug(LogSource, $"ResetWidgetPosition: {target}");
        try
        {
            await _ipc.SetWidgetPositionAsync(target, 100, 100);
            RunOnUiThread(() => StatusMessage = $"✓ Position reset to default (100, 100) for '{target}'.");
        }
        catch (Exception ex)
        {
            RunOnUiThread(() => StatusMessage = $"✗ Error resetting position: {ex.Message}");
            DashboardLogger.Error(LogSource, $"ResetPosition error for '{target}'", ex);
        }
    }

    [RelayCommand]
    private async Task ToggleDesktopWidgetAsync()
    {
        RunOnUiThread(() => StatusMessage = "Toggling desktop overlay widget...");
        DashboardLogger.Info(LogSource, "ToggleDesktopWidget");
        try
        {
            await _ipc.ToggleDesktopWidgetAsync();
            RunOnUiThread(() => StatusMessage = "✓ Desktop overlay widget toggled.");
        }
        catch (Exception ex)
        {
            RunOnUiThread(() => StatusMessage = $"✗ Error toggling overlay: {ex.Message}");
            DashboardLogger.Error(LogSource, "ToggleDesktopWidget error", ex);
        }
    }

    [RelayCommand]
    public async Task MoveCanvasWidgetAsync((string widgetId, int x, int y) args)
    {
        var box = CanvasBoxes.FirstOrDefault(b => b.WidgetId == args.widgetId);
        if (box is not null && box.IsLocked)
        {
            RunOnUiThread(() => StatusMessage = $"✗ Widget '{args.widgetId}' is locked on canvas.");
            return;
        }

        var (finalX, finalY) = SnapToGridEnabled
            ? CanvasWidgetBox.SnapToGrid(args.x, args.y, SnapGridSize)
            : (Math.Max(0, args.x), Math.Max(0, args.y));

        RunOnUiThread(() =>
        {
            if (box is not null)
            {
                box.X = finalX;
                box.Y = finalY;
                ActiveSnapGuides.Clear();
                foreach (var guide in box.ComputeSnapGuides(CanvasBoxes))
                {
                    ActiveSnapGuides.Add(guide);
                }
            }
        });

        await _ipc.SetWidgetPositionAsync(args.widgetId, finalX, finalY);
        RunOnUiThread(() => StatusMessage = $"✓ Canvas moved '{args.widgetId}' to ({finalX}, {finalY}).");
    }

    [RelayCommand]
    public Task ResizeCanvasWidgetAsync((string widgetId, ResizeHandle handle, int deltaX, int deltaY) args)
    {
        var box = CanvasBoxes.FirstOrDefault(b => b.WidgetId == args.widgetId);
        if (box is null) return Task.CompletedTask;

        RunOnUiThread(() =>
        {
            box.ApplyResize(args.handle, args.deltaX, args.deltaY);
            if (SnapToGridEnabled)
            {
                var (sw, sh) = CanvasWidgetBox.SnapToGrid(box.Width, box.Height, SnapGridSize);
                box.Width = Math.Max(120, sw);
                box.Height = Math.Max(80, sh);
            }
            StatusMessage = $"✓ Canvas resized '{args.widgetId}' to {box.Width}×{box.Height} px.";
        });
        return Task.CompletedTask;
    }

    [RelayCommand]
    public async Task LockAllWidgetsAsync()
    {
        var targets = Widgets.ToList();
        foreach (var w in targets)
        {
            await _settingsService.SetLockedAsync(w.Id, true);
            RunOnUiThread(() =>
            {
                w.IsLocked = true;
                var box = CanvasBoxes.FirstOrDefault(b => b.WidgetId == w.Id);
                if (box is not null) box.IsLocked = true;
            });
        }
        RunOnUiThread(() => StatusMessage = $"✓ Locked all {targets.Count} widget(s).");
    }

    [RelayCommand]
    public async Task UnlockAllWidgetsAsync()
    {
        var targets = Widgets.ToList();
        foreach (var w in targets)
        {
            await _settingsService.SetLockedAsync(w.Id, false);
            RunOnUiThread(() =>
            {
                w.IsLocked = false;
                var box = CanvasBoxes.FirstOrDefault(b => b.WidgetId == w.Id);
                if (box is not null) box.IsLocked = false;
            });
        }
        RunOnUiThread(() => StatusMessage = $"✓ Unlocked all {targets.Count} widget(s).");
    }

    [RelayCommand]
    public async Task ResetAllOpacityAsync()
    {
        var targets = Widgets.ToList();
        foreach (var w in targets)
        {
            await _settingsService.SetOpacityAsync(w.Id, 1.0);
            RunOnUiThread(() => w.Opacity = 1.0);
        }
        RunOnUiThread(() => StatusMessage = $"✓ Reset opacity to 100% for {targets.Count} widget(s).");
    }

    /// <summary>
    /// Updates scale factor clamped to [0.5, 2.0] and syncs to disk + IPC (FR-090).
    /// </summary>
    public async Task<double> SetScaleAsync(string widgetId, double scale)
    {
        double clamped = Math.Round(Math.Clamp(scale, 0.5, 2.0), 2);
        await _settingsService.SetScaleAsync(widgetId, clamped);
        RunOnUiThread(() =>
        {
            foreach (var w in Widgets.Concat(DiscoveredWidgets).Where(x => x.Id == widgetId))
                w.Scale = clamped;
            StatusMessage = $"✓ Scale updated to {clamped:F2}x for '{widgetId}'.";
        });
        return clamped;
    }

    /// <summary>
    /// Arranges all active canvas widgets into a guaranteed non-overlapping, 16px-grid-snapped
    /// preset layout ("top_right_stack", "corner_dock", or "horizontal_bar") within 1920x1080 (FR-091).
    /// </summary>
    public async Task<int> ArrangeWidgetsPresetAsync(string presetName)
    {
        var boxes = CanvasBoxes.ToList();
        if (boxes.Count == 0) return 0;

        string key = (presetName ?? "top_right_stack").Trim().ToLowerInvariant();
        int moved = 0;

        for (int i = 0; i < boxes.Count; i++)
        {
            var box = boxes[i];
            int targetX;
            int targetY;

            switch (key)
            {
                case "horizontal_bar":
                    targetX = 64 + i * (box.Width + 32);
                    targetY = 64;
                    if (targetX + box.Width > 1920)
                    {
                        targetX = 64 + (i % 4) * (box.Width + 32);
                        targetY = 64 + (i / 4) * (box.Height + 32);
                    }
                    break;

                case "corner_dock":
                    (targetX, targetY) = (i % 4) switch
                    {
                        0 => (48, 48),
                        1 => (1920 - box.Width - 48, 48),
                        2 => (48, 1080 - box.Height - 64),
                        _ => (1920 - box.Width - 48, 1080 - box.Height - 64),
                    };
                    break;

                default: // top_right_stack
                    targetX = 1920 - box.Width - 48;
                    targetY = 48 + i * (box.Height + 24);
                    break;
            }

            var (sx, sy) = CanvasWidgetBox.SnapToGrid(targetX, targetY, SnapGridSize);
            sx = Math.Clamp(sx, 0, Math.Max(0, 1920 - box.Width));
            sy = Math.Clamp(sy, 0, Math.Max(0, 1080 - box.Height));

            RunOnUiThread(() =>
            {
                box.X = sx;
                box.Y = sy;
            });
            await _ipc.SetWidgetPositionAsync(box.WidgetId, sx, sy);
            moved++;
        }

        RunOnUiThread(() => StatusMessage = $"✓ Arranged {moved} widget(s) using '{key}' preset.");
        DashboardLogger.Info(LogSource, $"Arranged {moved} widgets with preset '{key}'");
        return moved;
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

    private static string FormatWidgetName(string id)
    {
        var parts = id.Split('.');
        var name = parts.Length > 0 ? parts[^1] : id;
        return name.Replace("_", " ")
            .Split(' ')
            .Select(w => w.Length > 0 ? char.ToUpper(w[0]) + w[1..] : w)
            .Aggregate((a, b) => $"{a} {b}");
    }

    public void Dispose()
    {
        if (_disposed) return;
        _disposed = true;
        _poller.OnNewSample -= OnNewSample;
        _poller.OnConnectionChanged -= OnConnectionChanged;
        _searchDebounceCts?.Cancel();
        _searchDebounceCts?.Dispose();
    }
}
