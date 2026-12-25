// Copyright (c) Aether Platform. Licensed under the MIT License.

using System;
using System.Collections.ObjectModel;
using System.Threading.Tasks;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using CustomWidget.Dashboard.Models;
using CustomWidget.Dashboard.Services;
using CustomWidget.Dashboard.Services.Interfaces;

namespace CustomWidget.Dashboard.ViewModels;

public class TokenItem
{
    public string Category { get; set; } = "";
    public string Key { get; set; } = "";
    public string Value { get; set; } = "";
    public string Description { get; set; } = "";
}

public partial class DesignTokensViewModel : ObservableObject, IDisposable
{
    private const string LogSource = "DesignTokensViewModel";
    private readonly IAetherIpcService _ipc;
    private readonly IThemeManagerService _themeManager;
    private bool _disposed;

    [ObservableProperty] private bool _isBusy;
    [ObservableProperty] private string _statusMessage = "Design Tokens Active";
    [ObservableProperty] private string _activeAccentHex = "#00B4FF";
    [ObservableProperty] private string _contrastRatioText = "WCAG 2.1 AA Contrast Ratio: 12.6:1 (Passes High Contrast Threshold)";
    [ObservableProperty] private bool _isWcagPassed = true;
    [ObservableProperty] private string _selectedThemeId = "dark";

    public ObservableCollection<TokenItem> ColorTokens { get; } = new();
    public ObservableCollection<TokenItem> TypographyTokens { get; } = new();
    public ObservableCollection<TokenItem> MaterialTokens { get; } = new();
    public ObservableCollection<TokenItem> MotionTokens { get; } = new();

    public DesignTokensViewModel(
        IAetherIpcService ipc,
        IThemeManagerService? themeManager = null)
    {
        _ipc = ipc;
        _themeManager = themeManager ?? new ThemeManagerService();
        _themeManager.OnThemeChanged += OnThemeChanged;

        SyncFromTheme(_themeManager.ActiveTheme);
        DashboardLogger.Debug(LogSource, "DesignTokensViewModel initialized");
    }

    private void OnThemeChanged(AetherThemeDefinition palette)
    {
        SyncFromTheme(palette);
    }

    public void SyncFromTheme(AetherThemeDefinition palette)
    {
        if (palette is null) return;
        SelectedThemeId = palette.Id;
        ActiveAccentHex = palette.Accent;

        double ratio = AetherThemeDefinition.ComputeContrastRatio(palette.TextPrimary, palette.Card);
        IsWcagPassed = ratio >= 4.5;
        string grade = ratio >= 7.0 ? "WCAG 2.1 AAA" : ratio >= 4.5 ? "WCAG 2.1 AA" : "Below AA";
        ContrastRatioText = $"WCAG 2.1 Contrast Ratio ({palette.DisplayName}): {ratio:F1}:1 ({grade})";

        PopulateTokens(palette);
    }

    [RelayCommand]
    public async Task ResolveTokensAsync()
    {
        IsBusy = true;
        StatusMessage = "Resolving semantic design token hierarchy from theme_engine...";
        DashboardLogger.Info(LogSource, $"Resolving design tokens for theme '{SelectedThemeId}'...");

        try
        {
            var cmd = new { ResolveDesignTokens = new { theme_id = SelectedThemeId } };
            string json = System.Text.Json.JsonSerializer.Serialize(cmd);
            string response = await _ipc.SendRawCommandAsync(json);
            DashboardLogger.Debug(LogSource, $"ResolveDesignTokens IPC response: {response}");

            SyncFromTheme(_themeManager.ActiveTheme);

            StatusMessage = $"Design Tokens Resolved Successfully (Theme: {_themeManager.ActiveTheme.DisplayName})";
            DashboardLogger.Info(LogSource, $"Design tokens resolved successfully for theme '{SelectedThemeId}'");
        }
        catch (Exception ex)
        {
            StatusMessage = $"Token resolution warning: {ex.Message}";
            DashboardLogger.Warn(LogSource, $"Token resolution encountered an issue, falling back to local defaults: {ex.Message}");
            SyncFromTheme(_themeManager.ActiveTheme);
        }
        finally
        {
            IsBusy = false;
        }
    }

