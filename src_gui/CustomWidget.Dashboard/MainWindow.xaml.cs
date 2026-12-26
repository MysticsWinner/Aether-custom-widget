// Copyright (c) Aether Platform. Licensed under the MIT License.

using System;
using System.Collections.Generic;
using System.IO;
using System.Text.Json;
using CustomWidget.Dashboard.Models;
using CustomWidget.Dashboard.Pages;
using CustomWidget.Dashboard.Services;
using CustomWidget.Dashboard.Services.Interfaces;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.UI;
using Microsoft.UI.Composition.SystemBackdrops;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Windows.Graphics;
using Windows.System;
using Windows.UI;
using Windows.UI.Core;

namespace CustomWidget.Dashboard;

/// <summary>
/// Main application window — hosts the NavigationView shell and manages page navigation.
/// Subscribes to the TelemetryPoller to update IPC connection status indicators and
/// integrates with <see cref="IThemeManagerService"/> for dynamic multi-theme styling.
/// </summary>
public sealed partial class MainWindow : Window
{
    private const string LogSource = "MainWindow";
    private readonly ITelemetryPollerService _poller;
    private readonly IThemeManagerService _themeManager;
    private readonly ICommandPaletteService _commandPalette;
    private readonly DispatcherTimer _statusTimer;
    private bool _paletteOpen;

