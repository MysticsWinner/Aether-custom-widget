// Copyright (c) Aether Platform. Licensed under the MIT License.

using System;
using CustomWidget.Dashboard.Services;
using CustomWidget.Dashboard.ViewModels;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace CustomWidget.Dashboard.Pages;

/// <summary>
/// Performance page — real-time hardware telemetry charts backed by LiveChartsCore.
/// Cached page lifecycle restarts refresh timer cleanly on return navigation (FR-040).
/// </summary>
public sealed partial class PerformancePage : Page
{
    private const string LogSource = "PerformancePage";
    private readonly PerformanceViewModel _vm;
    private readonly DispatcherTimer _refreshTimer;

    public PerformancePage()
    {
        this.InitializeComponent();
        _vm = App.Services.GetRequiredService<PerformanceViewModel>();

        // Bind chart series and axes
        CpuChart.Series = _vm.CpuSeries;
        CpuChart.YAxes = _vm.PercentYAxes;
        CpuChart.XAxes = _vm.HiddenXAxes;

        GpuChart.Series = _vm.GpuSeries;
        GpuChart.YAxes = _vm.PercentYAxes;
        GpuChart.XAxes = _vm.HiddenXAxes;

        RamChart.Series = _vm.RamSeries;
        RamChart.YAxes = _vm.RamYAxes;
        RamChart.XAxes = _vm.HiddenXAxes;

        NetChart.Series = _vm.NetSeries;
        NetChart.YAxes = _vm.NetYAxes;
        NetChart.XAxes = _vm.HiddenXAxes;

        // Update stat labels
        _refreshTimer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(500) };
        _refreshTimer.Tick += RefreshStats;

        this.Loaded += (_, _) =>
        {
            RefreshStats(null, EventArgs.Empty);
            if (!_refreshTimer.IsEnabled)
                _refreshTimer.Start();
            DashboardLogger.Debug(LogSource, "PerformancePage loaded & timer started");
        };

        this.Unloaded += (_, _) =>
        {
            _refreshTimer.Stop();
            DashboardLogger.Debug(LogSource, "PerformancePage unloaded & timer paused");
        };

        DashboardLogger.Debug(LogSource, "PerformancePage constructed");
    }

    private void RefreshStats(object? sender, object e)
    {
        CpuCurrentText.Text = _vm.CpuCurrent;
        CpuPeakText.Text = $"Peak: {_vm.CpuPeak}";
        CpuAvgText.Text = $"Avg: {_vm.CpuAverage}";

        GpuCurrentText.Text = _vm.GpuCurrent;
        GpuPeakText.Text = $"Peak: {_vm.GpuPeak}";
        GpuAvgText.Text = $"Avg: {_vm.GpuAverage}";

        RamCurrentText.Text = _vm.RamCurrent;
        RamPeakText.Text = $"Peak: {_vm.RamPeak}";
        RamTotalText.Text = $"Total: {_vm.RamTotal}";

        NetRecvText.Text = $"↓ {_vm.NetRecvCurrent}";
        NetSentText.Text = $"↑ {_vm.NetSentCurrent}";
        CaptureStatusText.Text = _vm.CaptureStatusText;
        PauseBtn.Content = _vm.IsCapturePaused ? "▶ Resume" : "⏸ Pause";
    }

    private void PauseBtn_Click(object sender, RoutedEventArgs e)
    {
        _vm.TogglePauseCapture();
        RefreshStats(null, EventArgs.Empty);
    }

    private void ClearBtn_Click(object sender, RoutedEventArgs e)
    {
        _vm.ClearHistory();
        RefreshStats(null, EventArgs.Empty);
    }

    private void ExportCsvBtn_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            string csv = _vm.ExportTelemetryCsv();
            string path = System.IO.Path.Combine(AppContext.BaseDirectory, $"aether_telemetry_{DateTime.Now:yyyyMMdd_HHmmss}.csv");
            string tmp = path + ".tmp";
            System.IO.File.WriteAllText(tmp, csv);
            System.IO.File.Move(tmp, path, overwrite: true);
            CaptureStatusText.Text = $"✓ Exported CSV to '{System.IO.Path.GetFileName(path)}'.";
            DashboardLogger.Info(LogSource, $"Exported performance telemetry CSV to '{path}'");
        }
        catch (Exception ex)
        {
            CaptureStatusText.Text = $"✗ CSV export failed: {ex.Message}";
            DashboardLogger.Error(LogSource, "Failed to export performance telemetry CSV", ex);
        }
    }
}
