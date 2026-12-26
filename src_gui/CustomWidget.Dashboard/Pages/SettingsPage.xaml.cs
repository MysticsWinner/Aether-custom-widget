// Copyright (c) Aether Platform. Licensed under the MIT License.

using System;
using System.IO;
using CustomWidget.Dashboard.Models;
using CustomWidget.Dashboard.Services;
using CustomWidget.Dashboard.ViewModels;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace CustomWidget.Dashboard.Pages;

/// <summary>
/// Settings page — dynamic multi-theme picker, telemetry polling, GC policy, and engine preferences.
/// </summary>
public sealed partial class SettingsPage : Page
{
    private const string LogSource = "SettingsPage";
    private readonly SettingsViewModel _vm;
    private bool _suppressUiEvents;

    public SettingsPage()
    {
        _vm = App.Services.GetRequiredService<SettingsViewModel>();
        this.InitializeComponent();

        PopulateThemeCombo();
        SyncUiFromViewModel();

        _vm.PropertyChanged += (_, args) =>
        {
            if (args.PropertyName == nameof(_vm.StatusMessage))
                StatusText.Text = _vm.StatusMessage;
            else if (args.PropertyName == nameof(_vm.ThemeContrastSummary))
                ThemeContrastText.Text = _vm.ThemeContrastSummary;
            else if (args.PropertyName == nameof(_vm.EngineVersion))
                EngineVersionText.Text = _vm.EngineVersion;
        };

        this.Loaded += (_, _) =>
        {
            _vm.SyncFromActiveTheme();
            _vm.RefreshEngineVersion();
            PopulateThemeCombo();
            SyncUiFromViewModel();
            DashboardLogger.Debug(LogSource, "SettingsPage loaded & synced");
        };

        this.Unloaded += (_, _) => DashboardLogger.Debug(LogSource, "SettingsPage unloaded");
        DashboardLogger.Debug(LogSource, "SettingsPage constructed");
    }

    private void PopulateThemeCombo()
    {
        _suppressUiEvents = true;
        try
        {
            ThemeCombo.Items.Clear();
            foreach (var theme in _vm.AvailableThemes)
            {
                ThemeCombo.Items.Add(new ComboBoxItem
                {
                    Content = theme.DisplayName,
                    Tag = theme.Id,
                });
            }
        }
        finally
        {
            _suppressUiEvents = false;
        }
    }

    private void SyncUiFromViewModel()
    {
        _suppressUiEvents = true;
        try
        {
            if (_vm.SelectedThemeIndex >= 0 && _vm.SelectedThemeIndex < ThemeCombo.Items.Count)
                ThemeCombo.SelectedIndex = _vm.SelectedThemeIndex;

            ThemeContrastText.Text = _vm.ThemeContrastSummary;
            IntervalSlider.Value = _vm.PollingIntervalMs;
            IntervalText.Text = $"{_vm.PollingIntervalMs} ms";
            AutoStartToggle.IsOn = _vm.AutoStartEngine;
            DevModeToggle.IsOn = _vm.DevModeEnabled;
            AggressiveGcToggle.IsOn = _vm.AggressiveGcEnabled;
            LargeTextToggle.IsOn = _vm.LargeTextEnabled;
            ReduceMotionToggle.IsOn = _vm.ReduceMotionEnabled;
            CloudSyncToggle.IsOn = _vm.CloudSyncEnabled;
            AiToggle.IsOn = _vm.AiFeaturesEnabled;
            EngineVersionText.Text = _vm.EngineVersion;
            StatusText.Text = _vm.StatusMessage;
        }
        finally
        {
            _suppressUiEvents = false;
        }
    }

