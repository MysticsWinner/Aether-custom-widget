using System.Collections.ObjectModel;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using CustomWidget.Dashboard.Models;
using CustomWidget.Dashboard.Services;
using CustomWidget.Dashboard.Services.Interfaces;

namespace CustomWidget.Dashboard.ViewModels;

/// <summary>
/// ViewModel for the Diagnostics page — live log viewer, IPC console, and error inspector.
/// </summary>
public partial class DiagnosticsViewModel : ObservableObject
{
    private const string LogSource = "DiagnosticsViewModel";
    private readonly ILogCollectorService _logCollector;
    private readonly IAetherIpcService _ipc;
    private readonly IMemoryManagerService? _memoryManager;
    private readonly IResidueCleanupService? _residueCleanup;

    [ObservableProperty] private string _commandText = "\"GetStatus\"";
    [ObservableProperty] private string _responseText = "";
    [ObservableProperty] private bool _isBusy;
    [ObservableProperty] private string _selectedLogLevel = "All";
    [ObservableProperty] private string _searchFilter = "";
    [ObservableProperty] private int _warnCount;
    [ObservableProperty] private int _errorCount;
    [ObservableProperty] private string _errorBadgeText = "";
    [ObservableProperty] private bool _isDevelopmentMode;
    [ObservableProperty] private bool _isAggressiveGc;
    [ObservableProperty] private string _gcStatusMessage = "GC ready";
    [ObservableProperty] private string _residueStatusMessage = "Not yet audited";
    [ObservableProperty] private bool _isRecordingEvents;
    [ObservableProperty] private int _recordedEventCount;
    [ObservableProperty] private string _prometheusMetricsText = "";

    public string IpcTelemetrySummary =>
        $"IPC Requests: {_ipc.TotalRequests:N0} | Failed: {_ipc.FailedRequests:N0} | Avg Latency: {_ipc.AverageLatencyMs:F1} ms | Logs: {DashboardLogger.TotalLinesLogged:N0}";

    /// <summary>
    /// All log entries (unfiltered). Bound to the log viewer ListView.
    /// </summary>
    public ObservableCollection<LogEntry> AllEntries => _logCollector.Logs;

    /// <summary>
    /// Filtered log entries matching <see cref="SelectedLogLevel"/> and <see cref="SearchFilter"/>.
    /// </summary>
    public ObservableCollection<LogEntry> FilteredEntries { get; } = new();

    /// <summary>
    /// Chronological history of IPC commands sent from the diagnostics console.
    /// </summary>
    public ObservableCollection<string> CommandHistory { get; } = new();

    /// <summary>
    /// Available log level filter options.
    /// </summary>
    public string[] LogLevels { get; } = ["All", "TRACE", "DEBUG", "INFO", "WARN", "ERROR"];

    public DiagnosticsViewModel(
        ILogCollectorService logCollector,
        IAetherIpcService ipc,
        IMemoryManagerService? memoryManager = null,
        IResidueCleanupService? residueCleanup = null)
    {
        _logCollector = logCollector;
        _ipc = ipc;
        _memoryManager = memoryManager;
        _residueCleanup = residueCleanup;

        if (_memoryManager != null)
        {
            _isDevelopmentMode = _memoryManager.IsDevelopmentMode;
            _isAggressiveGc = _memoryManager.IsAggressiveGcEnabled;
        }

        _logCollector.OnNewLog += OnNewLogEntry;
        ApplyLogFilter();
        DashboardLogger.Debug(LogSource, $"DiagnosticsViewModel initialized (DevMode={IsDevelopmentMode}, AggressiveGC={IsAggressiveGc})");
    }

    partial void OnSelectedLogLevelChanged(string value) => ApplyLogFilter();

    partial void OnSearchFilterChanged(string value) => ApplyLogFilter();

    private void OnNewLogEntry(LogEntry entry)
    {
        WarnCount = _logCollector.WarnCount;
        ErrorCount = _logCollector.ErrorCount;
        ErrorBadgeText = (WarnCount + ErrorCount) > 0
            ? $"{WarnCount + ErrorCount}"
            : "";
        ApplyLogFilter();
    }