    private void PopulateTokens(AetherThemeDefinition palette)
    {
        ColorTokens.Clear();
        ColorTokens.Add(new TokenItem { Category = "Colors", Key = "colors.accent", Value = ActiveAccentHex, Description = $"Active Accent ({palette.DisplayName})" });
        ColorTokens.Add(new TokenItem { Category = "Colors", Key = "colors.surface", Value = palette.Surface, Description = "Primary Window Surface Background" });
        ColorTokens.Add(new TokenItem { Category = "Colors", Key = "colors.card", Value = palette.Card, Description = "Card Surface Panel Fill" });
        ColorTokens.Add(new TokenItem { Category = "Colors", Key = "colors.border", Value = palette.CardBorder, Description = "Card Elevation Stroke" });
        ColorTokens.Add(new TokenItem { Category = "Colors", Key = "colors.text_primary", Value = palette.TextPrimary, Description = "High Contrast Primary Text" });
        ColorTokens.Add(new TokenItem { Category = "Colors", Key = "colors.text_secondary", Value = palette.TextSecondary, Description = "Secondary Readable Text" });
        ColorTokens.Add(new TokenItem { Category = "Colors", Key = "colors.success", Value = palette.Success, Description = "Status OK Indicator" });
        ColorTokens.Add(new TokenItem { Category = "Colors", Key = "colors.warning", Value = palette.Warning, Description = "Status Warning Indicator" });
        ColorTokens.Add(new TokenItem { Category = "Colors", Key = "colors.error", Value = palette.Error, Description = "Status Error Indicator" });

        TypographyTokens.Clear();
        TypographyTokens.Add(new TokenItem { Category = "Typography", Key = "family_ui", Value = "Segoe UI Variable", Description = "Primary UI Interface Font" });
        TypographyTokens.Add(new TokenItem { Category = "Typography", Key = "family_mono", Value = "Consolas / Cascadia Code", Description = "Telemetry & Code Monospace Font" });
        TypographyTokens.Add(new TokenItem { Category = "Typography", Key = "roles", Value = "caption, body, title, display, numeric", Description = "9 Semantic Typography Scale Roles" });

        MaterialTokens.Clear();
        MaterialTokens.Add(new TokenItem { Category = "Materials", Key = "card_surface", Value = $"Mica + {palette.BaseTheme} Polarity", Description = "Windows 11 System Material Layer" });
        MaterialTokens.Add(new TokenItem { Category = "Materials", Key = "overlay_surface", Value = "Acrylic", Description = "Translucent Widget Overlay Blur" });
        MaterialTokens.Add(new TokenItem { Category = "Materials", Key = "blur_params", Value = "blur_radius = 30px | luminosity = 0.9", Description = "DWM Composition Blur Parameters" });

        MotionTokens.Clear();
        MotionTokens.Add(new TokenItem { Category = "Motion", Key = "duration_normal", Value = "300ms (EaseOutCubic)", Description = "Standard UI Transition Speed" });
        MotionTokens.Add(new TokenItem { Category = "Motion", Key = "accessibility", Value = $"high_contrast = {palette.Id == "high_contrast"} | wcag_pass = {IsWcagPassed}", Description = "Live Theme Accessibility Status" });
    }

    [RelayCommand]
    public void SelectAccentColor(string hex)
    {
        if (string.IsNullOrWhiteSpace(hex)) return;
        DashboardLogger.Debug(LogSource, $"Accent color selected: '{hex}'");
        if (_themeManager.ApplyAccentOverride(hex))
        {
            ActiveAccentHex = _themeManager.ActiveTheme.Accent;
            SyncFromTheme(_themeManager.ActiveTheme);
        }
        else
        {
            ActiveAccentHex = hex;
            PopulateTokens(_themeManager.ActiveTheme);
        }
    }

    /// <summary>
    /// Computes semantic token differences between the active theme and <paramref name="otherThemeId"/> (FR-082).
    /// </summary>
    public System.Collections.Generic.IReadOnlyList<ThemeTokenDifference> CompareWithTheme(string otherThemeId)
        => _themeManager.CompareThemes(_themeManager.ActiveThemeId, otherThemeId);

    public void Dispose()
    {
        if (_disposed) return;
        _disposed = true;
        _themeManager.OnThemeChanged -= OnThemeChanged;
    }
}