    private void ThemeCombo_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_suppressUiEvents || ThemeCombo.SelectedIndex < 0) return;

        if (ThemeCombo.SelectedItem is ComboBoxItem item && item.Tag is string themeId)
        {
            DashboardLogger.Info(LogSource, $"Theme changed by user to '{themeId}'");
            _vm.SelectedThemeId = themeId;
        }
        else
        {
            _vm.SelectedThemeIndex = ThemeCombo.SelectedIndex;
        }
    }

    private void IntervalSlider_ValueChanged(object sender, Microsoft.UI.Xaml.Controls.Primitives.RangeBaseValueChangedEventArgs e)
    {
        int val = (int)e.NewValue;
        if (IntervalText is not null)
            IntervalText.Text = $"{val} ms";
        if (!_suppressUiEvents)
            _vm.PollingIntervalMs = val;
    }

    private void AutoStartToggle_Toggled(object sender, RoutedEventArgs e)
    {
        if (!_suppressUiEvents)
            _vm.AutoStartEngine = AutoStartToggle.IsOn;
    }

    private void DevModeToggle_Toggled(object sender, RoutedEventArgs e)
    {
        if (!_suppressUiEvents)
            _vm.DevModeEnabled = DevModeToggle.IsOn;
    }

    private void AggressiveGcToggle_Toggled(object sender, RoutedEventArgs e)
    {
        if (!_suppressUiEvents)
            _vm.AggressiveGcEnabled = AggressiveGcToggle.IsOn;
    }

    private void CloudSyncToggle_Toggled(object sender, RoutedEventArgs e)
    {
        if (!_suppressUiEvents)
            _vm.CloudSyncEnabled = CloudSyncToggle.IsOn;
    }

    private void AiToggle_Toggled(object sender, RoutedEventArgs e)
    {
        if (!_suppressUiEvents)
            _vm.AiFeaturesEnabled = AiToggle.IsOn;
    }

    private void LargeTextToggle_Toggled(object sender, RoutedEventArgs e)
    {
        if (!_suppressUiEvents)
            _vm.LargeTextEnabled = LargeTextToggle.IsOn;
    }

    private void ReduceMotionToggle_Toggled(object sender, RoutedEventArgs e)
    {
        if (!_suppressUiEvents)
            _vm.ReduceMotionEnabled = ReduceMotionToggle.IsOn;
    }

    private void AccentPreset_Click(object sender, RoutedEventArgs e)
    {
        if (sender is Button btn && btn.Tag is string hex)
        {
            _vm.ApplyCustomAccent(hex);
            StatusText.Text = _vm.StatusMessage;
        }
    }

    private void ResetAccent_Click(object sender, RoutedEventArgs e)
    {
        _vm.ResetCustomAccent();
        StatusText.Text = _vm.StatusMessage;
    }

    private void ExportThemeBtn_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            string? json = _vm.ExportActiveThemeJson();
            if (string.IsNullOrWhiteSpace(json)) return;
            string exportPath = Path.Combine(AppContext.BaseDirectory, $"aether_theme_{_vm.SelectedThemeId}.theme.json");
            File.WriteAllText(exportPath, json);
            StatusText.Text = $"✓ Exported active theme to '{Path.GetFileName(exportPath)}'.";
            DashboardLogger.Info(LogSource, $"Exported active theme JSON to '{exportPath}'");
        }
        catch (Exception ex)
        {
            StatusText.Text = $"✗ Theme export failed: {ex.Message}";
            DashboardLogger.Error(LogSource, "Failed to export active theme JSON", ex);
        }
    }

    private void ResetBtn_Click(object sender, RoutedEventArgs e)
    {
        _vm.ResetDefaultsCommand.Execute(null);
        SyncUiFromViewModel();
    }

    private void ExportSettingsBtn_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            string exportPath = Path.Combine(AppContext.BaseDirectory, $"aether_settings_export_{DateTime.Now:yyyyMMdd_HHmmss}.json");
            File.WriteAllText(exportPath, _vm.ExportSettingsJson());
            StatusText.Text = $"✓ Exported settings to '{Path.GetFileName(exportPath)}'.";
            DashboardLogger.Info(LogSource, $"Exported settings JSON to '{exportPath}'");
        }
        catch (Exception ex)
        {
            StatusText.Text = $"✗ Export failed: {ex.Message}";
            DashboardLogger.Error(LogSource, "Failed to export settings JSON", ex);
        }
    }
}