    /// <summary>
    /// Recomputes <see cref="FilteredEntries"/> using <see cref="SelectedLogLevel"/> and <see cref="SearchFilter"/>.
    /// </summary>
    [RelayCommand]
    public void ApplyLogFilter()
    {
        FilteredEntries.Clear();
        bool filterLevel = !string.IsNullOrWhiteSpace(SelectedLogLevel)
            && !SelectedLogLevel.Equals("All", StringComparison.OrdinalIgnoreCase);
        bool filterText = !string.IsNullOrWhiteSpace(SearchFilter);

        foreach (var entry in AllEntries)
        {
            if (filterLevel && !entry.Level.Equals(SelectedLogLevel, StringComparison.OrdinalIgnoreCase))
                continue;

            if (filterText
                && !entry.Message.Contains(SearchFilter, StringComparison.OrdinalIgnoreCase)
                && !entry.Target.Contains(SearchFilter, StringComparison.OrdinalIgnoreCase)
                && !entry.Level.Contains(SearchFilter, StringComparison.OrdinalIgnoreCase))
                continue;

            FilteredEntries.Add(entry);
        }
    }

    /// <summary>
    /// Sends the raw JSON command from the IPC console text box to the engine.
    /// </summary>
    [RelayCommand]
    private async Task SendCommandAsync()
    {
        if (string.IsNullOrWhiteSpace(CommandText)) return;

        string trimmed = CommandText.Trim();
        if (CommandHistory.Count == 0 || CommandHistory[^1] != trimmed)
        {
            CommandHistory.Add(trimmed);
        }

        IsBusy = true;
        ResponseText = "Sending...";
        try
        {
            string response = await _ipc.SendRawCommandAsync(CommandText.Trim());
            DashboardLogger.Info(LogSource, $"IPC console: sent '{CommandText.Trim().Truncate(80)}', received {response.Length} chars");

            // Pretty-print the JSON response
            try
            {
                var parsed = System.Text.Json.JsonDocument.Parse(response);
                ResponseText = System.Text.Json.JsonSerializer.Serialize(
                    parsed, new System.Text.Json.JsonSerializerOptions { WriteIndented = true });
            }
            catch
            {
                ResponseText = response;
            }

            // Log the IPC exchange
            _logCollector.AddManualEntry("INFO", "ipc_console",
                $"Sent: {CommandText.Trim()} → {response.Truncate(200)}");
        }
        catch (Exception ex)
        {
            ResponseText = $"Error: {ex.Message}";
            _logCollector.AddManualEntry("ERROR", "ipc_console", ex.Message);
        }
        finally
        {
            IsBusy = false;
        }
    }

    [RelayCommand]
    private void ClearLogs()
    {
        _logCollector.Clear();
        WarnCount = 0;
        ErrorCount = 0;
        ErrorBadgeText = "";
        ApplyLogFilter();
        DashboardLogger.Info(LogSource, "Logs cleared from diagnostics view");
    }

    /// <summary>
    /// Executes immediate garbage collection across the dashboard process and instructs core_engine to collect.
    /// </summary>
    [RelayCommand]
    private async Task CollectGarbageAsync()
    {
        IsBusy = true;
        GcStatusMessage = "Running GC pass...";
        try
        {
            if (_memoryManager != null)
            {
                _memoryManager.OptimizeMemory(aggressive: true, compactLoh: true);
                var stats = _memoryManager.GetLastStats();
                string engineResp = await _memoryManager.TriggerEngineGarbageCollectionAsync(aggressive: true, trimWorkingSet: true);
                GcStatusMessage = $"Reclaimed {stats.ReclaimedBytes / 1024}KB in GUI. Engine GC: {engineResp.Truncate(60)}";
                DashboardLogger.Info(LogSource, $"Manual GC completed: {GcStatusMessage}");
            }
            else
            {
                GC.Collect(2, GCCollectionMode.Forced, true, true);
                GC.WaitForPendingFinalizers();
                GcStatusMessage = "Direct GC completed";
            }
        }
        catch (Exception ex)
        {
            GcStatusMessage = $"GC error: {ex.Message}";
            DashboardLogger.Warn(LogSource, "GC failed", ex);
        }
        finally
        {
            IsBusy = false;
        }
    }

