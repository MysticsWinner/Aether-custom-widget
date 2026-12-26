// Copyright (c) Aether Platform. Licensed under the MIT License.

using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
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
/// ViewModel for the Settings page — dynamic theme selection, polling, engine preferences,
/// GC policy, and atomic settings persistence with JSON export/import.
/// </summary>
public partial class SettingsViewModel : ObservableObject
{
    private const string LogSource = "SettingsViewModel";
    private readonly IAetherIpcService _ipc;
    private readonly ITelemetryPollerService _poller;
    private readonly IMemoryManagerService? _memoryManager;
    private readonly IThemeManagerService _themeManager;
    private readonly string _settingsFilePath;
    private bool _suppressSave;

    [ObservableProperty] private int _selectedThemeIndex;
    [ObservableProperty] private string _selectedThemeId = "dark";
    [ObservableProperty] private string _themeContrastSummary = "";
    [ObservableProperty] private int _pollingIntervalMs = 500;
    [ObservableProperty] private bool _autoStartEngine = false;
    [ObservableProperty] private bool _cloudSyncEnabled = false;
    [ObservableProperty] private bool _aiFeaturesEnabled = false;
    [ObservableProperty] private bool _devModeEnabled = false;
    [ObservableProperty] private bool _aggressiveGcEnabled = false;
    [ObservableProperty] private bool _reduceMotionEnabled = false;
    [ObservableProperty] private bool _largeTextEnabled = false;
    [ObservableProperty] private string _customAccentHex = "";
    [ObservableProperty] private string _engineVersion = "—";
    [ObservableProperty] private string _statusMessage = "";

    public IReadOnlyList<AetherThemeDefinition> AvailableThemes => _themeManager.AvailableThemes;
    public string[] ThemeOptions => _themeManager.AvailableThemes.Select(t => t.DisplayName).ToArray();

    public SettingsViewModel(
        IAetherIpcService ipc,
        ITelemetryPollerService poller,
        IMemoryManagerService? memoryManager = null,
        IThemeManagerService? themeManager = null,
        string? settingsFilePath = null)
    {
        _ipc = ipc;
        _poller = poller;
        _memoryManager = memoryManager;
        _themeManager = themeManager ?? new ThemeManagerService();
        _settingsFilePath = settingsFilePath ?? Path.Combine(AppContext.BaseDirectory, "settings.json");

        if (_memoryManager != null)
        {
            _suppressSave = true;
            DevModeEnabled = _memoryManager.IsDevelopmentMode;
            AggressiveGcEnabled = _memoryManager.IsAggressiveGcEnabled;
        }

        _suppressSave = true;
        LoadSettings();
        SyncThemeIndexFromId(SelectedThemeId);
        UpdateThemeContrastSummary();
        _suppressSave = false;

        RefreshEngineVersion();
        DashboardLogger.Debug(LogSource, $"SettingsViewModel initialized (theme={SelectedThemeId}, pollMs={PollingIntervalMs}, devMode={DevModeEnabled})");
    }

    public void RefreshEngineVersion()
    {
        EngineVersion = string.IsNullOrEmpty(_ipc.LastEngineVersion)
            ? "—"
            : $"v{_ipc.LastEngineVersion}";
    }

    public void SyncFromActiveTheme()
    {
        _suppressSave = true;
        SelectedThemeId = _themeManager.ActiveThemeId;
        SyncThemeIndexFromId(SelectedThemeId);
        UpdateThemeContrastSummary();
        _suppressSave = false;
    }

    private void SyncThemeIndexFromId(string themeId)
    {
        var themes = _themeManager.AvailableThemes;
        int targetIdx = 0;
        for (int i = 0; i < themes.Count; i++)
        {
            if (themes[i].Id.Equals(themeId, StringComparison.OrdinalIgnoreCase))
            {
                targetIdx = i;
                break;
            }
        }
        bool prev = _suppressSave;
        _suppressSave = true;
        SelectedThemeIndex = targetIdx;
        _suppressSave = prev;
    }

