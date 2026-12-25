// Copyright (c) Aether Platform. Licensed under the MIT License.

using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using CustomWidget.Dashboard.Models;
using CustomWidget.Dashboard.Services.Interfaces;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Media;
using Windows.UI.ViewManagement;

namespace CustomWidget.Dashboard.Services;

/// <summary>
/// Dynamic, extensible theme engine for Aether Studio.
/// Updates WinUI 3 <see cref="FrameworkElement.RequestedTheme"/> AND mutates shared
/// <see cref="SolidColorBrush"/> resource colors in place so every page (including cached pages)
/// updates instantaneously and remains crisp and readable across Dark, Light, System, Nord,
/// High Contrast, and any custom themes registered at runtime.
/// </summary>
public sealed class ThemeManagerService : IThemeManagerService
{
    private const string LogSource = "ThemeManager";
    private readonly Dictionary<string, AetherThemeDefinition> _registry = new(StringComparer.OrdinalIgnoreCase);
    private readonly List<string> _orderedIds = new();
    private readonly object _lock = new();
    private readonly UISettings? _uiSettings;

    private string _activeThemeId = "dark";
    private AetherThemeDefinition _activeEffectiveTheme;

    public string ActiveThemeId
    {
        get { lock (_lock) return _activeThemeId; }
    }

    public AetherThemeDefinition ActiveTheme
    {
        get { lock (_lock) return _activeEffectiveTheme; }
    }

    public IReadOnlyList<AetherThemeDefinition> AvailableThemes
    {
        get
        {
            lock (_lock)
            {
                return _orderedIds.Select(id => _registry[id]).ToList();
            }
        }
    }

    public event Action<AetherThemeDefinition>? OnThemeChanged;

    public ThemeManagerService()
    {
        RegisterBuiltInThemes();
        _activeEffectiveTheme = _registry["dark"];

        try
        {
            _uiSettings = new UISettings();
        }
        catch (Exception ex)
        {
            DashboardLogger.Debug(LogSource, $"UISettings unavailable in headless environment: {ex.Message}");
        }

        DashboardLogger.Info(LogSource, $"ThemeManagerService initialized with {_orderedIds.Count} built-in themes: {string.Join(", ", _orderedIds)}");
    }

