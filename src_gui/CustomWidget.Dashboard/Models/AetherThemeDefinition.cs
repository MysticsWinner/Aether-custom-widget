// Copyright (c) Aether Platform. Licensed under the MIT License.

using System;
using System.Collections.Generic;
using System.Globalization;
using System.Text.Json.Serialization;
using Microsoft.UI.Xaml;
using Windows.UI;

namespace CustomWidget.Dashboard.Models;

/// <summary>
/// Immutable semantic theme palette definition for Aether Studio.
/// Adding a new theme in code or JSON only requires creating an <see cref="AetherThemeDefinition"/>
/// and registering it with <c>IThemeManagerService.RegisterTheme</c>.
/// </summary>
public sealed record AetherThemeDefinition
{
    [JsonPropertyName("id")]
    public required string Id { get; init; }

    [JsonPropertyName("display_name")]
    public required string DisplayName { get; init; }

    [JsonPropertyName("description")]
    public string Description { get; init; } = "";

    /// <summary>
    /// Controls native WinUI 3 control polarity ("Dark", "Light", or "Default" for System).
    /// </summary>
    [JsonPropertyName("base_theme")]
    public string BaseTheme { get; init; } = "Dark";

    // Primary Accent
    [JsonPropertyName("accent")]
    public required string Accent { get; init; }

    [JsonPropertyName("accent_muted")]
    public required string AccentMuted { get; init; }

    // Surface / Background
    [JsonPropertyName("surface")]
    public required string Surface { get; init; }

    [JsonPropertyName("card")]
    public required string Card { get; init; }

    [JsonPropertyName("card_hover")]
    public required string CardHover { get; init; }

    [JsonPropertyName("card_border")]
    public required string CardBorder { get; init; }

    // Code / Log Console
    [JsonPropertyName("console_background")]
    public required string ConsoleBackground { get; init; }

    [JsonPropertyName("console_foreground")]
    public required string ConsoleForeground { get; init; }

    // Progress Track
    [JsonPropertyName("progress_track")]
    public required string ProgressTrack { get; init; }

    // Semantic Status Colors
    [JsonPropertyName("success")]
    public required string Success { get; init; }

    [JsonPropertyName("warning")]
    public required string Warning { get; init; }

    [JsonPropertyName("error")]
    public required string Error { get; init; }

    // Muted Badge Backgrounds (replaces Opacity="0.15/0.2" on Borders so text remains 100% opaque)
    [JsonPropertyName("badge_accent_bg")]
    public required string BadgeAccentBg { get; init; }

    [JsonPropertyName("badge_success_bg")]
    public required string BadgeSuccessBg { get; init; }

    [JsonPropertyName("badge_warning_bg")]
    public required string BadgeWarningBg { get; init; }

    [JsonPropertyName("badge_error_bg")]
    public required string BadgeErrorBg { get; init; }

    // Metric-Specific Colors
    [JsonPropertyName("cpu")]
    public required string Cpu { get; init; }

    [JsonPropertyName("gpu")]
    public required string Gpu { get; init; }

    [JsonPropertyName("ram")]
    public required string Ram { get; init; }

    [JsonPropertyName("net")]
    public required string Net { get; init; }

    [JsonPropertyName("net_sent")]
    public required string NetSent { get; init; }

    [JsonPropertyName("rating_star")]
    public required string RatingStar { get; init; }

    // Text Colors
    [JsonPropertyName("text_primary")]
    public required string TextPrimary { get; init; }

    [JsonPropertyName("text_secondary")]
    public required string TextSecondary { get; init; }

    [JsonPropertyName("text_dim")]
    public required string TextDim { get; init; }

    /// <summary>
    /// Converts <see cref="BaseTheme"/> to WinUI 3 <see cref="ElementTheme"/>.
    /// </summary>
    [JsonIgnore]
    public ElementTheme RequestedElementTheme => BaseTheme.ToLowerInvariant() switch
    {
        "light" => ElementTheme.Light,
        "default" or "system" => ElementTheme.Default,
        _ => ElementTheme.Dark,
    };

