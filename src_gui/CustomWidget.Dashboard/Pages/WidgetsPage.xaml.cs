// Copyright (c) Aether Platform. Licensed under the MIT License.

using System;
using System.Linq;
using CustomWidget.Dashboard.Models;
using CustomWidget.Dashboard.Services;
using CustomWidget.Dashboard.ViewModels;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Windows.Storage.Pickers;

namespace CustomWidget.Dashboard.Pages;

/// <summary>
/// Widgets management page — auto-discovers plugins from folders and provides 1-click loading/unloading,
/// manifest validation, hot-reload, inspector, and per-widget settings (FR-048..FR-055).
/// </summary>
public sealed partial class WidgetsPage : Page
{
    private const string LogSource = "WidgetsPage";
    private readonly WidgetsViewModel _vm;
    private readonly DispatcherTimer _refreshTimer;
    private DateTime _suppressFlyoutHandlersUntil = DateTime.MinValue;

    public WidgetsPage()
    {
        this.InitializeComponent();
        _vm = App.Services.GetRequiredService<WidgetsViewModel>();

        DiscoveredList.ItemsSource = _vm.DiscoveredWidgets;
        RunningList.ItemsSource = _vm.Widgets;
        CanvasBoxList.ItemsSource = _vm.CanvasBoxes;

        _refreshTimer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(1) };
        _refreshTimer.Tick += RefreshUI;

        this.Loaded += (_, _) =>
        {
            _vm.RefreshRunningWidgets();
            RefreshUI(null, EventArgs.Empty);
            if (!_refreshTimer.IsEnabled)
                _refreshTimer.Start();
            if (_vm.DiscoveredWidgets.Count == 0)
            {
                _ = _vm.DiscoverWidgetsAsync();
            }
            DashboardLogger.Debug(LogSource, "WidgetsPage loaded & timer started");
        };

        this.Unloaded += (_, _) =>
        {
            _refreshTimer.Stop();
            DashboardLogger.Debug(LogSource, "WidgetsPage unloaded & timer paused");
        };