    private void RegisterBuiltInThemes()
    {
        // 1. Aether Midnight Dark (Default)
        RegisterBuiltIn(new AetherThemeDefinition
        {
            Id = "dark",
            DisplayName = "Dark",
            Description = "Aether Midnight Dark glassmorphism palette",
            BaseTheme = "Dark",
            Accent = "#00B4FF",
            AccentMuted = "#2400B4FF",
            Surface = "#141625",
            Card = "#1E2034",
            CardHover = "#272A44",
            CardBorder = "#33FFFFFF",
            ConsoleBackground = "#10121F",
            ConsoleForeground = "#ECEFF4",
            ProgressTrack = "#26FFFFFF",
            Success = "#00E676",
            Warning = "#FFB300",
            Error = "#FF5252",
            BadgeAccentBg = "#2600B4FF",
            BadgeSuccessBg = "#2400E676",
            BadgeWarningBg = "#26FFB300",
            BadgeErrorBg = "#26FF5252",
            Cpu = "#00D4FF",
            Gpu = "#E040FB",
            Ram = "#69F0AE",
            Net = "#FFD740",
            NetSent = "#FF8A65",
            RatingStar = "#FFD700",
            TextPrimary = "#F1F5F9",
            TextSecondary = "#B0BAC9",
            TextDim = "#8896AB",
        });

        // 2. Aether Daylight Light (High-contrast crisp light surfaces & ink)
        RegisterBuiltIn(new AetherThemeDefinition
        {
            Id = "light",
            DisplayName = "Light",
            Description = "Aether Daylight Light high-contrast readable palette",
            BaseTheme = "Light",
            Accent = "#0067C0",
            AccentMuted = "#1A0067C0",
            Surface = "#F3F6FA",
            Card = "#FFFFFF",
            CardHover = "#EDF2F8",
            CardBorder = "#CBD5E1",
            ConsoleBackground = "#F8FAFC",
            ConsoleForeground = "#0F172A",
            ProgressTrack = "#DCE4EE",
            Success = "#0E7A45",
            Warning = "#B45309",
            Error = "#C62828",
            BadgeAccentBg = "#E0F2FE",
            BadgeSuccessBg = "#DCFCE7",
            BadgeWarningBg = "#FEF3C7",
            BadgeErrorBg = "#FEE2E2",
            Cpu = "#0369A1",
            Gpu = "#86198F",
            Ram = "#047857",
            Net = "#B45309",
            NetSent = "#C2410C",
            RatingStar = "#CA8A04",
            TextPrimary = "#0F172A",
            TextSecondary = "#334155",
            TextDim = "#52627A",
        });

        // 3. System (Dynamically follows Windows 11 Light/Dark setting)
        RegisterBuiltIn(new AetherThemeDefinition
        {
            Id = "system",
            DisplayName = "System",
            Description = "Automatically follows Windows 11 Light or Dark theme",
            BaseTheme = "Default",
            Accent = "#0078D4",
            AccentMuted = "#1F0078D4",
            Surface = "#141625",
            Card = "#1E2034",
            CardHover = "#272A44",
            CardBorder = "#33FFFFFF",
            ConsoleBackground = "#10121F",
            ConsoleForeground = "#ECEFF4",
            ProgressTrack = "#26FFFFFF",
            Success = "#00E676",
            Warning = "#FFB300",
            Error = "#FF5252",
            BadgeAccentBg = "#260078D4",
            BadgeSuccessBg = "#2400E676",
            BadgeWarningBg = "#26FFB300",
            BadgeErrorBg = "#26FF5252",
            Cpu = "#00D4FF",
            Gpu = "#E040FB",
            Ram = "#69F0AE",
            Net = "#FFD740",
            NetSent = "#FF8A65",
            RatingStar = "#FFD700",
            TextPrimary = "#F1F5F9",
            TextSecondary = "#B0BAC9",
            TextDim = "#8896AB",
        });

        // 4. Nord Polar Night (Extensible community palette)
        RegisterBuiltIn(new AetherThemeDefinition
        {
            Id = "nord",
            DisplayName = "Nord",
            Description = "Arctic blue-grey Nord Polar Night palette",
            BaseTheme = "Dark",
            Accent = "#88C0D0",
            AccentMuted = "#2488C0D0",
            Surface = "#242933",
            Card = "#2E3440",
            CardHover = "#3B4252",
            CardBorder = "#4C566A",
            ConsoleBackground = "#1F242D",
            ConsoleForeground = "#ECEFF4",
            ProgressTrack = "#434C5E",
            Success = "#A3BE8C",
            Warning = "#EBCB8B",
            Error = "#BF616A",
            BadgeAccentBg = "#2B88C0D0",
            BadgeSuccessBg = "#2BA3BE8C",
            BadgeWarningBg = "#2BEBCB8B",
            BadgeErrorBg = "#2BBF616A",
            Cpu = "#88C0D0",
            Gpu = "#B48EAD",
            Ram = "#A3BE8C",
            Net = "#EBCB8B",
            NetSent = "#D08770",
            RatingStar = "#EBCB8B",
            TextPrimary = "#ECEFF4",
            TextSecondary = "#D8DEE9",
            TextDim = "#A5B1C2",
        });

        // 5. High Contrast Accessibility (WCAG AAA >= 7:1)
        RegisterBuiltIn(new AetherThemeDefinition
        {
            Id = "high_contrast",
            DisplayName = "High Contrast",
            Description = "WCAG AAA high-contrast accessibility palette",
            BaseTheme = "Dark",
            Accent = "#38BDF8",
            AccentMuted = "#3338BDF8",
            Surface = "#000000",
            Card = "#0A0A0A",
            CardHover = "#1A1A1A",
            CardBorder = "#FFFFFF",
            ConsoleBackground = "#000000",
            ConsoleForeground = "#FFFFFF",
            ProgressTrack = "#333333",
            Success = "#4ADE80",
            Warning = "#FACC15",
            Error = "#FF6B6B",
            BadgeAccentBg = "#1E3A5F",
            BadgeSuccessBg = "#14532D",
            BadgeWarningBg = "#713F12",
            BadgeErrorBg = "#7F1D1D",
            Cpu = "#38BDF8",
            Gpu = "#F472B6",
            Ram = "#4ADE80",
            Net = "#FACC15",
            NetSent = "#FB923C",
            RatingStar = "#FDE047",
            TextPrimary = "#FFFFFF",
            TextSecondary = "#E5E7EB",
            TextDim = "#CBD5E1",
        });
    }

