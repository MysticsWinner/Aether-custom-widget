// Copyright (c) Aether Platform. Licensed under the MIT License.

using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Text.Json;
using System.Threading.Tasks;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using CustomWidget.Dashboard.Services;
using CustomWidget.Dashboard.Services.Interfaces;

namespace CustomWidget.Dashboard.ViewModels;

public class DesktopProfileItem : ObservableObject
{
    public string Id { get; set; } = "";
    public string Name { get; set; } = "";
    public string Description { get; set; } = "";
    public string SpecsText { get; set; } = "";
    public int TargetFps { get; set; } = 60;
    public string Material { get; set; } = "Mica";

    private bool _isActive;
    public bool IsActive
    {
        get => _isActive;
        set
        {
            if (SetProperty(ref _isActive, value))
            {
                OnPropertyChanged(nameof(ButtonText));
            }
        }
    }

    public string ButtonText => IsActive ? "✓ Active Profile" : "Activate Profile";

    public void NotifyStateChanged()
    {
        OnPropertyChanged(nameof(IsActive));
        OnPropertyChanged(nameof(ButtonText));
    }
}

public partial class ProfilesViewModel : ObservableObject
{
    private const string LogSource = "ProfilesViewModel";
    private readonly IAetherIpcService _ipc;

    [ObservableProperty] private bool _isBusy;
    [ObservableProperty] private string _statusMessage = "Ready";
    [ObservableProperty] private string _activeProfileId = "profile.coding";

    public ObservableCollection<DesktopProfileItem> Profiles { get; } = new();

    public ProfilesViewModel(IAetherIpcService ipc)
    {
        _ipc = ipc;
        DashboardLogger.Debug(LogSource, "ProfilesViewModel initialized");
    }

    [RelayCommand]
    public async Task LoadProfilesAsync()
    {
        IsBusy = true;
        StatusMessage = "Fetching active desktop profiles from core engine...";
        DashboardLogger.Debug(LogSource, "Fetching desktop profiles...");

        try
        {
            var defaultList = new List<DesktopProfileItem>
            {
                new() { Id = "profile.coding", Name = "Coding Profile", Description = "Optimized for VS Code, Visual Studio, and terminal development.", SpecsText = "Target FPS: 60 | Materials: Mica", TargetFps = 60, Material = "Mica", IsActive = true },
                new() { Id = "profile.gaming", Name = "Gaming Profile", Description = "Disables heavy blurs, hides non-essential widgets, locks 120+ FPS.", SpecsText = "Target FPS: 120 | Materials: Disabled", TargetFps = 120, Material = "Disabled", IsActive = false },
                new() { Id = "profile.minimal", Name = "Minimal Profile", Description = "Ultra-lightweight setup with clock and essential metrics only.", SpecsText = "Target FPS: 15 | Materials: Solid", TargetFps = 15, Material = "Solid", IsActive = false },
                new() { Id = "profile.battery", Name = "Battery Saver Profile", Description = "Reduces refresh rate to 10 FPS and halts background polling when unplugged.", SpecsText = "Target FPS: 10 | Materials: Disabled", TargetFps = 10, Material = "Disabled", IsActive = false },
                new() { Id = "profile.creative", Name = "Creative Studio Profile", Description = "Full resolution acrylic glass blur, color calibrated layout for Adobe & Photoshop.", SpecsText = "Target FPS: 60 | Materials: Acrylic", TargetFps = 60, Material = "Acrylic", IsActive = false }
            };

            // FR-058 Fix: use canonical Rust serde unit-variant JSON ("GetActiveProfile")
            string json = await _ipc.GetActiveProfileAsync();
            DashboardLogger.Debug(LogSource, $"GetActiveProfile IPC response: {json}");

            if (!string.IsNullOrWhiteSpace(json) && !json.Contains("\"status\":\"error\"") && !json.Contains("\"status\": \"error\""))
            {
                try
                {
                    using var doc = JsonDocument.Parse(json);
                    if (doc.RootElement.TryGetProperty("profile_id", out var pidEl))
                    {
                        string? liveId = pidEl.GetString();
                        if (!string.IsNullOrWhiteSpace(liveId) && defaultList.Any(p => p.Id.Equals(liveId, StringComparison.OrdinalIgnoreCase)))
                        {
                            ActiveProfileId = liveId;
                        }
                    }
                    else if (doc.RootElement.TryGetProperty("profile", out var profEl)
                        && profEl.ValueKind == JsonValueKind.Object
                        && profEl.TryGetProperty("id", out var nestedId))
                    {
                        string? liveId = nestedId.GetString();
                        if (!string.IsNullOrWhiteSpace(liveId) && defaultList.Any(p => p.Id.Equals(liveId, StringComparison.OrdinalIgnoreCase)))
                        {
                            ActiveProfileId = liveId;
                        }
                    }
                }
                catch (Exception parseEx)
                {
                    DashboardLogger.Debug(LogSource, $"Could not parse active profile response: {parseEx.Message}");
                }
            }

            Profiles.Clear();
            foreach (var p in defaultList)
            {
                p.IsActive = p.Id.Equals(ActiveProfileId, StringComparison.OrdinalIgnoreCase);
                Profiles.Add(p);
            }

            StatusMessage = $"Active profile: {ActiveProfileId}";
            DashboardLogger.Info(LogSource, $"Desktop profiles loaded ({Profiles.Count} profiles available, active={ActiveProfileId})");
        }
        catch (Exception ex)
        {
            StatusMessage = $"Error querying profiles: {ex.Message}";
            DashboardLogger.Error(LogSource, "Error loading desktop profiles", ex);
        }
        finally
        {
            IsBusy = false;
        }
    }

    [RelayCommand]
    public async Task ActivateProfileAsync(DesktopProfileItem profile)
    {
        if (profile == null) return;

        IsBusy = true;
        StatusMessage = $"Switching active desktop profile to '{profile.Name}'...";
        DashboardLogger.Info(LogSource, $"Activating profile '{profile.Name}' (ID: {profile.Id})...");

        try
        {
            await _ipc.SetDesktopProfileAsync(profile.Id);

            ActiveProfileId = profile.Id;

            foreach (var p in Profiles)
            {
                p.IsActive = p.Id.Equals(profile.Id, StringComparison.OrdinalIgnoreCase);
                p.NotifyStateChanged();
            }

            StatusMessage = $"Active profile set to '{profile.Name}' ({profile.TargetFps} FPS)";
            DashboardLogger.Info(LogSource, $"Successfully switched to profile '{profile.Name}' ({profile.TargetFps} FPS)");
        }
        catch (Exception ex)
        {
            StatusMessage = $"Failed to set profile: {ex.Message}";
            DashboardLogger.Error(LogSource, $"Failed to activate profile '{profile.Id}'", ex);
        }
        finally
        {
            IsBusy = false;
        }
    }
}