    private void UpdateThemeContrastSummary()
    {
        bool passes = _themeManager.ValidateThemeReadability(SelectedThemeId, out double cardRatio, out double surfaceRatio);
        ThemeContrastSummary = $"WCAG 2.1 Contrast: {cardRatio:F1}:1 (card) / {surfaceRatio:F1}:1 (surface) — {(passes ? "AA/AAA Readable ✓" : "Low Contrast")}";
    }

    private void LoadSettings()
    {
        try
        {
            if (File.Exists(_settingsFilePath))
            {
                string json = File.ReadAllText(_settingsFilePath);
                var dict = JsonSerializer.Deserialize<Dictionary<string, string>>(json);
                if (dict != null)
                {
                    if (dict.TryGetValue(nameof(SelectedThemeId), out var themeIdStr) && !string.IsNullOrWhiteSpace(themeIdStr) && _themeManager.GetTheme(themeIdStr) is not null)
                    {
                        SelectedThemeId = themeIdStr.Trim().ToLowerInvariant();
                    }
                    else if (dict.TryGetValue(nameof(SelectedThemeIndex), out var themeStr) && int.TryParse(themeStr, out var themeVal))
                    {
                        var themes = _themeManager.AvailableThemes;
                        if (themeVal >= 0 && themeVal < themes.Count)
                            SelectedThemeId = themes[themeVal].Id;
                    }
                    if (dict.TryGetValue(nameof(PollingIntervalMs), out var pollStr) && int.TryParse(pollStr, out var pollVal))
                        PollingIntervalMs = Math.Clamp(pollVal, 100, 5000);
                    if (dict.TryGetValue(nameof(AutoStartEngine), out var autoStr) && bool.TryParse(autoStr, out var autoVal))
                        AutoStartEngine = autoVal;
                    if (dict.TryGetValue(nameof(CloudSyncEnabled), out var cloudStr) && bool.TryParse(cloudStr, out var cloudVal))
                        CloudSyncEnabled = cloudVal;
                    if (dict.TryGetValue(nameof(AiFeaturesEnabled), out var aiStr) && bool.TryParse(aiStr, out var aiVal))
                        AiFeaturesEnabled = aiVal;
                    if (dict.TryGetValue(nameof(DevModeEnabled), out var devStr) && bool.TryParse(devStr, out var devVal))
                    {
                        DevModeEnabled = devVal;
                        if (_memoryManager != null) _memoryManager.IsDevelopmentMode = devVal;
                    }
                    if (dict.TryGetValue(nameof(AggressiveGcEnabled), out var aggStr) && bool.TryParse(aggStr, out var aggVal))
                    {
                        AggressiveGcEnabled = aggVal;
                        if (_memoryManager != null) _memoryManager.IsAggressiveGcEnabled = aggVal;
                    }
                }
            }
        }
        catch (Exception ex)
        {
            DashboardLogger.Warn(LogSource, $"Failed to load settings from '{_settingsFilePath}' — recovering with defaults: {ex.Message}");
            SelectedThemeId = "dark";
        }
    }

