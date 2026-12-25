// Copyright (c) Aether Platform. Licensed under the MIT License.

using System;
using System.Collections.ObjectModel;
using System.Linq;
using CommunityToolkit.Mvvm.ComponentModel;
using CustomWidget.Dashboard.Models;
using CustomWidget.Dashboard.Services;
using CustomWidget.Dashboard.Services.Interfaces;
using LiveChartsCore;
using LiveChartsCore.Defaults;
using LiveChartsCore.SkiaSharpView;
using LiveChartsCore.SkiaSharpView.Painting;
using SkiaSharp;

namespace CustomWidget.Dashboard.ViewModels;

/// <summary>
/// ViewModel for the Performance page — real-time charts showing CPU, GPU, RAM, and network.
/// Uses LiveChartsCore with rolling 60-second windows backed by real IPC telemetry data and
/// dynamically synchronizes chart axis &amp; stroke colors with <see cref="IThemeManagerService"/>.
/// </summary>
public partial class PerformanceViewModel : ObservableObject, IDisposable
{
    private const string LogSource = "PerformanceViewModel";

    private readonly ITelemetryPollerService _poller;
    private readonly IThemeManagerService? _themeManager;
    private const int MaxPoints = 120; // 60 seconds at 500ms interval
    private bool _disposed;
    private readonly List<TelemetrySample> _capturedSamples = new();

    // ── Observable chart data collections ──
    private readonly ObservableCollection<ObservableValue> _cpuValues = new();
    private readonly ObservableCollection<ObservableValue> _gpuValues = new();
    private readonly ObservableCollection<ObservableValue> _ramValues = new();
    private readonly ObservableCollection<ObservableValue> _netRecvValues = new();
    private readonly ObservableCollection<ObservableValue> _netSentValues = new();

    private readonly LineSeries<ObservableValue> _cpuSeries;
    private readonly LineSeries<ObservableValue> _gpuSeries;
    private readonly LineSeries<ObservableValue> _ramSeries;
    private readonly LineSeries<ObservableValue> _netRecvSeries;
    private readonly LineSeries<ObservableValue> _netSentSeries;

    // ── Summary stats ──
    [ObservableProperty] private string _cpuCurrent = "0.0%";
    [ObservableProperty] private string _cpuPeak = "0.0%";
    [ObservableProperty] private string _cpuAverage = "0.0%";

    [ObservableProperty] private string _gpuCurrent = "0.0%";
    [ObservableProperty] private string _gpuPeak = "0.0%";
    [ObservableProperty] private string _gpuAverage = "0.0%";

    [ObservableProperty] private string _ramCurrent = "0.0 GB";
    [ObservableProperty] private string _ramPeak = "0.0 GB";
    [ObservableProperty] private string _ramTotal = "0.0 GB";

    [ObservableProperty] private string _netRecvCurrent = "0 B/s";
    [ObservableProperty] private string _netSentCurrent = "0 B/s";
    [ObservableProperty] private bool _isCapturePaused;
    [ObservableProperty] private string _captureStatusText = "Live capture active";

    // ── Chart Series (bound to CartesianChart.Series in XAML) ──
    public ISeries[] CpuSeries { get; }
    public ISeries[] GpuSeries { get; }
    public ISeries[] RamSeries { get; }
    public ISeries[] NetSeries { get; }

    // ── Axis configs ──
    public Axis[] PercentYAxes { get; } = [
        new Axis { MinLimit = 0, MaxLimit = 100, Name = "%",
            NamePaint = new SolidColorPaint(SKColors.Gray),
            LabelsPaint = new SolidColorPaint(SKColors.Gray) }
    ];

    public Axis[] RamYAxes { get; } = [
        new Axis { MinLimit = 0, Name = "GB",
            NamePaint = new SolidColorPaint(SKColors.Gray),
            LabelsPaint = new SolidColorPaint(SKColors.Gray) }
    ];

    public Axis[] NetYAxes { get; } = [
        new Axis { MinLimit = 0, Name = "KB/s",
            NamePaint = new SolidColorPaint(SKColors.Gray),
            LabelsPaint = new SolidColorPaint(SKColors.Gray) }
    ];

    public Axis[] HiddenXAxes { get; } = [
        new Axis { IsVisible = false }
    ];

