// Copyright (c) Aether Platform. Licensed under the MIT License.

using System.Collections.Generic;
using System.Text.Json.Serialization;
using CommunityToolkit.Mvvm.ComponentModel;

namespace CustomWidget.Dashboard.Models;

/// <summary>
/// Detailed observable widget metadata for display in the Widgets management page &amp; discovered plugins library.
/// Implements <see cref="ObservableObject"/> so state/loaded/lock/opacity bindings update live in WinUI 3 (FR-049).
/// </summary>
public sealed class WidgetInfo : ObservableObject
{
    private bool _isLoaded;
    private bool _isLocked;
    private double _opacity = 1.0;
    private double _scale = 1.0;
    private bool _enabled = true;
    private int _positionX = 100;
    private int _positionY = 100;

    [JsonPropertyName("id")]
    public string Id { get; set; } = "";

    [JsonPropertyName("name")]
    public string Name { get; set; } = "";

    [JsonPropertyName("author")]
    public string Author { get; set; } = "Community";

    [JsonPropertyName("version")]
    public string Version { get; set; } = "1.0.0";

    [JsonPropertyName("update_interval_ms")]
    public ulong UpdateIntervalMs { get; set; } = 500;

    [JsonPropertyName("manifest_path")]
    public string ManifestPath { get; set; } = "";

    [JsonPropertyName("folder_path")]
    public string FolderPath { get; set; } = "";

    [JsonPropertyName("is_loaded")]
    public bool IsLoaded
    {
        get => _isLoaded;
        set
        {
            if (SetProperty(ref _isLoaded, value))
            {
                OnPropertyChanged(nameof(State));
                OnPropertyChanged(nameof(IsActive));
            }
        }
    }

    [JsonPropertyName("is_locked")]
    public bool IsLocked
    {
        get => _isLocked;
        set => SetProperty(ref _isLocked, value);
    }

    [JsonPropertyName("opacity")]
    public double Opacity
    {
        get => _opacity;
        set => SetProperty(ref _opacity, value);
    }

    [JsonPropertyName("scale")]
    public double Scale
    {
        get => _scale;
        set => SetProperty(ref _scale, value);
    }

    [JsonPropertyName("enabled")]
    public bool Enabled
    {
        get => _enabled;
        set
        {
            if (SetProperty(ref _enabled, value))
            {
                OnPropertyChanged(nameof(State));
                OnPropertyChanged(nameof(IsActive));
            }
        }
    }

    [JsonPropertyName("quick_swap")]
    public bool QuickSwap { get; set; } = false;

    [JsonPropertyName("position_x")]
    public int PositionX
    {
        get => _positionX;
        set => SetProperty(ref _positionX, value);
    }

    [JsonPropertyName("position_y")]
    public int PositionY
    {
        get => _positionY;
        set => SetProperty(ref _positionY, value);
    }

    [JsonPropertyName("target_fps")]
    public uint TargetFps { get; set; } = 60;

    [JsonPropertyName("description")]
    public string Description { get; set; } = "";

    [JsonIgnore]
    public string State => IsLoaded ? (Enabled ? "Running" : "Disabled") : "Available";

    [JsonIgnore]
    public bool IsActive => IsLoaded && Enabled;
}

public sealed class DiscoverWidgetsResponse
{
    [JsonPropertyName("status")]
    public string Status { get; set; } = "";

    [JsonPropertyName("discovered_widgets")]
    public List<WidgetInfo> DiscoveredWidgets { get; set; } = new();
}