    private void SaveSettings()
    {
        if (_suppressSave) return;

        try
        {
            var dict = new Dictionary<string, string>();
            if (File.Exists(_settingsFilePath))
            {
                try
                {
                    string existingJson = File.ReadAllText(_settingsFilePath);
                    var existingDict = JsonSerializer.Deserialize<Dictionary<string, string>>(existingJson);
                    if (existingDict != null)
                    {
                        foreach (var kvp in existingDict)
                            dict[kvp.Key] = kvp.Value;
                    }
                }
                catch (Exception ex)
                {
                    DashboardLogger.Warn(LogSource, $"Failed to read existing settings before atomic save: {ex.Message}");
                }
            }

            dict[nameof(SelectedThemeId)] = SelectedThemeId;
            dict[nameof(SelectedThemeIndex)] = SelectedThemeIndex.ToString();
            dict[nameof(PollingIntervalMs)] = PollingIntervalMs.ToString();
            dict[nameof(AutoStartEngine)] = AutoStartEngine.ToString();
            dict[nameof(CloudSyncEnabled)] = CloudSyncEnabled.ToString();
            dict[nameof(AiFeaturesEnabled)] = AiFeaturesEnabled.ToString();
            dict[nameof(DevModeEnabled)] = DevModeEnabled.ToString();
            dict[nameof(AggressiveGcEnabled)] = AggressiveGcEnabled.ToString();
            dict[nameof(ReduceMotionEnabled)] = ReduceMotionEnabled.ToString();
            dict[nameof(LargeTextEnabled)] = LargeTextEnabled.ToString();
            if (!string.IsNullOrWhiteSpace(CustomAccentHex))
                dict[nameof(CustomAccentHex)] = CustomAccentHex;

            string json = JsonSerializer.Serialize(dict, new JsonSerializerOptions { WriteIndented = true });
            string dir = Path.GetDirectoryName(_settingsFilePath) ?? AppContext.BaseDirectory;
            Directory.CreateDirectory(dir);
            string tmpPath = _settingsFilePath + ".tmp";
            File.WriteAllText(tmpPath, json);
            File.Move(tmpPath, _settingsFilePath, overwrite: true);

            DashboardLogger.Debug(LogSource, $"Settings atomically saved to '{_settingsFilePath}' ({dict.Count} keys)");
        }
        catch (Exception ex)
        {
            DashboardLogger.Error(LogSource, $"Failed to save settings to '{_settingsFilePath}'", ex);
        }
    }

    /// <summary>
    /// Exports current dashboard settings as formatted JSON (FR-066).
    /// </summary>
    public string ExportSettingsJson()
    {
        var dict = new Dictionary<string, string>
        {
            [nameof(SelectedThemeId)] = SelectedThemeId,
            [nameof(SelectedThemeIndex)] = SelectedThemeIndex.ToString(),
            [nameof(PollingIntervalMs)] = PollingIntervalMs.ToString(),
            [nameof(AutoStartEngine)] = AutoStartEngine.ToString(),
            [nameof(CloudSyncEnabled)] = CloudSyncEnabled.ToString(),
            [nameof(AiFeaturesEnabled)] = AiFeaturesEnabled.ToString(),
            [nameof(DevModeEnabled)] = DevModeEnabled.ToString(),
            [nameof(AggressiveGcEnabled)] = AggressiveGcEnabled.ToString(),
        };
        return JsonSerializer.Serialize(dict, new JsonSerializerOptions { WriteIndented = true });
    }

    /// <summary>
    /// Validates and imports dashboard settings from JSON, persisting atomically (FR-066).
    /// </summary>
    public bool ImportSettingsJson(string json)
    {
        if (string.IsNullOrWhiteSpace(json))
        {
            StatusMessage = "✗ Settings JSON cannot be empty.";
            return false;
        }

        try
        {
            var dict = JsonSerializer.Deserialize<Dictionary<string, string>>(json);
            if (dict is null || dict.Count == 0)
            {
                StatusMessage = "✗ Settings JSON contained no valid entries.";
                return false;
            }

            _suppressSave = true;
            if (dict.TryGetValue(nameof(SelectedThemeId), out var tid) && _themeManager.GetTheme(tid) is not null)
            {
                SelectedThemeId = tid.Trim().ToLowerInvariant();
                SyncThemeIndexFromId(SelectedThemeId);
            }
            if (dict.TryGetValue(nameof(PollingIntervalMs), out var pollStr) && int.TryParse(pollStr, out var pollVal))
                PollingIntervalMs = Math.Clamp(pollVal, 100, 5000);
            if (dict.TryGetValue(nameof(AutoStartEngine), out var autoStr) && bool.TryParse(autoStr, out var autoVal))
                AutoStartEngine = autoVal;
            if (dict.TryGetValue(nameof(CloudSyncEnabled), out var cloudStr) && bool.TryParse(cloudStr, out var cloudVal))
                CloudSyncEnabled = cloudVal;
            if (dict.TryGetValue(nameof(AiFeaturesEnabled), out var aiStr) && bool.TryParse(aiStr, out var aiVal))
                AiFeaturesEnabled = aiVal;
            if (dict.TryGetValue(nameof(DevModeEnabled), out var devStr) && bool.TryParse(devStr, out var devVal))
                DevModeEnabled = devVal;
            if (dict.TryGetValue(nameof(AggressiveGcEnabled), out var aggStr) && bool.TryParse(aggStr, out var aggVal))
                AggressiveGcEnabled = aggVal;
            _suppressSave = false;

            SaveSettings();
            _ = ApplyThemeAsync(SelectedThemeId);
            StatusMessage = $"✓ Imported {dict.Count} settings successfully.";
            DashboardLogger.Info(LogSource, $"Imported {dict.Count} settings from JSON");
            return true;
        }
        catch (Exception ex)
        {
            _suppressSave = false;
            StatusMessage = $"✗ Invalid settings JSON: {ex.Message}";
            DashboardLogger.Warn(LogSource, $"ImportSettingsJson failed: {ex.Message}");
            return false;
        }
    }