    private void RegisterBuiltIn(AetherThemeDefinition theme)
    {
        _registry[theme.Id] = theme;
        if (!_orderedIds.Contains(theme.Id, StringComparer.OrdinalIgnoreCase))
            _orderedIds.Add(theme.Id);
    }

    public bool RegisterTheme(AetherThemeDefinition theme, out List<string> validationErrors)
    {
        if (theme is null)
        {
            validationErrors = new List<string> { "Theme definition must not be null." };
            return false;
        }

        if (!theme.TryValidate(out validationErrors))
        {
            DashboardLogger.Warn(LogSource, $"Rejected invalid theme '{theme.Id}': {string.Join("; ", validationErrors)}");
            return false;
        }

        lock (_lock)
        {
            string normalizedId = theme.Id.Trim().ToLowerInvariant();
            var normalized = theme with { Id = normalizedId };
            _registry[normalizedId] = normalized;
            if (!_orderedIds.Contains(normalizedId, StringComparer.OrdinalIgnoreCase))
                _orderedIds.Add(normalizedId);
        }

        DashboardLogger.Info(LogSource, $"Registered theme '{theme.Id}' ({theme.DisplayName}, base={theme.BaseTheme})");
        return true;
    }

    public bool RegisterThemeFromJson(string json, out List<string> validationErrors)
    {
        validationErrors = new List<string>();
        if (string.IsNullOrWhiteSpace(json))
        {
            validationErrors.Add("Theme JSON must not be empty.");
            return false;
        }

        try
        {
            var theme = JsonSerializer.Deserialize<AetherThemeDefinition>(json);
            if (theme is null)
            {
                validationErrors.Add("Deserialized theme JSON was null.");
                return false;
            }
            return RegisterTheme(theme, out validationErrors);
        }
        catch (Exception ex)
        {
            validationErrors.Add($"Invalid theme JSON: {ex.Message}");
            DashboardLogger.Warn(LogSource, $"Failed to parse custom theme JSON: {ex.Message}");
            return false;
        }
    }

    public string? ExportThemeJson(string themeId)
    {
        var theme = GetTheme(themeId);
        if (theme is null) return null;
        return JsonSerializer.Serialize(theme, new JsonSerializerOptions { WriteIndented = true });
    }

    public AetherThemeDefinition? GetTheme(string themeId)
    {
        if (string.IsNullOrWhiteSpace(themeId)) return null;
        lock (_lock)
        {
            return _registry.TryGetValue(themeId.Trim(), out var def) ? def : null;
        }
    }

    /// <summary>
    /// Resolves effective palette — when <paramref name="themeId"/> is "system", inspects Windows
    /// system background luminance to select Light or Dark palette automatically.
    /// </summary>
    public AetherThemeDefinition ResolveEffectivePalette(string themeId)
    {
        string key = string.IsNullOrWhiteSpace(themeId) ? "dark" : themeId.Trim().ToLowerInvariant();
        if (key == "system")
        {
            bool systemIsLight = DetectWindowsSystemLightMode();
            return GetTheme(systemIsLight ? "light" : "dark") ?? _registry["dark"];
        }

        return GetTheme(key) ?? _registry["dark"];
    }