        RefreshUI(null, EventArgs.Empty);
        DashboardLogger.Debug(LogSource, "WidgetsPage constructed");
    }

    private void RefreshUI(object? sender, object e)
    {
        StatusText.Text = _vm.StatusMessage;

        DiscoveredEmptyState.Visibility = _vm.DiscoveredWidgets.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
        DiscoveredList.Visibility = _vm.DiscoveredWidgets.Count > 0 ? Visibility.Visible : Visibility.Collapsed;

        RunningEmptyState.Visibility = _vm.Widgets.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
        RunningList.Visibility = _vm.Widgets.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
    }

    private void QuickSettingsFlyout_Opened(object? sender, object e)
    {
        // Guard against initial binding-hydration events firing Slider.ValueChanged / ToggleSwitch.Toggled (FR-052)
        _suppressFlyoutHandlersUntil = DateTime.UtcNow.AddMilliseconds(250);
    }

    private async void DiscoverBtn_Click(object sender, RoutedEventArgs e)
    {
        DashboardLogger.Info(LogSource, "Discover Widgets clicked");
        await _vm.DiscoverWidgetsAsync();
        RefreshUI(null, EventArgs.Empty);
    }

    private void SearchBox_TextChanged(object sender, TextChangedEventArgs e)
    {
        _vm.SearchQuery = SearchBox.Text;
    }

    private async void ToggleLoad_Click(object sender, RoutedEventArgs e)
    {
        if (sender is Button btn && btn.Tag is WidgetInfo widget)
        {
            DashboardLogger.Info(LogSource, $"Toggle widget load clicked for '{widget.Name}' (Loaded={widget.IsLoaded})");
            await _vm.ToggleWidgetLoadCommand.ExecuteAsync(widget);
            RefreshUI(null, EventArgs.Empty);
        }
    }

    private async void LoadBtn_Click(object sender, RoutedEventArgs e)
    {
        DashboardLogger.Info(LogSource, "Load Widget from file picker clicked");
        try
        {
            var picker = new FileOpenPicker();
            picker.FileTypeFilter.Add(".toml");
            picker.SuggestedStartLocation = PickerLocationId.DocumentsLibrary;

            // FR-052 Fix: use public App.Current.MainWindow instead of broken private property reflection
            if (App.Current.MainWindow is Window mainWin)
            {
                var hwnd = WinRT.Interop.WindowNative.GetWindowHandle(mainWin);
                if (hwnd != IntPtr.Zero)
                {
                    WinRT.Interop.InitializeWithWindow.Initialize(picker, hwnd);
                }
            }

            var file = await picker.PickSingleFileAsync();
            if (file is not null)
            {
                DashboardLogger.Info(LogSource, $"Selected widget manifest: {file.Path}");
                await _vm.LoadWidgetCommand.ExecuteAsync(file.Path);
            }
        }
        catch (Exception ex)
        {
            DashboardLogger.Warn(LogSource, $"FileOpenPicker failed or unsupported, falling back to dialog: {ex.Message}");
            var dialog = new ContentDialog
            {
                Title = "Load Widget Manifest",
                Content = new TextBox { PlaceholderText = "Enter full path to widget.toml...", Name = "PathBox" },
                PrimaryButtonText = "Load",
                CloseButtonText = "Cancel",
                XamlRoot = this.XamlRoot,
            };

            if (await dialog.ShowAsync() == ContentDialogResult.Primary)
            {
                var textBox = dialog.Content as TextBox;
                if (!string.IsNullOrWhiteSpace(textBox?.Text))
                {
                    DashboardLogger.Info(LogSource, $"Manual manifest path entered: {textBox.Text}");
                    await _vm.LoadWidgetCommand.ExecuteAsync(textBox.Text);
                }
            }
        }
    }

    private void ReloadBtn_Click(object sender, RoutedEventArgs e)
    {
        DashboardLogger.Info(LogSource, "Reload All clicked");
        _ = _vm.ReloadAllCommand.ExecuteAsync(null);
    }

    private void UnloadBtn_Click(object sender, RoutedEventArgs e)
    {
        if (sender is Button btn && btn.Tag is string widgetId)
        {
            DashboardLogger.Info(LogSource, $"Unload widget clicked: '{widgetId}'");
            _ = _vm.UnloadWidgetCommand.ExecuteAsync(widgetId);
        }
    }

    private void LockBtn_Click(object sender, RoutedEventArgs e)
    {
        if (sender is Button btn && btn.Tag is string widgetId)
        {
            DashboardLogger.Info(LogSource, $"Lock toggle clicked: '{widgetId}'");
            _ = _vm.ToggleWidgetLockCommand.ExecuteAsync(widgetId);
        }
    }

    private void ResetPosBtn_Click(object sender, RoutedEventArgs e)
    {
        if (sender is Button btn && btn.Tag is string widgetId)
        {
            DashboardLogger.Info(LogSource, $"Reset position clicked: '{widgetId}'");
            _ = _vm.ResetWidgetPositionCommand.ExecuteAsync(widgetId);
        }
    }

    private void OpacitySlider_ValueChanged(object sender, RangeBaseValueChangedEventArgs e)
    {
        if (DateTime.UtcNow < _suppressFlyoutHandlersUntil) return;
        if (Math.Abs(e.NewValue - e.OldValue) < 0.001) return;
        if (sender is Slider slider && slider.Tag is string widgetId)
        {
            _ = _vm.SetOpacityCommand.ExecuteAsync((widgetId, e.NewValue));
        }
    }

    private void EnableToggle_Toggled(object sender, RoutedEventArgs e)
    {
        if (DateTime.UtcNow < _suppressFlyoutHandlersUntil) return;
        if (sender is ToggleSwitch ts && ts.Tag is string widgetId)
        {
            var existing = _vm.Widgets.Concat(_vm.DiscoveredWidgets).FirstOrDefault(w => w.Id == widgetId);
            if (existing is not null && existing.Enabled == ts.IsOn) return;
            DashboardLogger.Info(LogSource, $"Enable toggle: '{widgetId}' -> {ts.IsOn}");
            _ = _vm.ToggleEnableDisableCommand.ExecuteAsync(widgetId);
        }
    }

    private void LockToggle_Toggled(object sender, RoutedEventArgs e)
    {
        if (DateTime.UtcNow < _suppressFlyoutHandlersUntil) return;
        if (sender is ToggleSwitch ts && ts.Tag is string widgetId)
        {
            var existing = _vm.Widgets.Concat(_vm.DiscoveredWidgets).FirstOrDefault(w => w.Id == widgetId);
            if (existing is not null && existing.IsLocked == ts.IsOn) return;
            DashboardLogger.Info(LogSource, $"Lock toggle: '{widgetId}' -> {ts.IsOn}");
            _ = _vm.ToggleWidgetLockCommand.ExecuteAsync(widgetId);
        }
    }

    private async void ValidateManifest_Click(object sender, RoutedEventArgs e)
    {
        if (sender is Button btn && btn.Tag is string manifestPath)
        {
            await _vm.ValidateManifestAsync(manifestPath);
            StatusText.Text = _vm.StatusMessage;
        }
    }

    private async void InspectWidget_Click(object sender, RoutedEventArgs e)
    {
        if (sender is Button btn && btn.Tag is string widgetId)
        {
            string report = await _vm.InspectWidgetAsync(widgetId);
            StatusText.Text = _vm.StatusMessage;
            if (!string.IsNullOrWhiteSpace(report))
            {
                var dialog = new ContentDialog
                {
                    Title = $"Widget Inspector — {widgetId}",
                    Content = new ScrollViewer
                    {
                        MaxHeight = 320,
                        Content = new TextBlock
                        {
                            Text = report,
                            FontFamily = new Microsoft.UI.Xaml.Media.FontFamily("Consolas"),
                            FontSize = 12,
                            TextWrapping = TextWrapping.Wrap,
                            IsTextSelectionEnabled = true,
                        }
                    },
                    CloseButtonText = "Close",
                    XamlRoot = this.XamlRoot,
                };
                await dialog.ShowAsync();
            }
        }
    }

    private async void HotReloadWidget_Click(object sender, RoutedEventArgs e)
    {
        if (sender is Button btn && btn.Tag is string widgetId)
        {
            await _vm.HotReloadWidgetAsync(widgetId);
            StatusText.Text = _vm.StatusMessage;
        }
    }

    private void ResetWidgetConfig_Click(object sender, RoutedEventArgs e)
    {
        if (sender is Button btn && btn.Tag is string widgetId)
        {
            DashboardLogger.Info(LogSource, $"Reset widget config: '{widgetId}'");
            _ = _vm.ResetWidgetConfigCommand.ExecuteAsync(widgetId);
        }
    }

    private async void DetailedSettings_Click(object sender, RoutedEventArgs e)
    {
        if (sender is Button btn && btn.Tag is WidgetInfo widget)
        {
            var panel = new StackPanel { Spacing = 12 };
            panel.Children.Add(new TextBlock { Text = $"Widget ID: {widget.Id}", FontWeight = Microsoft.UI.Text.FontWeights.Bold });
            panel.Children.Add(new TextBlock { Text = $"Manifest Path: {widget.ManifestPath}", TextWrapping = TextWrapping.Wrap });
            panel.Children.Add(new TextBlock { Text = $"Update Interval: {widget.UpdateIntervalMs} ms" });
            panel.Children.Add(new TextBlock { Text = $"Target FPS: {widget.TargetFps}" });
            panel.Children.Add(new TextBlock { Text = $"Description: {widget.Description}", TextWrapping = TextWrapping.Wrap });

            var dialog = new ContentDialog
            {
                Title = $"{widget.Name} — Detailed Settings",
                Content = panel,
                CloseButtonText = "Close",
                XamlRoot = this.XamlRoot,
            };

            await dialog.ShowAsync();
        }
    }

    private void SnapGridToggle_Toggled(object sender, RoutedEventArgs e)
    {
        if (sender is ToggleSwitch ts)
        {
            _vm.SnapToGridEnabled = ts.IsOn;
        }
    }

    private void CanvasNudgeLeft_Click(object sender, RoutedEventArgs e) => NudgeCanvasBox(sender, -16, 0);
    private void CanvasNudgeRight_Click(object sender, RoutedEventArgs e) => NudgeCanvasBox(sender, 16, 0);
    private void CanvasNudgeUp_Click(object sender, RoutedEventArgs e) => NudgeCanvasBox(sender, 0, -16);
    private void CanvasNudgeDown_Click(object sender, RoutedEventArgs e) => NudgeCanvasBox(sender, 0, 16);

    private void NudgeCanvasBox(object sender, int dx, int dy)
    {
        if (sender is Button btn && btn.Tag is string widgetId)
        {
            var box = _vm.CanvasBoxes.FirstOrDefault(b => b.WidgetId == widgetId);
            if (box is not null)
            {
                _ = _vm.MoveCanvasWidgetAsync((widgetId, box.X + dx, box.Y + dy));
            }
        }
    }

    private void CanvasExpand_Click(object sender, RoutedEventArgs e)
    {
        if (sender is Button btn && btn.Tag is string widgetId)
        {
            _ = _vm.ResizeCanvasWidgetAsync((widgetId, ResizeHandle.BottomRight, 32, 32));
        }
    }

    private void CanvasShrink_Click(object sender, RoutedEventArgs e)
    {
        if (sender is Button btn && btn.Tag is string widgetId)
        {
            _ = _vm.ResizeCanvasWidgetAsync((widgetId, ResizeHandle.BottomRight, -32, -32));
        }
    }

    private async void LockAllBtn_Click(object sender, RoutedEventArgs e)
    {
        DashboardLogger.Info(LogSource, "Lock All widgets clicked");
        await _vm.LockAllWidgetsAsync();
        StatusText.Text = _vm.StatusMessage;
    }

    private async void UnlockAllBtn_Click(object sender, RoutedEventArgs e)
    {
        DashboardLogger.Info(LogSource, "Unlock All widgets clicked");
        await _vm.UnlockAllWidgetsAsync();
        StatusText.Text = _vm.StatusMessage;
    }

    private async void ResetAllOpacityBtn_Click(object sender, RoutedEventArgs e)
    {
        DashboardLogger.Info(LogSource, "Reset All Opacity clicked");
        await _vm.ResetAllOpacityAsync();
        StatusText.Text = _vm.StatusMessage;
    }

    private async void ArrangePreset_Click(object sender, RoutedEventArgs e)
    {
        if (sender is Button btn && btn.Tag is string preset)
        {
            DashboardLogger.Info(LogSource, $"Arrange layout preset clicked: '{preset}'");
            await _vm.ArrangeWidgetsPresetAsync(preset);
            StatusText.Text = _vm.StatusMessage;
        }
    }
}