    partial void OnDevModeEnabledChanged(bool value)
    {
        if (_memoryManager != null) _memoryManager.IsDevelopmentMode = value;
        SaveSettings();
        if (!_suppressSave)
        {
            _ = _ipc.SendRawCommandAsync($"{{\"SetGarbageCollectionPolicy\":{{\"dev_mode\":{value.ToString().ToLowerInvariant()},\"aggressive\":{AggressiveGcEnabled.ToString().ToLowerInvariant()},\"interval_secs\":{(value ? 15 : 300)}}}}}");
        }
    }

    partial void OnAggressiveGcEnabledChanged(bool value)
    {
        if (_memoryManager != null) _memoryManager.IsAggressiveGcEnabled = value;
        SaveSettings();
        if (!_suppressSave)
        {
            _ = _ipc.SendRawCommandAsync($"{{\"SetGarbageCollectionPolicy\":{{\"dev_mode\":{DevModeEnabled.ToString().ToLowerInvariant()},\"aggressive\":{value.ToString().ToLowerInvariant()},\"interval_secs\":{(DevModeEnabled ? 15 : 300)}}}}}");
        }
    }

    partial void OnSelectedThemeIndexChanged(int value)
    {
        var themes = _themeManager.AvailableThemes;
        if (value < 0 || value >= themes.Count) return;

        string targetId = themes[value].Id;
        if (!string.Equals(SelectedThemeId, targetId, StringComparison.OrdinalIgnoreCase))
        {
            SelectedThemeId = targetId;
        }
        else if (!_suppressSave)
        {
            SaveSettings();
            _ = ApplyThemeAsync(targetId);
        }
    }

    partial void OnSelectedThemeIdChanged(string value)
    {
        if (string.IsNullOrWhiteSpace(value)) return;
        SyncThemeIndexFromId(value);
        UpdateThemeContrastSummary();
        if (!_suppressSave)
        {
            SaveSettings();
            _ = ApplyThemeAsync(value);
        }
    }

    partial void OnPollingIntervalMsChanged(int value)
    {
        _poller.PollIntervalMs = Math.Clamp(value, 100, 5000);
        SaveSettings();
    }

    partial void OnAutoStartEngineChanged(bool value) => SaveSettings();
    partial void OnCloudSyncEnabledChanged(bool value) => SaveSettings();
    partial void OnAiFeaturesEnabledChanged(bool value) => SaveSettings();

    partial void OnReduceMotionEnabledChanged(bool value)
    {
        SaveSettings();
        if (!_suppressSave)
            _ = SyncAccessibilityModeAsync();
    }

    partial void OnLargeTextEnabledChanged(bool value)
    {
        _themeManager.ApplyFontScale(value ? 1.20 : 1.0);
        SaveSettings();
        if (!_suppressSave)
            _ = SyncAccessibilityModeAsync();
    }

