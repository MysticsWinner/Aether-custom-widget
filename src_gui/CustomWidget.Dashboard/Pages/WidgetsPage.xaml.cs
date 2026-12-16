// Copyright (c) Aether Platform. Licensed under the MIT License.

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
/// Widgets management page — auto-discovers plugins from folders and provides 1-click loading/unloading and per-widget settings.
/// </summary>
public sealed partial class WidgetsPage : Page
{
    private const string LogSource = "WidgetsPage";
    private readonly WidgetsViewModel _vm;
    private readonly DispatcherTimer _refreshTimer;

    public WidgetsPage()
    {
        this.InitializeComponent();
        _vm = App.Services.GetRequiredService<WidgetsViewModel>();

        DiscoveredList.ItemsSource = _vm.DiscoveredWidgets;
        RunningList.ItemsSource = _vm.Widgets;
        CanvasBoxList.ItemsSource = _vm.CanvasBoxes;

        _refreshTimer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(1) };
        _refreshTimer.Tick += RefreshUI;
        _refreshTimer.Start();

        this.Unloaded += (_, _) =>
        {
            _refreshTimer.Stop();
            DashboardLogger.Debug(LogSource, "WidgetsPage unloaded");
        };

        DashboardLogger.Debug(LogSource, "WidgetsPage loaded");
    }

    private void RefreshUI(object? sender, object e)
    {
        StatusText.Text = _vm.StatusMessage;

        DiscoveredEmptyState.Visibility = _vm.DiscoveredWidgets.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
        DiscoveredList.Visibility = _vm.DiscoveredWidgets.Count > 0 ? Visibility.Visible : Visibility.Collapsed;

        RunningEmptyState.Visibility = _vm.Widgets.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
        RunningList.Visibility = _vm.Widgets.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
    }

    private async void DiscoverBtn_Click(object sender, RoutedEventArgs e)
    {
        DashboardLogger.Info(LogSource, "Discover Widgets clicked");
        await _vm.DiscoverWidgetsAsync();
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

            var hwnd = WinRT.Interop.WindowNative.GetWindowHandle(App.Current
                .GetType().GetProperty("_mainWindow",
                    System.Reflection.BindingFlags.NonPublic | System.Reflection.BindingFlags.Instance)
                ?.GetValue(App.Current) as Window);

            if (hwnd != IntPtr.Zero)
            {
                WinRT.Interop.InitializeWithWindow.Initialize(picker, hwnd);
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
        if (sender is Slider slider && slider.Tag is string widgetId)
        {
            _ = _vm.SetOpacityCommand.ExecuteAsync((widgetId, e.NewValue));
        }
    }

    private void EnableToggle_Toggled(object sender, RoutedEventArgs e)
    {
        if (sender is ToggleSwitch ts && ts.Tag is string widgetId)
        {
            DashboardLogger.Info(LogSource, $"Enable toggle: '{widgetId}' -> {ts.IsOn}");
            _ = _vm.ToggleEnableDisableCommand.ExecuteAsync(widgetId);
        }
    }

    private void LockToggle_Toggled(object sender, RoutedEventArgs e)
    {
        if (sender is ToggleSwitch ts && ts.Tag is string widgetId)
        {
            DashboardLogger.Info(LogSource, $"Lock toggle: '{widgetId}' -> {ts.IsOn}");
            _ = _vm.ToggleWidgetLockCommand.ExecuteAsync(widgetId);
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
            panel.Children.Add(new TextBlock { Text = $"Manifest Path: {widget.ManifestPath}" });
            panel.Children.Add(new TextBlock { Text = $"Update Interval: {widget.UpdateIntervalMs} ms" });
            panel.Children.Add(new TextBlock { Text = $"Target FPS: {widget.TargetFps}" });
            panel.Children.Add(new TextBlock { Text = $"Description: {widget.Description}" });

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
}