    /// <summary>
    /// Toggles development mode garbage collection policy.
    /// </summary>
    [RelayCommand]
    private async Task ToggleDevModeAsync()
    {
        IsDevelopmentMode = !IsDevelopmentMode;
        if (_memoryManager != null)
        {
            _memoryManager.IsDevelopmentMode = IsDevelopmentMode;
            // Inform engine daemon of updated policy
            string cmd = $"{{\"SetGarbageCollectionPolicy\":{{\"dev_mode\":{IsDevelopmentMode.ToString().ToLowerInvariant()},\"aggressive\":{IsAggressiveGc.ToString().ToLowerInvariant()},\"interval_secs\":{(IsDevelopmentMode ? 15 : 300)}}}}}";
            await _ipc.SendRawCommandAsync(cmd);
        }
        GcStatusMessage = $"Dev mode {(IsDevelopmentMode ? "enabled (15s GC)" : "disabled (5min GC)")}";
    }

    /// <summary>
    /// Toggles aggressive garbage collection flag.
    /// </summary>
    [RelayCommand]
    private async Task ToggleAggressiveGcAsync()
    {
        IsAggressiveGc = !IsAggressiveGc;
        if (_memoryManager != null)
        {
            _memoryManager.IsAggressiveGcEnabled = IsAggressiveGc;
            string cmd = $"{{\"SetGarbageCollectionPolicy\":{{\"dev_mode\":{IsDevelopmentMode.ToString().ToLowerInvariant()},\"aggressive\":{IsAggressiveGc.ToString().ToLowerInvariant()},\"interval_secs\":{(IsDevelopmentMode ? 15 : 300)}}}}}";
            await _ipc.SendRawCommandAsync(cmd);
        }
        GcStatusMessage = $"Aggressive GC {(IsAggressiveGc ? "active" : "inactive")}";
    }

    /// <summary>
    /// Runs a workspace &amp; runtime temporary residue cleanup pass (FR-072, FR-074).
    /// </summary>
    public ResidueAuditReport RunResidueCleanup()
    {
        var cleaner = _residueCleanup ?? new ResidueCleanupService();
        var report = cleaner.CleanStaleArtifacts();
        ResidueStatusMessage = report.IsClean
            ? $"✓ Clean ({report.RemovedFiles.Count} stale file(s) removed across {report.ScannedDirectories.Count} dir(s) in {report.ElapsedMs}ms)"
            : $"⚠ {report.RemainingTemporaryFiles.Count} temporary file(s) remain locked";
        DashboardLogger.Info(LogSource, $"Manual residue cleanup: {ResidueStatusMessage}");
        return report;
    }

    /// <summary>
    /// Starts live engine event recording via IPC (FR-095).
    /// </summary>
    public async Task<bool> StartEventRecordingAsync()
    {
        string resp = await _ipc.StartRecordingAsync();
        bool ok = resp.Contains("\"recording\":true") || resp.Contains("\"recording\": true") || resp.Contains("\"status\":\"ok\"");
        IsRecordingEvents = ok;
        DashboardLogger.Info(LogSource, $"StartEventRecording -> ok={ok}");
        return ok;
    }

    /// <summary>
    /// Stops live engine event recording and queries captured event count (FR-095).
    /// </summary>
    public async Task<int> StopEventRecordingAsync()
    {
        await _ipc.StopRecordingAsync();
        IsRecordingEvents = false;
        string recJson = await _ipc.GetRecordingAsync();
        int count = 0;
        try
        {
            using var doc = System.Text.Json.JsonDocument.Parse(recJson);
            if (doc.RootElement.TryGetProperty("events", out var evArr) && evArr.ValueKind == System.Text.Json.JsonValueKind.Array)
                count = evArr.GetArrayLength();
        }
        catch { /* offline fallback */ }
        RecordedEventCount = count;
        DashboardLogger.Info(LogSource, $"StopEventRecording -> captured={count}");
        return count;
    }