    public PerformanceViewModel(
        ITelemetryPollerService poller,
        IThemeManagerService? themeManager = null)
    {
        _poller = poller;
        _themeManager = themeManager;

        _cpuSeries = CreateLineSeries(_cpuValues, new SKColor(0, 212, 255), "CPU %");
        _gpuSeries = CreateLineSeries(_gpuValues, new SKColor(224, 64, 251), "GPU %");
        _ramSeries = CreateLineSeries(_ramValues, new SKColor(105, 240, 174), "RAM GB");
        _netRecvSeries = CreateLineSeries(_netRecvValues, new SKColor(255, 215, 64), "↓ Recv");
        _netSentSeries = CreateLineSeries(_netSentValues, new SKColor(255, 138, 101), "↑ Sent");

        CpuSeries = [_cpuSeries];
        GpuSeries = [_gpuSeries];
        RamSeries = [_ramSeries];
        NetSeries = [_netRecvSeries, _netSentSeries];

        if (_themeManager is not null)
        {
            ApplyThemePalette(_themeManager.ActiveTheme);
            _themeManager.OnThemeChanged += ApplyThemePalette;
        }

        // Hydrate from existing history so charts aren't blank on initial load
        foreach (var sample in _poller.History)
        {
            OnNewSample(sample);
        }

        _poller.OnNewSample += OnNewSample;
        DashboardLogger.Debug(LogSource, "PerformanceViewModel initialized — subscribed to telemetry & theme events");
    }

    /// <summary>
    /// Updates chart axis labels and series strokes to match the active theme palette (FR-034).
    /// </summary>
    public void ApplyThemePalette(AetherThemeDefinition palette)
    {
        if (palette is null) return;

        var labelColor = ParseSkColor(palette.TextSecondary, SKColors.Gray);
        var labelPaint = new SolidColorPaint(labelColor);

        foreach (var axis in PercentYAxes.Concat(RamYAxes).Concat(NetYAxes))
        {
            axis.NamePaint = labelPaint;
            axis.LabelsPaint = labelPaint;
        }

        UpdateSeriesColor(_cpuSeries, ParseSkColor(palette.Cpu, new SKColor(0, 212, 255)));
        UpdateSeriesColor(_gpuSeries, ParseSkColor(palette.Gpu, new SKColor(224, 64, 251)));
        UpdateSeriesColor(_ramSeries, ParseSkColor(palette.Ram, new SKColor(105, 240, 174)));
        UpdateSeriesColor(_netRecvSeries, ParseSkColor(palette.Net, new SKColor(255, 215, 64)));
        UpdateSeriesColor(_netSentSeries, ParseSkColor(palette.NetSent, new SKColor(255, 138, 101)));
    }

    private static void UpdateSeriesColor(LineSeries<ObservableValue> series, SKColor color)
    {
        series.Stroke = new SolidColorPaint(color, 2);
        series.Fill = new SolidColorPaint(color.WithAlpha(35));
    }

    private static SKColor ParseSkColor(string hex, SKColor fallback)
    {
        return AetherThemeDefinition.TryParseHexColor(hex, out var c)
            ? new SKColor(c.R, c.G, c.B, c.A)
            : fallback;
    }

    private void OnNewSample(TelemetrySample sample)
    {
        if (IsCapturePaused) return;

        _capturedSamples.Add(sample);
        while (_capturedSamples.Count > MaxPoints)
            _capturedSamples.RemoveAt(0);

        AddPoint(_cpuValues, sample.CpuPct);
        AddPoint(_gpuValues, sample.GpuPct);
        AddPoint(_ramValues, sample.MemoryUsedGb);
        AddPoint(_netRecvValues, sample.NetRecvBytesPerSec / 1024.0);
        AddPoint(_netSentValues, sample.NetSentBytesPerSec / 1024.0);

        UpdateCpuStats(sample);
        UpdateGpuStats(sample);
        UpdateRamStats(sample);
        UpdateNetStats(sample);
    }

    /// <summary>
    /// Pauses or resumes live chart capture so spikes can be inspected (FR-088).
    /// </summary>
    public void TogglePauseCapture()
    {
        IsCapturePaused = !IsCapturePaused;
        CaptureStatusText = IsCapturePaused ? "Capture paused" : "Live capture active";
        DashboardLogger.Info(LogSource, $"Performance chart capture: {CaptureStatusText}");
    }

