// Copyright (c) Aether Platform. Licensed under the MIT License.

using System;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Data;
using Microsoft.UI.Xaml.Media;
using Windows.UI;

namespace CustomWidget.Dashboard.Converters;

/// <summary>
/// Theme-aware converter mapping a health status string to a live Aether resource brush.
/// Pass <c>ConverterParameter=Bg</c> to return the muted badge background brush so badge text
/// renders at 100% foreground opacity in both Light and Dark themes (FR-035).
/// </summary>
public sealed class HealthToColorConverter : IValueConverter
{
    /// <summary>
    /// Pure helper resolving the semantic resource brush key for a health status string.
    /// </summary>
    public static string ResolveResourceKey(string? health, bool isBackground)
    {
        return (health ?? "", isBackground) switch
        {
            ("Healthy", true) => "AetherBadgeSuccessBgBrush",
            ("Degraded", true) => "AetherBadgeWarningBgBrush",
            ("Failed", true) => "AetherBadgeErrorBgBrush",
            (_, true) => "AetherBadgeAccentBgBrush",
            ("Healthy", false) => "AetherSuccessBrush",
            ("Degraded", false) => "AetherWarningBrush",
            ("Failed", false) => "AetherErrorBrush",
            _ => "AetherTextSecondaryBrush",
        };
    }

    public object Convert(object value, Type targetType, object parameter, string language)
    {
        string health = value?.ToString() ?? "";
        bool isBg = string.Equals(parameter?.ToString(), "Bg", StringComparison.OrdinalIgnoreCase);
        string resourceKey = ResolveResourceKey(health, isBg);

        try
        {
            if (Application.Current?.Resources?.TryGetValue(resourceKey, out var brushObj) == true
                && brushObj is SolidColorBrush liveBrush)
            {
                return liveBrush;
            }

            return health switch
            {
                "Healthy" => new SolidColorBrush(Color.FromArgb(255, 0, 230, 118)),
                "Degraded" => new SolidColorBrush(Color.FromArgb(255, 255, 179, 0)),
                "Failed" => new SolidColorBrush(Color.FromArgb(255, 255, 82, 82)),
                _ => new SolidColorBrush(Color.FromArgb(255, 158, 158, 158)),
            };
        }
        catch
        {
            // Headless unit test environments have no WinUI XAML dispatcher thread
            return resourceKey;
        }
    }

    public object ConvertBack(object value, Type targetType, object parameter, string language)
        => throw new NotImplementedException();
}