    private bool DetectWindowsSystemLightMode()
    {
        try
        {
            if (_uiSettings is not null)
            {
                var bg = _uiSettings.GetColorValue(UIColorType.Background);
                // Perceived brightness > 128 indicates Light mode
                int brightness = (bg.R * 299 + bg.G * 587 + bg.B * 114) / 1000;
                return brightness > 128;
            }
        }
        catch (Exception ex)
        {
            DashboardLogger.Debug(LogSource, $"System theme detection fallback to Dark: {ex.Message}");
        }
        return false;
    }

    public bool ApplyTheme(string themeId, FrameworkElement? rootElement = null)
    {
        if (string.IsNullOrWhiteSpace(themeId)) return false;

        string key = themeId.Trim().ToLowerInvariant();
        AetherThemeDefinition? registered;
        AetherThemeDefinition effective;

        lock (_lock)
        {
            if (!_registry.TryGetValue(key, out registered))
            {
                DashboardLogger.Warn(LogSource, $"Unknown theme '{themeId}' — falling back to 'dark'");
                return false;
            }

            _activeThemeId = registered.Id;
            effective = ResolveEffectivePalette(registered.Id);
            _activeEffectiveTheme = effective;
        }

        // 1. Update WinUI 3 native control polarity on root element
        if (rootElement is not null)
        {
            try
            {
                rootElement.RequestedTheme = key == "system"
                    ? effective.RequestedElementTheme
                    : registered.RequestedElementTheme;
            }
            catch (Exception ex)
            {
                DashboardLogger.Warn(LogSource, $"Failed to set RequestedTheme on rootElement: {ex.Message}");
            }
        }

        // 2. Mutate shared SolidColorBrush colors in Application.Current.Resources in place
        ApplyBrushesToApplicationResources(effective);

        DashboardLogger.Info(LogSource, $"Applied theme '{registered.Id}' (effective='{effective.Id}', base={effective.BaseTheme})");
        OnThemeChanged?.Invoke(effective);
        return true;
    }

    public string CycleNextTheme(FrameworkElement? rootElement = null)
    {
        string nextId;
        lock (_lock)
        {
            int idx = _orderedIds.FindIndex(id => id.Equals(_activeThemeId, StringComparison.OrdinalIgnoreCase));
            nextId = _orderedIds[(idx + 1) % _orderedIds.Count];
        }

        ApplyTheme(nextId, rootElement);
        return nextId;
    }

    public double GetPrimaryContrastRatio(string themeId)
    {
        var palette = ResolveEffectivePalette(themeId);
        return AetherThemeDefinition.ComputeContrastRatio(palette.TextPrimary, palette.Card);
    }

    public bool ValidateThemeReadability(string themeId, out double primaryOnCardRatio, out double primaryOnSurfaceRatio)
    {
        var palette = ResolveEffectivePalette(themeId);
        primaryOnCardRatio = AetherThemeDefinition.ComputeContrastRatio(palette.TextPrimary, palette.Card);
        primaryOnSurfaceRatio = AetherThemeDefinition.ComputeContrastRatio(palette.TextPrimary, palette.Surface);
        double minThreshold = palette.Id.Equals("high_contrast", StringComparison.OrdinalIgnoreCase) ? 7.0 : 4.5;
        return primaryOnCardRatio >= minThreshold && primaryOnSurfaceRatio >= minThreshold;
    }

    private static void ApplyBrushesToApplicationResources(AetherThemeDefinition palette)
    {
        try
        {
            var app = Application.Current;
            if (app?.Resources is null) return;

            var brushMap = palette.ToBrushResourceMap();
            foreach (var (resourceKey, hex) in brushMap)
            {
                if (!AetherThemeDefinition.TryParseHexColor(hex, out var color))
                    continue;

                if (app.Resources.TryGetValue(resourceKey, out var existing) && existing is SolidColorBrush existingBrush)
                {
                    existingBrush.Color = color;
                }
                else
                {
                    app.Resources[resourceKey] = new SolidColorBrush(color);
                }
            }
        }
        catch (Exception ex)
        {
            // Headless unit test runs have no Application.Current dispatcher
            DashboardLogger.Debug(LogSource, $"Skipped XAML Application.Resources mutation (headless/non-UI context): {ex.Message}");
        }
    }
}