    public MainWindow()
    {
        try
        {
            this.InitializeComponent();

            // Set window size (1280x820)
            SetWindowSize(1280, 820);

            // Apply Mica backdrop (Windows 11 system material)
            TrySetMicaBackdrop();

            // Customize title bar
            ExtendsContentIntoTitleBar = true;
            Title = "Aether Studio";

            _poller = App.Services.GetRequiredService<ITelemetryPollerService>();
            _themeManager = App.Services.GetRequiredService<IThemeManagerService>();
            _commandPalette = App.Services.GetRequiredService<ICommandPaletteService>();
            _themeManager.OnThemeChanged += OnThemeChanged;
            RegisterDefaultPaletteCommands();

            // Restore persisted theme immediately before first paint
            RestorePersistedTheme();

            // Subscribe to poller events (UI-thread marshaled)
            _poller.OnNewSample += _ => UpdateStatusIndicator(true);
            _poller.OnConnectionChanged += connected => UpdateStatusIndicator(connected);

            // Start telemetry polling
            _poller.Start();

            // Window visibility-aware polling throttle (5s when minimized)
            this.VisibilityChanged += (_, args) =>
            {
                try
                {
                    DashboardLogger.Debug(LogSource, $"Visibility changed: visible={args.Visible}");
                    _poller.SetWindowVisibility(args.Visible);
                }
                catch (Exception ex)
                {
                    DashboardLogger.Warn(LogSource, $"Error updating poller window visibility: {ex.Message}");
                }
            };

            // Detect battery vs AC power and adapt telemetry poll frequency
            try
            {
                var status = Windows.System.Power.PowerManager.BatteryStatus;
                _poller.SetPowerState(status == Windows.System.Power.BatteryStatus.Discharging);

                Windows.System.Power.PowerManager.BatteryStatusChanged += (_, _) =>
                {
                    try
                    {
                        var s = Windows.System.Power.PowerManager.BatteryStatus;
                        DashboardLogger.Debug(LogSource, $"Battery status changed: {s}");
                        _poller.SetPowerState(s == Windows.System.Power.BatteryStatus.Discharging);
                    }
                    catch (Exception ex)
                    {
                        DashboardLogger.Warn(LogSource, $"Error updating power state: {ex.Message}");
                    }
                };
            }
            catch (Exception ex)
            {
                DashboardLogger.Debug(LogSource, $"PowerManager unavailable on this system: {ex.Message}");
            }

            // Status update timer (updates UI connection indicator every 1s)
            _statusTimer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(1) };
            _statusTimer.Tick += (_, _) => UpdateStatusIndicator(_poller.Latest != null || App.Services.GetRequiredService<IAetherIpcService>().IsConnected);
            _statusTimer.Start();

            // Handle window close → stop poller, clean up managed processes & residue, trim working set.
            this.Closed += (_, _) =>
            {
                try
                {
                    DashboardLogger.Info(LogSource, "MainWindow closing — initiating clean shutdown...");
                    _statusTimer?.Stop();
                    _themeManager.OnThemeChanged -= OnThemeChanged;
                    var memoryManager = App.Services.GetService<IMemoryManagerService>();
                    memoryManager?.ShutdownAndCleanAllDependenciesAsync().GetAwaiter().GetResult();
                }
                catch (Exception ex)
                {
                    DashboardLogger.Error(LogSource, "Error during window close shutdown", ex);
                }
            };

            AutoStartEngineIfNeeded();
            DashboardLogger.Info(LogSource, "MainWindow initialized successfully");
        }
        catch (Exception ex)
        {
            DashboardLogger.Fatal(LogSource, "Fatal error in MainWindow constructor", ex);
            throw;
        }
    }

    private void RestorePersistedTheme()
    {
        string themeId = "dark";
        try
        {
            string settingsFile = Path.Combine(AppContext.BaseDirectory, "settings.json");
            if (File.Exists(settingsFile))
            {
                string json = File.ReadAllText(settingsFile);
                var dict = JsonSerializer.Deserialize<Dictionary<string, string>>(json);
                if (dict != null)
                {
                    if (dict.TryGetValue("SelectedThemeId", out var savedId) && !string.IsNullOrWhiteSpace(savedId))
                    {
                        themeId = savedId;
                    }
                    else if (dict.TryGetValue("SelectedThemeIndex", out var idxStr) && int.TryParse(idxStr, out var idx))
                    {
                        themeId = idx switch
                        {
                            1 => "light",
                            2 => "system",
                            3 => "nord",
                            4 => "high_contrast",
                            _ => "dark",
                        };
                    }
                }
            }
        }
        catch (Exception ex)
        {
            DashboardLogger.Warn(LogSource, $"Failed to restore persisted theme — defaulting to 'dark': {ex.Message}");
        }

        ApplyThemeById(themeId);
    }

    private void OnThemeChanged(AetherThemeDefinition effectiveTheme)
    {
        if (DispatcherQueue != null && !DispatcherQueue.HasThreadAccess)
        {
            DispatcherQueue.TryEnqueue(() => UpdateTitleBarColors(effectiveTheme));
            return;
        }

        UpdateTitleBarColors(effectiveTheme);
    }

    private void UpdateTitleBarColors(AetherThemeDefinition effectiveTheme)
    {
        try
        {
            var hwnd = WinRT.Interop.WindowNative.GetWindowHandle(this);
            var windowId = Win32Interop.GetWindowIdFromWindow(hwnd);
            var appWindow = AppWindow.GetFromWindowId(windowId);
            if (appWindow?.TitleBar is not { } titleBar) return;

            bool isLight = effectiveTheme.RequestedElementTheme == ElementTheme.Light;
            titleBar.ButtonForegroundColor = isLight
                ? Color.FromArgb(255, 15, 23, 42)
                : Color.FromArgb(255, 241, 245, 249);
            titleBar.ButtonHoverForegroundColor = titleBar.ButtonForegroundColor;
            titleBar.ButtonBackgroundColor = Colors.Transparent;
            titleBar.ButtonInactiveBackgroundColor = Colors.Transparent;
            titleBar.ButtonHoverBackgroundColor = isLight
                ? Color.FromArgb(25, 15, 23, 42)
                : Color.FromArgb(30, 255, 255, 255);
        }
        catch (Exception ex)
        {
            DashboardLogger.Debug(LogSource, $"Unable to update AppWindow titlebar colors: {ex.Message}");
        }
    }

    private async void AutoStartEngineIfNeeded()
    {
        try
        {
            await System.Threading.Tasks.Task.Run(async () =>
            {
                string settingsFile = Path.Combine(AppContext.BaseDirectory, "settings.json");
                if (File.Exists(settingsFile))
                {
                    string json = await File.ReadAllTextAsync(settingsFile).ConfigureAwait(false);
                    var dict = JsonSerializer.Deserialize<Dictionary<string, string>>(json);
                    if (dict != null && dict.TryGetValue("AutoStartEngine", out var autoStr) && bool.TryParse(autoStr, out var autoVal) && autoVal)
                    {
                        DashboardLogger.Info(LogSource, "AutoStartEngine is true in settings — launching core engine...");
                        var pm = App.Services.GetRequiredService<IProcessManagerService>();
                        await pm.StartEngineAsync().ConfigureAwait(false);
                    }
                }
                else
                {
                    DashboardLogger.Debug(LogSource, "settings.json not present — skipping engine autostart");
                }
            }).ConfigureAwait(false);
        }
        catch (Exception ex)
        {
            DashboardLogger.Warn(LogSource, $"Failed to auto-start engine: {ex.Message}");
        }
    }

    private void SetWindowSize(int width, int height)
    {
        try
        {
            var hwnd = WinRT.Interop.WindowNative.GetWindowHandle(this);
            var windowId = Win32Interop.GetWindowIdFromWindow(hwnd);
            var appWindow = AppWindow.GetFromWindowId(windowId);
            appWindow?.Resize(new SizeInt32(width, height));
            DashboardLogger.Debug(LogSource, $"Window resized to {width}x{height}");
        }
        catch (Exception ex)
        {
            DashboardLogger.Warn(LogSource, $"Failed to set window size: {ex.Message}");
        }
    }

    private void TrySetMicaBackdrop()
    {
        try
        {
            if (MicaController.IsSupported())
            {
                SystemBackdrop = new MicaBackdrop();
                DashboardLogger.Debug(LogSource, "Mica system backdrop applied successfully");
            }
            else
            {
                DashboardLogger.Debug(LogSource, "MicaController not supported on this Windows version");
            }
        }
        catch (Exception ex)
        {
            DashboardLogger.Warn(LogSource, $"TrySetMicaBackdrop failed: {ex.Message}");
        }
    }

    private void NavView_SelectionChanged(NavigationView sender, NavigationViewSelectionChangedEventArgs args)
    {
        try
        {
            if (args.SelectedItemContainer is NavigationViewItem item)
            {
                NavigateToPage(item.Tag?.ToString());
            }
            else if (args.SelectedItem is NavigationViewItem selItem)
            {
                NavigateToPage(selItem.Tag?.ToString());
            }
        }
        catch (Exception ex)
        {
            DashboardLogger.Error(LogSource, "Error during NavView selection change", ex);
        }
    }

    private void NavView_Loaded(object sender, RoutedEventArgs e)
    {
        try
        {
            NavView.SelectedItem = NavOverview;
            NavigateToPage("Overview");
        }
        catch (Exception ex)
        {
            DashboardLogger.Error(LogSource, "Error during NavView loaded", ex);
        }
    }

    public void NavigateByTag(string tag) => NavigateToPage(tag);

    private void RegisterDefaultPaletteCommands()
    {
        void AddNav(string id, string title, string tag, string hint)
            => _commandPalette.RegisterCommand(new PaletteCommandItem(id, title, "Navigation", hint, () => { NavigateToPage(tag); return System.Threading.Tasks.Task.CompletedTask; }));

        AddNav("nav.overview", "Go to Overview", "Overview", "Ctrl+1");
        AddNav("nav.widgets", "Go to Widgets Manager", "Widgets", "Ctrl+2");
        AddNav("nav.services", "Go to Services & Engine Control", "Services", "Ctrl+3");
        AddNav("nav.performance", "Go to Performance Charts", "Performance", "Ctrl+4");
        AddNav("nav.diagnostics", "Go to Diagnostics Hub", "Diagnostics", "Ctrl+5");
        AddNav("nav.settings", "Go to Settings & Themes", "Settings", "Ctrl+6");
        AddNav("nav.profiles", "Go to Desktop Profiles", "Profiles", "Ctrl+7");
        AddNav("nav.snapshots", "Go to Snapshots & Recovery", "Snapshots", "Ctrl+8");
        AddNav("nav.security", "Go to Security & Sandbox", "Security", "Ctrl+9");
        AddNav("nav.tokens", "Go to Design Tokens", "Tokens", "");
        AddNav("nav.ai", "Go to AI Composer", "AiComposer", "");
        AddNav("nav.marketplace", "Go to Marketplace Preview", "Marketplace", "");
        AddNav("nav.about", "Go to About Aether", "About", "");

        _commandPalette.RegisterCommand(new PaletteCommandItem("theme.cycle", "Cycle Next Theme", "Appearance", "Ctrl+Shift+T", () =>
        {
            string nextId = _themeManager.CycleNextTheme(Content as FrameworkElement);
            ApplyThemeById(nextId);
            return System.Threading.Tasks.Task.CompletedTask;
        }));
        _commandPalette.RegisterCommand(new PaletteCommandItem("theme.light", "Switch Theme: Light", "Appearance", "", () => { ApplyThemeById("light"); return System.Threading.Tasks.Task.CompletedTask; }));
        _commandPalette.RegisterCommand(new PaletteCommandItem("theme.dark", "Switch Theme: Dark", "Appearance", "", () => { ApplyThemeById("dark"); return System.Threading.Tasks.Task.CompletedTask; }));
        _commandPalette.RegisterCommand(new PaletteCommandItem("theme.nord", "Switch Theme: Nord", "Appearance", "", () => { ApplyThemeById("nord"); return System.Threading.Tasks.Task.CompletedTask; }));
        _commandPalette.RegisterCommand(new PaletteCommandItem("theme.high_contrast", "Switch Theme: High Contrast", "Appearance", "", () => { ApplyThemeById("high_contrast"); return System.Threading.Tasks.Task.CompletedTask; }));
        _commandPalette.RegisterCommand(new PaletteCommandItem("engine.ping", "Ping Core Engine via IPC", "Engine", "", async () =>
        {
            await App.Services.GetRequiredService<IAetherIpcService>().PingAsync();
        }));
        _commandPalette.RegisterCommand(new PaletteCommandItem("diag.gc", "Run Garbage Collection & Trim RAM", "Diagnostics", "", () =>
        {
            App.Services.GetRequiredService<IMemoryManagerService>().OptimizeMemory(aggressive: true, compactLoh: true);
            return System.Threading.Tasks.Task.CompletedTask;
        }));
        _commandPalette.RegisterCommand(new PaletteCommandItem("diag.residue", "Clean Temporary Residue Artifacts", "Diagnostics", "", () =>
        {
            App.Services.GetRequiredService<IResidueCleanupService>().CleanStaleArtifacts();
            return System.Threading.Tasks.Task.CompletedTask;
        }));
    }

    private void RootGrid_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        var ctrl = Microsoft.UI.Input.InputKeyboardSource.GetKeyStateForCurrentThread(VirtualKey.Control).HasFlag(CoreVirtualKeyStates.Down);
        var shift = Microsoft.UI.Input.InputKeyboardSource.GetKeyStateForCurrentThread(VirtualKey.Shift).HasFlag(CoreVirtualKeyStates.Down);

        if (!ctrl) return;

        if (e.Key == VirtualKey.K)
        {
            e.Handled = true;
            _ = ShowCommandPaletteAsync();
        }
        else if (shift && e.Key == VirtualKey.T)
        {
            e.Handled = true;
            string nextId = _themeManager.CycleNextTheme(Content as FrameworkElement);
            ApplyThemeById(nextId);
        }
        else if (!shift && e.Key >= VirtualKey.Number1 && e.Key <= VirtualKey.Number9)
        {
            string? tag = e.Key switch
            {
                VirtualKey.Number1 => "Overview",
                VirtualKey.Number2 => "Widgets",
                VirtualKey.Number3 => "Services",
                VirtualKey.Number4 => "Performance",
                VirtualKey.Number5 => "Diagnostics",
                VirtualKey.Number6 => "Settings",
                VirtualKey.Number7 => "Profiles",
                VirtualKey.Number8 => "Snapshots",
                VirtualKey.Number9 => "Security",
                _ => null,
            };
            if (tag is not null)
            {
                e.Handled = true;
                NavigateToPage(tag);
            }
        }
    }

    public async System.Threading.Tasks.Task ShowCommandPaletteAsync()
    {
        if (_paletteOpen || Content?.XamlRoot is null) return;
        _paletteOpen = true;
        try
        {
            var searchBox = new TextBox { PlaceholderText = "Type a command (e.g., Services, Light, GC, Residue)..." };
            var list = new ListView
            {
                MaxHeight = 320,
                SelectionMode = ListViewSelectionMode.Single,
                ItemsSource = _commandPalette.Search(""),
                DisplayMemberPath = nameof(PaletteCommandItem.Title),
            };
            searchBox.TextChanged += (_, _) => list.ItemsSource = _commandPalette.Search(searchBox.Text);

            var panel = new StackPanel { Spacing = 10, MinWidth = 460 };
            panel.Children.Add(searchBox);
            panel.Children.Add(list);

            var dialog = new ContentDialog
            {
                Title = "Aether Command Palette (Ctrl+K)",
                Content = panel,
                PrimaryButtonText = "Run",
                CloseButtonText = "Cancel",
                DefaultButton = ContentDialogButton.Primary,
                XamlRoot = Content.XamlRoot,
            };

            if (await dialog.ShowAsync() == ContentDialogResult.Primary)
            {
                var selected = list.SelectedItem as PaletteCommandItem ?? _commandPalette.Search(searchBox.Text).FirstOrDefault();
                if (selected is not null)
                {
                    await _commandPalette.ExecuteByIdAsync(selected.Id);
                }
            }
        }
        catch (Exception ex)
        {
            DashboardLogger.Warn(LogSource, $"Command palette error: {ex.Message}");
        }
        finally
        {
            _paletteOpen = false;
        }
    }

    private void NavigateToPage(string? tag)
    {
        try
        {
            DashboardLogger.Info(LogSource, $"Navigating to page: {tag}");
            var pageType = tag switch
            {
                "Overview" => typeof(OverviewPage),
                "Tokens" => typeof(DesignTokensPage),
                "Profiles" => typeof(ProfilesPage),
                "AiComposer" => typeof(AiComposerPage),
                "Widgets" => typeof(WidgetsPage),
                "Marketplace" => typeof(MarketplacePage),
                "Snapshots" => typeof(SnapshotsPage),
                "Security" => typeof(SecurityPage),
                "Services" => typeof(ServicesPage),
                "Performance" => typeof(PerformancePage),
                "Diagnostics" => typeof(DiagnosticsPage),
                "Settings" => typeof(SettingsPage),
                "About" => typeof(AboutPage),
                _ => typeof(OverviewPage),
            };

            if (ContentFrame.CurrentSourcePageType != pageType)
            {
                ContentFrame.Navigate(pageType);
            }
        }
        catch (Exception ex)
        {
            DashboardLogger.Error(LogSource, $"NavigateToPage failed for tag '{tag}'", ex);
        }
    }

    /// <summary>
    /// Applies a registered Aether theme by ID (e.g., "dark", "light", "system", "nord", "high_contrast", or custom)
    /// updating native WinUI 3 controls, live semantic brushes, and titlebar caption colors.
    /// </summary>
    public bool ApplyThemeById(string themeId)
    {
        try
        {
            var rootElement = Content as FrameworkElement;
            bool ok = _themeManager.ApplyTheme(themeId, rootElement);
            if (!ok)
            {
                ok = _themeManager.ApplyTheme("dark", rootElement);
            }
            UpdateTitleBarColors(_themeManager.ActiveTheme);
            return ok;
        }
        catch (Exception ex)
        {
            DashboardLogger.Error(LogSource, $"ApplyThemeById failed for '{themeId}'", ex);
            return false;
        }
    }

    /// <summary>
    /// Applies visual theme (Dark, Light, Default) live to the WinUI 3 Window framework element
    /// via <see cref="IThemeManagerService"/> so all custom brushes also stay readable.
    /// </summary>
    public void SetAppTheme(ElementTheme theme)
    {
        string themeId = theme switch
        {
            ElementTheme.Light => "light",
            ElementTheme.Default => "system",
            _ => "dark",
        };
        ApplyThemeById(themeId);
    }

    /// <summary>
    /// Updates the IPC connection status indicator in the nav pane footer and the InfoBar.
    /// </summary>
    private void UpdateStatusIndicator(bool connected)
    {
        if (DispatcherQueue != null && !DispatcherQueue.HasThreadAccess)
        {
            DispatcherQueue.TryEnqueue(() => UpdateStatusIndicator(connected));
            return;
        }

        try
        {
            var ipcService = App.Services.GetRequiredService<IAetherIpcService>();

            if (IpcStatusDot != null)
            {
                if (Application.Current.Resources.TryGetValue(connected ? "AetherSuccessBrush" : "AetherErrorBrush", out var brushObj) && brushObj is SolidColorBrush scb)
                {
                    IpcStatusDot.Fill = scb;
                }
            }

            if (IpcStatusText != null)
            {
                IpcStatusText.Text = connected ? "Connected" : "Disconnected";
            }

            if (EngineVersionText != null)
            {
                string version = !string.IsNullOrEmpty(ipcService.LastEngineVersion) ? ipcService.LastEngineVersion : "0.7.0";
                EngineVersionText.Text = connected ? $"v{version}" : "";
            }

            if (ConnectionInfoBar != null)
            {
                ConnectionInfoBar.IsOpen = !connected;
            }
        }
        catch (Exception ex)
        {
            DashboardLogger.Error(LogSource, "UpdateStatusIndicator error", ex);
        }
    }
}
