// Copyright (c) Aether Platform. Licensed under the MIT License.

using System;
using System.ComponentModel;
using CustomWidget.Dashboard.Services;
using CustomWidget.Dashboard.ViewModels;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace CustomWidget.Dashboard.Pages;

/// <summary>
/// Services page — engine lifecycle control, live IPC diagnostics, and subsystem health monitoring.
/// Properly restarts its timer and refreshes live IPC state on every return navigation (FR-038..FR-041).
/// </summary>
public sealed partial class ServicesPage : Page
{
    private const string LogSource = "ServicesPage";
    private readonly ServicesViewModel _vm;
    private readonly DispatcherTimer _refreshTimer;
    private readonly PropertyChangedEventHandler _vmChangedHandler;
    private bool _isSubscribed;
    private int _tickCounter;

    public ServicesPage()
    {
        this.InitializeComponent();
        _vm = App.Services.GetRequiredService<ServicesViewModel>();

        SubsystemRepeater.ItemsSource = _vm.Subsystems;
        _vmChangedHandler = (_, _) => RefreshUI(null, EventArgs.Empty);

        _refreshTimer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(1) };
        _refreshTimer.Tick += OnRefreshTick;

        this.Loaded += (_, _) =>
        {
            if (!_isSubscribed)
            {
                _vm.PropertyChanged += _vmChangedHandler;
                _isSubscribed = true;
            }
            _vm.RefreshStatus();
            RefreshUI(null, EventArgs.Empty);
            _ = _vm.RefreshAllAsync();
            if (!_refreshTimer.IsEnabled)
                _refreshTimer.Start();
            DashboardLogger.Debug(LogSource, "ServicesPage loaded & refreshed");
        };

        this.Unloaded += (_, _) =>
        {
            _refreshTimer.Stop();
            if (_isSubscribed)
            {
                _vm.PropertyChanged -= _vmChangedHandler;
                _isSubscribed = false;
            }
            DashboardLogger.Debug(LogSource, "ServicesPage unloaded & timer paused");
        };

        RefreshUI(null, EventArgs.Empty);
        DashboardLogger.Debug(LogSource, "ServicesPage constructed");
    }

    private void OnRefreshTick(object? sender, object e)
    {
        _tickCounter++;
        _vm.RefreshStatus();
        RefreshUI(sender, e);

        // Refresh full diagnostics (uptime, PID, command count) every 3 seconds while running
        if (_vm.IsEngineRunning && (_tickCounter % 3 == 0 || _vm.Subsystems.Count == 0))
        {
            _ = _vm.RefreshAllAsync();
        }
    }

    private void RefreshUI(object? sender, object e)
    {
        if (DispatcherQueue != null && !DispatcherQueue.HasThreadAccess)
        {
            DispatcherQueue.TryEnqueue(() => RefreshUI(sender, e));
            return;
        }

        EngineStatusText.Text = _vm.EngineStatusText;
        EngineOriginText.Text = string.IsNullOrEmpty(_vm.EngineOriginText) ? "" : $"· {_vm.EngineOriginText}";
        EnginePidText.Text = $"PID: {_vm.EnginePidText}";
        EngineUptimeText.Text = $"Uptime: {_vm.EngineUptimeText}";
        EngineVersionBadge.Text = _vm.EngineVersionText;
        IpcStatsText.Text = _vm.IpcStatsText;
        RecoveryStatsText.Text = $"Launch Mode: {_vm.LaunchModeText} | Watchdog: {_vm.WatchdogStatusText} | Quarantined: {_vm.QuarantinedCount}";
        BusyText.Text = _vm.BusyText;
        PingResultText.Text = _vm.PingResult;

        if (Application.Current.Resources.TryGetValue(
            _vm.IsEngineRunning ? "AetherSuccessBrush" : "AetherErrorBrush",
            out var dotBrushObj) && dotBrushObj is SolidColorBrush dotBrush)
        {
            EngineStatusDot.Fill = dotBrush;
        }

        StartBtn.IsEnabled = !_vm.IsEngineRunning && !_vm.IsBusy;
        StopBtn.IsEnabled = _vm.IsEngineRunning && !_vm.IsBusy;
        RestartBtn.IsEnabled = !_vm.IsBusy;
        PingBtn.IsEnabled = !_vm.IsBusy;

        EmptySubsystemText.Visibility = _vm.Subsystems.Count == 0
            ? Visibility.Visible : Visibility.Collapsed;
    }

    private void StartBtn_Click(object sender, RoutedEventArgs e)
    {
        DashboardLogger.Info(LogSource, "Start Engine clicked");
        _ = _vm.StartEngineCommand.ExecuteAsync(null);
    }

    private void StopBtn_Click(object sender, RoutedEventArgs e)
    {
        DashboardLogger.Info(LogSource, "Stop Engine clicked");
        _ = _vm.StopEngineCommand.ExecuteAsync(null);
    }

    private void RestartBtn_Click(object sender, RoutedEventArgs e)
    {
        DashboardLogger.Info(LogSource, "Restart Engine clicked");
        _ = _vm.RestartEngineCommand.ExecuteAsync(null);
    }

    private void PingBtn_Click(object sender, RoutedEventArgs e)
    {
        DashboardLogger.Info(LogSource, "Ping Engine clicked");
        _ = _vm.PingEngineCommand.ExecuteAsync(null);
    }

    private void RefreshBtn_Click(object sender, RoutedEventArgs e)
    {
        DashboardLogger.Info(LogSource, "Manual Services refresh clicked");
        _ = _vm.RefreshAllAsync();
    }
}