    /// <summary>
    /// Clears rolling chart data points and stats (FR-088).
    /// </summary>
    public void ClearHistory()
    {
        _capturedSamples.Clear();
        _cpuValues.Clear();
        _gpuValues.Clear();
        _ramValues.Clear();
        _netRecvValues.Clear();
        _netSentValues.Clear();
        CpuCurrent = CpuPeak = CpuAverage = "0.0%";
        GpuCurrent = GpuPeak = GpuAverage = "0.0%";
        RamCurrent = RamPeak = "0.0 GB";
        NetRecvCurrent = NetSentCurrent = "0 B/s";
        CaptureStatusText = "History cleared";
    }

    /// <summary>
    /// Formats captured telemetry history as RFC-4180 invariant-culture CSV (FR-087).
    /// </summary>
    public string ExportTelemetryCsv()
    {
        var sb = new System.Text.StringBuilder();
        sb.AppendLine("timestamp_utc,cpu_pct,gpu_pct,memory_used_gb,memory_total_gb,memory_pct,net_recv_bps,net_sent_bps");
        var inv = System.Globalization.CultureInfo.InvariantCulture;
        foreach (var s in _capturedSamples)
        {
            sb.AppendLine(string.Format(
                inv,
                "{0:O},{1:F2},{2:F2},{3:F3},{4:F3},{5:F2},{6},{7}",
                s.Timestamp.ToUniversalTime(),
                s.CpuPct,
                s.GpuPct,
                s.MemoryUsedGb,
                s.MemoryTotalGb,
                s.MemoryPct,
                s.NetRecvBytesPerSec,
                s.NetSentBytesPerSec));
        }
        return sb.ToString();
    }

    private static void AddPoint(ObservableCollection<ObservableValue> values, double newValue)
    {
        values.Add(new ObservableValue(newValue));
        while (values.Count > MaxPoints)
            values.RemoveAt(0);
    }

    private void UpdateCpuStats(TelemetrySample sample)
    {
        CpuCurrent = $"{sample.CpuPct:F1}%";
        float peak = _cpuValues.Count > 0 ? (float)_cpuValues.Max(v => v.Value ?? 0) : 0;
        float avg = _cpuValues.Count > 0 ? (float)_cpuValues.Average(v => v.Value ?? 0) : 0;
        CpuPeak = $"{peak:F1}%";
        CpuAverage = $"{avg:F1}%";
    }

    private void UpdateGpuStats(TelemetrySample sample)
    {
        GpuCurrent = $"{sample.GpuPct:F1}%";
        float peak = _gpuValues.Count > 0 ? (float)_gpuValues.Max(v => v.Value ?? 0) : 0;
        float avg = _gpuValues.Count > 0 ? (float)_gpuValues.Average(v => v.Value ?? 0) : 0;
        GpuPeak = $"{peak:F1}%";
        GpuAverage = $"{avg:F1}%";
    }

    private void UpdateRamStats(TelemetrySample sample)
    {
        RamCurrent = $"{sample.MemoryUsedGb:F1} GB";
        float peak = _ramValues.Count > 0 ? (float)_ramValues.Max(v => v.Value ?? 0) : 0;
        RamPeak = $"{peak:F1} GB";
        RamTotal = $"{sample.MemoryTotalGb:F1} GB";
    }

    private void UpdateNetStats(TelemetrySample sample)
    {
        NetRecvCurrent = FormatBytes(sample.NetRecvBytesPerSec);
        NetSentCurrent = FormatBytes(sample.NetSentBytesPerSec);
    }

    private static string FormatBytes(ulong bytes) => bytes switch
    {
        >= 1_048_576 => $"{bytes / 1_048_576.0:F1} MB/s",
        >= 1_024 => $"{bytes / 1_024.0:F1} KB/s",
        _ => $"{bytes} B/s",
    };

    private static LineSeries<ObservableValue> CreateLineSeries(
        ObservableCollection<ObservableValue> values, SKColor color, string name) => new()
    {
        Values = values,
        Name = name,
        Stroke = new SolidColorPaint(color, 2),
        GeometryStroke = null,
        GeometryFill = null,
        GeometrySize = 0,
        Fill = new SolidColorPaint(color.WithAlpha(35)),
        LineSmoothness = 0.65,
        AnimationsSpeed = TimeSpan.FromMilliseconds(150),
    };

    public void Dispose()
    {
        if (_disposed) return;
        _disposed = true;

        _poller.OnNewSample -= OnNewSample;
        if (_themeManager is not null)
        {
            _themeManager.OnThemeChanged -= ApplyThemePalette;
        }
        DashboardLogger.Debug(LogSource, "PerformanceViewModel disposed — unsubscribed from telemetry & theme events");
    }
}
