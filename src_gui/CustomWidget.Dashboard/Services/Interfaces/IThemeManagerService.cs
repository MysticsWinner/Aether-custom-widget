// Copyright (c) Aether Platform. Licensed under the MIT License.

using System;
using System.Collections.Generic;
using CustomWidget.Dashboard.Models;
using Microsoft.UI.Xaml;

namespace CustomWidget.Dashboard.Services.Interfaces;

/// <summary>
/// Interface-isolated dynamic theme manager for Aether Studio.
/// Supports built-in Dark, Light, System, Nord, and High Contrast themes as well as
/// runtime registration of custom palettes via code or JSON.
/// </summary>
public interface IThemeManagerService
{
    /// <summary>
    /// Currently active theme identifier (e.g., "dark", "light", "system", "nord", "high_contrast").
    /// </summary>
    string ActiveThemeId { get; }

    /// <summary>
    /// Effective resolved theme palette (if ActiveThemeId is "system", returns the resolved Light or Dark palette).
    /// </summary>
    AetherThemeDefinition ActiveTheme { get; }

    /// <summary>
    /// Ordered read-only list of all registered theme definitions available in Settings and quick switchers.
    /// </summary>
    IReadOnlyList<AetherThemeDefinition> AvailableThemes { get; }

    /// <summary>
    /// Fired whenever the active theme changes, delivering the resolved effective palette.
    /// </summary>
    event Action<AetherThemeDefinition>? OnThemeChanged;

    /// <summary>
    /// Registers or updates a theme definition in the runtime registry.
    /// Returns false if validation fails (e.g., invalid hex color).
    /// </summary>
    bool RegisterTheme(AetherThemeDefinition theme, out List<string> validationErrors);

    /// <summary>
    /// Parses, validates, and registers a theme from a JSON string.
    /// </summary>
    bool RegisterThemeFromJson(string json, out List<string> validationErrors);

    /// <summary>
    /// Exports a registered theme definition to indented JSON.
    /// </summary>
    string? ExportThemeJson(string themeId);

    /// <summary>
    /// Resolves a theme by ID (returns null if unknown).
    /// </summary>
    AetherThemeDefinition? GetTheme(string themeId);

    /// <summary>
    /// Applies a theme by ID, mutating live WinUI 3 <c>SolidColorBrush</c> resources and
    /// updating <paramref name="rootElement"/>'s <see cref="FrameworkElement.RequestedTheme"/> when supplied.
    /// </summary>
    bool ApplyTheme(string themeId, FrameworkElement? rootElement = null);

    /// <summary>
    /// Cycles to the next registered theme and applies it.
    /// </summary>
    string CycleNextTheme(FrameworkElement? rootElement = null);

    /// <summary>
    /// Computes the primary text-on-card WCAG 2.1 contrast ratio for the specified theme.
    /// </summary>
    double GetPrimaryContrastRatio(string themeId);

    /// <summary>
    /// Validates that a theme passes WCAG 2.1 AA readability thresholds (primary text >= 4.5:1 on card &amp; surface).
    /// </summary>
    bool ValidateThemeReadability(string themeId, out double primaryOnCardRatio, out double primaryOnSurfaceRatio);
}
