// Copyright (c) Aether Platform. Licensed under the MIT License.

using System;
using System.Threading.Tasks;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using CustomWidget.Dashboard.Services;
using CustomWidget.Dashboard.Services.Interfaces;
using Windows.System;

namespace CustomWidget.Dashboard.ViewModels;

/// <summary>
/// ViewModel for the About page — platform metadata, authors, GitHub links, and licensing.
/// </summary>
public partial class AboutViewModel : ObservableObject
{
    private const string LogSource = "AboutViewModel";
    private readonly IAetherIpcService _ipc;

    [ObservableProperty] private string _appVersion = "0.7.0";
    [ObservableProperty] private string _engineVersion = "0.7.0";
    [ObservableProperty] private string _phaseName = "16 — Production Release Candidate (Diagnostics & System Control)";
    [ObservableProperty] private string _targetOS = "Windows 11 (x64 / ARM64)";
    [ObservableProperty] private string _githubRepoUrl = "https://github.com/MysticsWinner/Aether-custom-widget";
    [ObservableProperty] private string _licenseName = "MIT / Apache-2.0 License";
    [ObservableProperty] private string _authorsText = "Next-Gen Desktop Customization Team, Google DeepMind Agentic Coding Team & Open Source Contributors";

    public AboutViewModel(IAetherIpcService ipc)
    {
        _ipc = ipc;
        RefreshEngineVersion();
        DashboardLogger.Debug(LogSource, $"AboutViewModel initialized (engineVersion={EngineVersion})");
    }

    public void RefreshEngineVersion()
    {
        if (!string.IsNullOrEmpty(_ipc.LastEngineVersion))
        {
            EngineVersion = $"v{_ipc.LastEngineVersion}";
        }
    }

    [RelayCommand]
    private async Task OpenGithubAsync()
    {
        DashboardLogger.Info(LogSource, $"Opening GitHub URL: {GithubRepoUrl}");
        try
        {
            await Launcher.LaunchUriAsync(new Uri(GithubRepoUrl));
        }
        catch (Exception ex)
        {
            DashboardLogger.Error(LogSource, "Failed to open GitHub URL", ex);
        }
    }

    [RelayCommand]
    private async Task OpenDocsAsync()
    {
        string docsUrl = $"{GithubRepoUrl}#readme";
        DashboardLogger.Info(LogSource, $"Opening docs URL: {docsUrl}");
        try
        {
            await Launcher.LaunchUriAsync(new Uri(docsUrl));
        }
        catch (Exception ex)
        {
            DashboardLogger.Error(LogSource, "Failed to open docs URL", ex);
        }
    }
}
