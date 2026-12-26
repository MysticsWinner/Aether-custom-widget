// Copyright (c) Aether Platform. Licensed under the MIT License.

using System;
using System.Collections.Generic;
using System.IO;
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
/// Ships 9 WCAG-verified built-in palettes, auto-loads user <c>*.theme.json</c> files,
/// supports live accent overrides, font-scale accessibility multipliers, and token diffing (FR-028..FR-037, FR-078..FR-083).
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
    private string? _activeAccentOverride;
    private double _fontScale = 1.0;

    public static string DefaultCustomThemesDirectory => Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
        "Aether", "themes");

    public string ActiveThemeId { get { lock (_lock) return _activeThemeId; } }
    public AetherThemeDefinition ActiveTheme { get { lock (_lock) return _activeEffectiveTheme; } }
    public string? ActiveAccentOverride { get { lock (_lock) return _activeAccentOverride; } }
    public double FontScale { get { lock (_lock) return _fontScale; } }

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

        // Auto-load any user custom *.theme.json files cleanly (FR-079)
        LoadCustomThemesFromDirectory();

        DashboardLogger.Info(LogSource, $"ThemeManagerService initialized with {_orderedIds.Count} themes: {string.Join(", ", _orderedIds)}");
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

        // 2. Aether Daylight Light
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

        // 3. System (Follows Windows 11 Light/Dark)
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

        // 4. Nord Polar Night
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

        // 6. Solarized Light (FR-078: Warm low-glare daylight theme)
        RegisterBuiltIn(new AetherThemeDefinition
        {
            Id = "solarized_light",
            DisplayName = "Solarized Light",
            Description = "Warm parchment low-glare daylight developer palette",
            BaseTheme = "Light",
            Accent = "#268BD2",
            AccentMuted = "#1F268BD2",
            Surface = "#EEE8D5",
            Card = "#FDF6E3",
            CardHover = "#F5EED8",
            CardBorder = "#D3CBB7",
            ConsoleBackground = "#F6F0DC",
            ConsoleForeground = "#073642",
            ProgressTrack = "#DDD6C1",
            Success = "#2AA198",
            Warning = "#B58900",
            Error = "#DC322F",
            BadgeAccentBg = "#DCEEFB",
            BadgeSuccessBg = "#D5F2EF",
            BadgeWarningBg = "#F8ECC2",
            BadgeErrorBg = "#FADBD8",
            Cpu = "#268BD2",
            Gpu = "#6C71C4",
            Ram = "#2AA198",
            Net = "#B58900",
            NetSent = "#CB4B16",
            RatingStar = "#B58900",
            TextPrimary = "#073642",
            TextSecondary = "#3B525A",
            TextDim = "#586E75",
        });

        // 7. Solarized Dark (FR-078)
        RegisterBuiltIn(new AetherThemeDefinition
        {
            Id = "solarized_dark",
            DisplayName = "Solarized Dark",
            Description = "Deep teal Solarized Dark precision palette",
            BaseTheme = "Dark",
            Accent = "#2AA198",
            AccentMuted = "#242AA198",
            Surface = "#002B36",
            Card = "#073642",
            CardHover = "#0C4352",
            CardBorder = "#285866",
            ConsoleBackground = "#00212B",
            ConsoleForeground = "#EEE8D5",
            ProgressTrack = "#1B4B58",
            Success = "#859900",
            Warning = "#B58900",
            Error = "#DC322F",
            BadgeAccentBg = "#262AA198",
            BadgeSuccessBg = "#26859900",
            BadgeWarningBg = "#26B58900",
            BadgeErrorBg = "#26DC322F",
            Cpu = "#268BD2",
            Gpu = "#D33682",
            Ram = "#2AA198",
            Net = "#B58900",
            NetSent = "#CB4B16",
            RatingStar = "#E0B938",
            TextPrimary = "#FDF6E3",
            TextSecondary = "#C7C2B2",
            TextDim = "#93A1A1",
        });

        // 8. Catppuccin Mocha (FR-078)
        RegisterBuiltIn(new AetherThemeDefinition
        {
            Id = "catppuccin_mocha",
            DisplayName = "Catppuccin Mocha",
            Description = "Soothing warm pastel dark palette",
            BaseTheme = "Dark",
            Accent = "#89B4FA",
            AccentMuted = "#2489B4FA",
            Surface = "#181825",
            Card = "#1E1E2E",
            CardHover = "#313244",
            CardBorder = "#45475A",
            ConsoleBackground = "#11111B",
            ConsoleForeground = "#CDD6F4",
            ProgressTrack = "#313244",
            Success = "#A6E3A1",
            Warning = "#F9E2AF",
            Error = "#F38BA8",
            BadgeAccentBg = "#2989B4FA",
            BadgeSuccessBg = "#29A6E3A1",
            BadgeWarningBg = "#29F9E2AF",
            BadgeErrorBg = "#29F38BA8",
            Cpu = "#89DCEB",
            Gpu = "#CBA6F7",
            Ram = "#A6E3A1",
            Net = "#F9E2AF",
            NetSent = "#FAB387",
            RatingStar = "#F9E2AF",
            TextPrimary = "#CDD6F4",
            TextSecondary = "#BAC2DE",
            TextDim = "#9399B2",
        });

        // 9. Emerald Forest (FR-078)
        RegisterBuiltIn(new AetherThemeDefinition
        {
            Id = "emerald_forest",
            DisplayName = "Emerald Forest",
            Description = "Deep pine-slate dark studio palette with emerald accents",
            BaseTheme = "Dark",
            Accent = "#34D399",
            AccentMuted = "#2434D399",
            Surface = "#0D1A17",
            Card = "#132622",
            CardHover = "#1B3530",
            CardBorder = "#2A4D45",
            ConsoleBackground = "#091210",
            ConsoleForeground = "#ECFDF5",
            ProgressTrack = "#214039",
            Success = "#4ADE80",
            Warning = "#FBBF24",
            Error = "#F87171",
            BadgeAccentBg = "#2934D399",
            BadgeSuccessBg = "#294ADE80",
            BadgeWarningBg = "#29FBBF24",
            BadgeErrorBg = "#29F87171",
            Cpu = "#2DD4BF",
            Gpu = "#C084FC",
            Ram = "#4ADE80",
            Net = "#FBBF24",
            NetSent = "#FB923C",
            RatingStar = "#FCD34D",
            TextPrimary = "#ECFDF5",
            TextSecondary = "#A7F3D0",
            TextDim = "#79B5A0",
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

    /// <summary>
    /// Scans <paramref name="directory"/> (default <c>%LOCALAPPDATA%\Aether\themes</c>) for
    /// <c>*.theme.json</c> files and registers all valid custom themes (FR-079).
    /// </summary>
    public int LoadCustomThemesFromDirectory(string? directory = null)
    {
        string targetDir = string.IsNullOrWhiteSpace(directory) ? DefaultCustomThemesDirectory : directory;
        if (!Directory.Exists(targetDir)) return 0;

        int loaded = 0;
        try
        {
            foreach (var file in Directory.GetFiles(targetDir, "*.theme.json", SearchOption.TopDirectoryOnly))
            {
                try
                {
                    string json = File.ReadAllText(file);
                    if (RegisterThemeFromJson(json, out var errs))
                    {
                        loaded++;
                    }
                    else
                    {
                        DashboardLogger.Warn(LogSource, $"Skipped invalid custom theme file '{Path.GetFileName(file)}': {string.Join("; ", errs)}");
                    }
                }
                catch (Exception ex)
                {
                    DashboardLogger.Warn(LogSource, $"Failed reading custom theme file '{Path.GetFileName(file)}': {ex.Message}");
                }
            }
        }
        catch (Exception ex)
        {
            DashboardLogger.Warn(LogSource, $"Failed enumerating custom themes directory '{targetDir}': {ex.Message}");
        }

        if (loaded > 0)
            DashboardLogger.Info(LogSource, $"Auto-loaded {loaded} custom theme(s) from '{targetDir}'");
        return loaded;
    }

    /// <summary>
    /// Validates and atomically persists a custom theme to <c>&lt;id&gt;.theme.json</c> (FR-079).
    /// </summary>
    public string? SaveCustomThemeToDisk(AetherThemeDefinition theme, string? directory = null)
    {
        if (!RegisterTheme(theme, out _)) return null;

        string targetDir = string.IsNullOrWhiteSpace(directory) ? DefaultCustomThemesDirectory : directory;
        try
        {
            Directory.CreateDirectory(targetDir);
            string safeId = string.Concat(theme.Id.Trim().ToLowerInvariant().Select(c => char.IsLetterOrDigit(c) || c == '_' || c == '-' ? c : '_'));
            string destPath = Path.Combine(targetDir, $"{safeId}.theme.json");
            string tmpPath = destPath + ".tmp";
            string json = JsonSerializer.Serialize(theme with { Id = safeId }, new JsonSerializerOptions { WriteIndented = true });
            File.WriteAllText(tmpPath, json);
            File.Move(tmpPath, destPath, overwrite: true);
            DashboardLogger.Info(LogSource, $"Saved custom theme '{safeId}' to '{destPath}'");
            return destPath;
        }
        catch (Exception ex)
        {
            DashboardLogger.Error(LogSource, $"Failed saving custom theme '{theme.Id}'", ex);
            return null;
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

    public AetherThemeDefinition ResolveEffectivePalette(string themeId)
    {
        string key = string.IsNullOrWhiteSpace(themeId) ? "dark" : themeId.Trim().ToLowerInvariant();
        AetherThemeDefinition basePalette;
        if (key == "system")
        {
            bool systemIsLight = DetectWindowsSystemLightMode();
            basePalette = GetTheme(systemIsLight ? "light" : "dark") ?? _registry["dark"];
        }
        else
        {
            basePalette = GetTheme(key) ?? _registry["dark"];
        }

        string? accentOverride;
        lock (_lock) accentOverride = _activeAccentOverride;
        if (!string.IsNullOrWhiteSpace(accentOverride) && AetherThemeDefinition.TryParseHexColor(accentOverride, out var c))
        {
            string rgbHex = $"#{c.R:X2}{c.G:X2}{c.B:X2}";
            string mutedHex = $"#24{c.R:X2}{c.G:X2}{c.B:X2}";
            string badgeHex = $"#29{c.R:X2}{c.G:X2}{c.B:X2}";
            return basePalette with
            {
                Accent = rgbHex,
                AccentMuted = mutedHex,
                BadgeAccentBg = badgeHex,
            };
        }

        return basePalette;
    }

    /// <summary>
    /// Applies a live custom accent color override (<c>#RRGGBB</c>) on top of the active theme (FR-080).
    /// </summary>
    public bool ApplyAccentOverride(string hexColor)
    {
        if (!AetherThemeDefinition.TryParseHexColor(hexColor, out var c))
        {
            DashboardLogger.Warn(LogSource, $"Rejected invalid accent override '{hexColor}'");
            return false;
        }

        string normalized = $"#{c.R:X2}{c.G:X2}{c.B:X2}";
        AetherThemeDefinition effective;
        lock (_lock)
        {
            _activeAccentOverride = normalized;
            effective = ResolveEffectivePalette(_activeThemeId);
            _activeEffectiveTheme = effective;
        }

        ApplyBrushesToApplicationResources(effective);
        DashboardLogger.Info(LogSource, $"Applied live accent override '{normalized}' on theme '{_activeThemeId}'");
        OnThemeChanged?.Invoke(effective);
        return true;
    }

    public void ResetAccentOverride()
    {
        AetherThemeDefinition effective;
        lock (_lock)
        {
            _activeAccentOverride = null;
            effective = ResolveEffectivePalette(_activeThemeId);
            _activeEffectiveTheme = effective;
        }

        ApplyBrushesToApplicationResources(effective);
        DashboardLogger.Info(LogSource, $"Reset accent override — restored '{_activeThemeId}' default accent");
        OnThemeChanged?.Invoke(effective);
    }

    /// <summary>
    /// Compares all 25 semantic brush tokens between two registered themes (FR-082).
    /// </summary>
    public IReadOnlyList<ThemeTokenDifference> CompareThemes(string themeIdA, string themeIdB)
    {
        var paletteA = ResolveEffectivePalette(themeIdA).ToBrushResourceMap();
        var paletteB = ResolveEffectivePalette(themeIdB).ToBrushResourceMap();

        var diffs = new List<ThemeTokenDifference>();
        foreach (var key in paletteA.Keys.OrderBy(k => k, StringComparer.Ordinal))
        {
            string valA = paletteA[key];
            string valB = paletteB.TryGetValue(key, out var b) ? b : "";
            if (!string.Equals(valA, valB, StringComparison.OrdinalIgnoreCase))
            {
                diffs.Add(new ThemeTokenDifference(key, valA, valB));
            }
        }
        return diffs;
    }

    /// <summary>
    /// Applies an accessibility font-scale multiplier clamped to <c>[0.85, 1.50]</c> (FR-083).
    /// </summary>
    public double ApplyFontScale(double scale)
    {
        double clamped = Math.Round(Math.Clamp(scale, 0.85, 1.50), 2);
        lock (_lock) _fontScale = clamped;

        try
        {
            var app = Application.Current;
            if (app?.Resources is not null)
            {
                app.Resources["AetherFontSizeCaption"] = Math.Round(12.0 * clamped, 1);
                app.Resources["AetherFontSizeBody"] = Math.Round(14.0 * clamped, 1);
                app.Resources["AetherFontSizeSubtitle"] = Math.Round(18.0 * clamped, 1);
                app.Resources["AetherFontSizeTitle"] = Math.Round(24.0 * clamped, 1);
                app.Resources["AetherFontSizeDisplay"] = Math.Round(36.0 * clamped, 1);
                app.Resources["AetherFontSizeHero"] = Math.Round(48.0 * clamped, 1);
            }
        }
        catch (Exception ex)
        {
            DashboardLogger.Debug(LogSource, $"Skipped XAML font-scale resource update (headless): {ex.Message}");
        }

        DashboardLogger.Info(LogSource, $"Accessibility font scale set to {clamped:F2}x");
        return clamped;
    }

    private bool DetectWindowsSystemLightMode()
    {
        try
        {
            if (_uiSettings is not null)
            {
                var bg = _uiSettings.GetColorValue(UIColorType.Background);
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
            DashboardLogger.Debug(LogSource, $"Skipped XAML Application.Resources mutation (headless/non-UI context): {ex.Message}");
        }
    }
}