    /// <summary>
    /// Replays captured engine events from sequence number <paramref name="fromSeq"/> (FR-095).
    /// </summary>
    public async Task<int> ReplayEventRecordingAsync(ulong fromSeq = 0)
    {
        string resp = await _ipc.ReplayRecordingAsync(fromSeq);
        try
        {
            using var doc = System.Text.Json.JsonDocument.Parse(resp);
            if (doc.RootElement.TryGetProperty("replayed_count", out var rc) && rc.TryGetInt32(out int val))
                return val;
        }
        catch { }
        return 0;
    }

    /// <summary>
    /// Fetches live Prometheus metrics exposition text from Core Engine (FR-096).
    /// </summary>
    public async Task<string> FetchPrometheusMetricsAsync()
    {
        string resp = await _ipc.GetPrometheusMetricsAsync();
        try
        {
            using var doc = System.Text.Json.JsonDocument.Parse(resp);
            if (doc.RootElement.TryGetProperty("metrics", out var m))
            {
                PrometheusMetricsText = m.GetString() ?? "";
                return PrometheusMetricsText;
            }
        }
        catch { }
        PrometheusMetricsText = resp;
        return PrometheusMetricsText;
    }

    /// <summary>
    /// Exports a redacted, atomic support diagnostic bundle JSON with IPC metrics, residue status,
    /// and recent log entries (FR-094).
    /// </summary>
    public string ExportDiagnosticBundleToFile(string targetDirectory)
    {
        System.IO.Directory.CreateDirectory(targetDirectory);
        var cleaner = _residueCleanup ?? new ResidueCleanupService();
        var residue = cleaner.AuditOnly([targetDirectory]);

        var bundle = new
        {
            generated_utc = DateTime.UtcNow.ToString("O"),
            session_id = DashboardLogger.SessionId,
            os_version = Environment.OSVersion.VersionString,
            ipc_connected = _ipc.IsConnected,
            engine_version = _ipc.LastEngineVersion,
            ipc_total_requests = _ipc.TotalRequests,
            ipc_failed_requests = _ipc.FailedRequests,
            ipc_avg_latency_ms = _ipc.AverageLatencyMs,
            residue_is_clean = residue.IsClean,
            recent_logs_count = AllEntries.Count,
            recent_logs = AllEntries.TakeLast(100).Select(e => $"[{e.Level}] {e.Target}: {e.Message}").ToList(),
        };

        string outPath = System.IO.Path.Combine(targetDirectory, $"aether_support_bundle_{DateTime.UtcNow:yyyyMMdd_HHmmss}.json");
        string tmpPath = outPath + ".tmp";
        string json = System.Text.Json.JsonSerializer.Serialize(bundle, new System.Text.Json.JsonSerializerOptions { WriteIndented = true });
        System.IO.File.WriteAllText(tmpPath, json);
        System.IO.File.Move(tmpPath, outPath, overwrite: true);
        DashboardLogger.Info(LogSource, $"Exported diagnostic support bundle to '{outPath}'");
        return outPath;
    }

    /// <summary>
    /// Returns all log entries as a single string for export.
    /// </summary>
    public string ExportLogsAsText()
    {
        return string.Join(Environment.NewLine,
            AllEntries.Select(e => $"[{e.Timestamp:yyyy-MM-dd HH:mm:ss.fff}] [{e.Level}] {e.Target}: {e.Message}"));
    }

    /// <summary>
    /// Exports currently filtered log entries (see <see cref="FilteredEntries"/>) as formatted text lines.
    /// </summary>
    public string ExportLogsToText()
    {
        return string.Join(Environment.NewLine,
            FilteredEntries.Select(e => $"[{e.Timestamp:yyyy-MM-dd HH:mm:ss.fff}] [{e.Level}] {e.Target}: {e.Message}"));
    }
}


/// <summary>
/// String extension for truncation.
/// </summary>
internal static class StringExtensions
{
    public static string Truncate(this string value, int maxLength)
        => value.Length <= maxLength ? value : value[..maxLength] + "…";
}
