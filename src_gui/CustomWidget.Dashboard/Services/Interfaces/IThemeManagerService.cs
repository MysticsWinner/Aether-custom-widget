// Copyright (c) Aether Platform. Licensed under the MIT License.

using System;
using System.Collections.Generic;
using CustomWidget.Dashboard.Models;
using Microsoft.UI.Xaml;

namespace CustomWidget.Dashboard.Services.Interfaces;

/// <summary>
/// Represents a single color token difference between two registered themes (FR-082).
/// </summary>
public sealed record ThemeTokenDifference(string TokenKey, string ValueA, string ValueB);

/// <summary>
/// Interface-isolated dynamic theme manager for Aether Studio.
/// Supports 9 built-in WCAG-verified themes, custom directory auto-loading, live accent overrides,
/// font scaling, theme diffing, and runtime JSON import/export.
/// </summary>
public interface IThemeManagerService
{
    string ActiveThemeId { get; }
    AetherThemeDefinition ActiveTheme { get; }
    IReadOnlyList<AetherThemeDefinition> AvailableThemes { get; }

    string? ActiveAccentOverride => null;
    double FontScale => 1.0;

    event Action<AetherThemeDefinition>? OnThemeChanged;

    bool RegisterTheme(AetherThemeDefinition theme, out List<string> validationErrors);
    bool RegisterThemeFromJson(string json, out List<string> validationErrors);
    string? ExportThemeJson(string themeId);
    AetherThemeDefinition? GetTheme(string themeId);
    bool ApplyTheme(string themeId, FrameworkElement? rootElement = null);
    string CycleNextTheme(FrameworkElement? rootElement = null);
    double GetPrimaryContrastRatio(string themeId);
    bool ValidateThemeReadability(string themeId, out double primaryOnCardRatio, out double primaryOnSurfaceRatio);

    // FR-079: Custom theme folder persistence & discovery
    int LoadCustomThemesFromDirectory(string? directory = null) => 0;
    string? SaveCustomThemeToDisk(AetherThemeDefinition theme, string? directory = null) => null;

    // FR-080: Live accent override
    bool ApplyAccentOverride(string hexColor) => false;
    void ResetAccentOverride() { }

    // FR-082: Token diff comparison
    IReadOnlyList<ThemeTokenDifference> CompareThemes(string themeIdA, string themeIdB) => Array.Empty<ThemeTokenDifference>();

    // FR-083: Accessibility font scale multiplier
    double ApplyFontScale(double scale) => 1.0;
}