    public async Task SyncAccessibilityModeAsync()
    {
        var payload = JsonSerializer.Serialize(new
        {
            SetAccessibilityMode = new
            {
                high_contrast = SelectedThemeId.Equals("high_contrast", StringComparison.OrdinalIgnoreCase),
                reduce_motion = ReduceMotionEnabled,
                reduce_transparency = false,
                large_text = LargeTextEnabled
            }
        });
        await _ipc.SendRawCommandAsync(payload);
        DashboardLogger.Info(LogSource, $"Synced accessibility mode (reduceMotion={ReduceMotionEnabled}, largeText={LargeTextEnabled})");
    }

    /// <summary>
    /// Applies a live custom accent color override via <see cref="IThemeManagerService"/> (FR-080).
    /// </summary>
    public bool ApplyCustomAccent(string hexColor)
    {
        if (_themeManager.ApplyAccentOverride(hexColor))
        {
            CustomAccentHex = _themeManager.ActiveTheme.Accent;
            SaveSettings();
            StatusMessage = $"✓ Accent color updated to {CustomAccentHex}.";
            return true;
        }
        StatusMessage = $"✗ Invalid hex color '{hexColor}' (use #RRGGBB).";
        return false;
    }

    public void ResetCustomAccent()
    {
        _themeManager.ResetAccentOverride();
        CustomAccentHex = "";
        SaveSettings();
        StatusMessage = "✓ Restored default theme accent color.";
    }

    public string? ExportActiveThemeJson() => _themeManager.ExportThemeJson(SelectedThemeId);

    public bool ImportCustomThemeJson(string json, out List<string> errors)
    {
        bool ok = _themeManager.RegisterThemeFromJson(json, out errors);
        StatusMessage = ok
            ? "✓ Custom theme imported and registered!"
            : $"✗ Theme import failed: {string.Join("; ", errors)}";
        return ok;
    }

    public async Task ApplyThemeAsync(string themeId)
    {
        try
        {
            FrameworkElement? root = null;
            MainWindow? mainWin = null;
            try
            {
                if (App.Current?.MainWindow is MainWindow window)
                {
                    mainWin = window;
                    root = window.Content as FrameworkElement;
                }
            }
            catch
            {
                // Headless test run
            }

            if (mainWin is not null)
            {
                mainWin.ApplyThemeById(themeId);
            }
            else
            {
                _themeManager.ApplyTheme(themeId, root);
            }

            var resolved = _themeManager.GetTheme(themeId) ?? _themeManager.ActiveTheme;
            string ipcMode = resolved.RequestedElementTheme switch
            {
                ElementTheme.Light => "light",
                ElementTheme.Default => "system",
                _ => "dark",
            };

            await _ipc.SetThemeModeAsync(ipcMode);
            UpdateThemeContrastSummary();
            StatusMessage = $"✓ Theme updated to '{resolved.DisplayName}'.";
            DashboardLogger.Info(LogSource, $"Theme applied: id='{resolved.Id}', display='{resolved.DisplayName}', ipcMode='{ipcMode}'");
        }
        catch (Exception ex)
        {
            StatusMessage = $"Failed to set theme: {ex.Message}";
            DashboardLogger.Error(LogSource, $"ApplyThemeAsync failed for '{themeId}'", ex);
        }
    }

    [RelayCommand]
    private void ResetDefaults()
    {
        SelectedThemeId = "dark";
        SelectedThemeIndex = 0;
        PollingIntervalMs = 500;
        AutoStartEngine = false;
        CloudSyncEnabled = false;
        AiFeaturesEnabled = false;
        DevModeEnabled = false;
        AggressiveGcEnabled = false;
        StatusMessage = "Settings reset to defaults.";
        SaveSettings();
        _ = ApplyThemeAsync("dark");
        DashboardLogger.Info(LogSource, "All settings reset to defaults");
    }
}