    /// <summary>
    /// Returns all resource key → hex color mappings applied to <c>Application.Current.Resources</c>.
    /// </summary>
    public IReadOnlyDictionary<string, string> ToBrushResourceMap() => new Dictionary<string, string>
    {
        ["AetherAccentBrush"] = Accent,
        ["AetherAccentMutedBrush"] = AccentMuted,
        ["AetherSurfaceBrush"] = Surface,
        ["AetherCardBrush"] = Card,
        ["AetherCardHoverBrush"] = CardHover,
        ["AetherBorderBrush"] = CardBorder,
        ["AetherConsoleBgBrush"] = ConsoleBackground,
        ["AetherConsoleFgBrush"] = ConsoleForeground,
        ["AetherProgressTrackBrush"] = ProgressTrack,
        ["AetherSuccessBrush"] = Success,
        ["AetherWarningBrush"] = Warning,
        ["AetherErrorBrush"] = Error,
        ["AetherBadgeAccentBgBrush"] = BadgeAccentBg,
        ["AetherBadgeSuccessBgBrush"] = BadgeSuccessBg,
        ["AetherBadgeWarningBgBrush"] = BadgeWarningBg,
        ["AetherBadgeErrorBgBrush"] = BadgeErrorBg,
        ["AetherCpuBrush"] = Cpu,
        ["AetherGpuBrush"] = Gpu,
        ["AetherRamBrush"] = Ram,
        ["AetherNetBrush"] = Net,
        ["AetherNetSentBrush"] = NetSent,
        ["AetherRatingStarBrush"] = RatingStar,
        ["AetherTextPrimaryBrush"] = TextPrimary,
        ["AetherTextSecondaryBrush"] = TextSecondary,
        ["AetherTextDimBrush"] = TextDim,
    };

    /// <summary>
    /// Validates that <see cref="Id"/>, <see cref="DisplayName"/>, and all hex color tokens are well-formed.
    /// </summary>
    public bool TryValidate(out List<string> errors)
    {
        errors = new List<string>();
        if (string.IsNullOrWhiteSpace(Id))
            errors.Add("Theme Id must not be empty.");
        if (string.IsNullOrWhiteSpace(DisplayName))
            errors.Add("Theme DisplayName must not be empty.");

        foreach (var (key, hex) in ToBrushResourceMap())
        {
            if (!TryParseHexColor(hex, out _))
            {
                errors.Add($"Invalid hex color for '{key}': '{hex}' (expected #RRGGBB or #AARRGGBB).");
            }
        }

        return errors.Count == 0;
    }

    /// <summary>
    /// Parses a hex string (<c>#RRGGBB</c> or <c>#AARRGGBB</c>) into a WinUI <see cref="Color"/>.
    /// </summary>
    public static bool TryParseHexColor(string? hex, out Color color)
    {
        color = default;
        if (string.IsNullOrWhiteSpace(hex)) return false;

        string s = hex.Trim();
        if (!s.StartsWith('#')) return false;
        s = s[1..];

        if (s.Length == 6)
        {
            if (byte.TryParse(s[0..2], NumberStyles.HexNumber, CultureInfo.InvariantCulture, out byte r) &&
                byte.TryParse(s[2..4], NumberStyles.HexNumber, CultureInfo.InvariantCulture, out byte g) &&
                byte.TryParse(s[4..6], NumberStyles.HexNumber, CultureInfo.InvariantCulture, out byte b))
            {
                color = Color.FromArgb(255, r, g, b);
                return true;
            }
            return false;
        }

        if (s.Length == 8)
        {
            if (byte.TryParse(s[0..2], NumberStyles.HexNumber, CultureInfo.InvariantCulture, out byte a) &&
                byte.TryParse(s[2..4], NumberStyles.HexNumber, CultureInfo.InvariantCulture, out byte r) &&
                byte.TryParse(s[4..6], NumberStyles.HexNumber, CultureInfo.InvariantCulture, out byte g) &&
                byte.TryParse(s[6..8], NumberStyles.HexNumber, CultureInfo.InvariantCulture, out byte b))
            {
                color = Color.FromArgb(a, r, g, b);
                return true;
            }
            return false;
        }

        return false;
    }

    /// <summary>
    /// Computes WCAG 2.1 contrast ratio between two opaque hex colors (range 1.0 to 21.0).
    /// </summary>
    public static double ComputeContrastRatio(string foregroundHex, string backgroundHex)
    {
        if (!TryParseHexColor(foregroundHex, out var fg) || !TryParseHexColor(backgroundHex, out var bg))
            return 1.0;

        double l1 = RelativeLuminance(fg);
        double l2 = RelativeLuminance(bg);
        double lighter = Math.Max(l1, l2);
        double darker = Math.Min(l1, l2);
        return Math.Round((lighter + 0.05) / (darker + 0.05), 2);
    }

    private static double RelativeLuminance(Color c)
    {
        static double Linearize(byte channel)
        {
            double srgb = channel / 255.0;
            return srgb <= 0.03928 ? srgb / 12.92 : Math.Pow((srgb + 0.055) / 1.055, 2.4);
        }

        return 0.2126 * Linearize(c.R) + 0.7152 * Linearize(c.G) + 0.0722 * Linearize(c.B);
    }
}
