// Copyright (c) Aether Platform. Licensed under the MIT License.

using CustomWidget.Dashboard.Models;
using CustomWidget.Dashboard.Services;
using CustomWidget.Dashboard.Services.Interfaces;
using CustomWidget.Dashboard.ViewModels;
using Microsoft.VisualStudio.TestTools.UnitTesting;

namespace CustomWidget.Dashboard.Tests;

[TestClass]
public class MarketplaceViewModelTests
{
    private AetherIpcService _ipc = null!;
    private MarketplaceViewModel _viewModel = null!;

    [TestInitialize]
    public void Setup()
    {
        _ipc = new AetherIpcService();
        _viewModel = new MarketplaceViewModel(_ipc);
    }

    [TestMethod]
    public async Task Test_MarketplaceViewModel_Initialization_PopulatesCatalog()
    {
        await _viewModel.LoadCatalogAsync();
        Assert.IsTrue(_viewModel.FilteredPackages.Count > 0, "Marketplace filtered packages catalog should be populated.");
    }

    [TestMethod]
    public void Test_MarketplacePackageItem_FormattedProperties()
    {
        var package = new MarketplacePackageItem
        {
            Author = "Aether Core Team",
            Capabilities = "SystemMetrics",
            Downloads = 14200,
            Rating = 4.9
        };

        Assert.AreEqual("Publisher: Aether Core Team", package.AuthorText);
        Assert.AreEqual("Capabilities: SystemMetrics", package.CapabilitiesText);
        Assert.AreEqual("Downloads: 14,200", package.DownloadsText);
        Assert.AreEqual("4.9", package.RatingText);
        Assert.AreEqual("Install Package", package.ButtonText);
    }

    [TestMethod]
    public async Task Test_MarketplaceViewModel_SearchQuery_FiltersCatalog()
    {
        await _viewModel.LoadCatalogAsync();
        int total = _viewModel.FilteredPackages.Count;
        Assert.AreEqual(3, total, "Catalog must expose all 3 new Aether plugins.");

        _viewModel.SearchQuery = "Pulse";

        Assert.IsTrue(_viewModel.FilteredPackages.Count < total, "Filtered count should be less than total when search query is applied.");
        Assert.AreEqual("System Pulse Telemetry", _viewModel.FilteredPackages[0].Name);
    }

    [TestMethod]
    public async Task Test_MarketplaceViewModel_CategorySelection_FiltersCatalog()
    {
        await _viewModel.LoadCatalogAsync();

        _viewModel.SelectedCategory = "Productivity";

        Assert.AreEqual(1, _viewModel.FilteredPackages.Count, "Only 1 package should match Productivity category.");
        Assert.AreEqual("Focus Clock & Pomodoro", _viewModel.FilteredPackages[0].Name);
    }

    [TestMethod]
    public async Task Test_MarketplaceViewModel_AllThreeNewPluginsPresent()
    {
        await _viewModel.LoadCatalogAsync();
        var ids = _viewModel.FilteredPackages.Select(p => p.Id).ToList();
        CollectionAssert.Contains(ids, "aether.plugin.system_pulse");
        CollectionAssert.Contains(ids, "aether.plugin.focus_clock");
        CollectionAssert.Contains(ids, "aether.plugin.quick_notes");
    }

    [TestMethod]
    public async Task Test_MarketplaceViewModel_InstallPackage_UpdatesInstalledState()
    {
        await _viewModel.LoadCatalogAsync();
        var package = _viewModel.FilteredPackages[0];
        package.IsInstalled = false;

        await _viewModel.InstallPackageCommand.ExecuteAsync(package);

        Assert.IsTrue(package.IsInstalled, "Package IsInstalled flag should be true after installation.");
        Assert.AreEqual("✓ Installed", package.ButtonText);
        Assert.IsTrue(_viewModel.StatusMessage.Contains("Verified by Ed25519"), "Status message should confirm Ed25519 signature verification.");
    }

    [TestMethod]
    public async Task Test_MarketplaceViewModel_UninstallPackage_ResetsInstalledState()
    {
        await _viewModel.LoadCatalogAsync();
        var package = _viewModel.FilteredPackages[0];
        package.IsInstalled = true;

        await _viewModel.UninstallPackageCommand.ExecuteAsync(package);

        Assert.IsFalse(package.IsInstalled, "Package IsInstalled flag should be false after uninstallation.");
        Assert.AreEqual("Install Package", package.ButtonText);
    }

    [TestMethod]
    public async Task Test_MarketplaceViewModel_LoadCatalog_ParsesLiveIpcJsonResponse()
    {
        var stubIpc = new StubMarketplaceIpcService(
            "{\"status\":\"ok\",\"results\":[{\"id\":\"system-pulse\",\"name\":\"System Pulse Telemetry\",\"version\":\"1.0.0\",\"author\":\"Aether Platform\",\"category\":\"Monitoring\",\"rating\":4.9,\"downloads\":1200,\"verified\":true,\"description\":\"Live CPU/GPU/RAM pulse monitor\"}]}");
        var vm = new MarketplaceViewModel(stubIpc);

        await vm.LoadCatalogAsync();

        Assert.AreEqual(1, vm.FilteredPackages.Count);
        Assert.AreEqual("system-pulse", vm.FilteredPackages[0].Id);
        Assert.AreEqual("System Pulse Telemetry", vm.FilteredPackages[0].Name);
        Assert.AreEqual(1200, vm.FilteredPackages[0].Downloads);
        Assert.IsTrue(vm.StatusMessage.Contains("engine IPC"));
    }

    private sealed class StubMarketplaceIpcService : IAetherIpcService
    {
        private readonly string _marketplaceResponse;
        public StubMarketplaceIpcService(string marketplaceResponse) => _marketplaceResponse = marketplaceResponse;

        public bool IsConnected => true;
        public string LastEngineVersion => "0.7.0";
        public Task<EngineStatus?> GetStatusAsync(CancellationToken ct = default) => Task.FromResult<EngineStatus?>(null);
        public Task<bool> PingAsync(CancellationToken ct = default) => Task.FromResult(true);
        public Task<string> SendRawCommandAsync(string commandJson, CancellationToken ct = default) => Task.FromResult("{}");
        public Task<string> LoadWidgetAsync(string manifestPath, CancellationToken ct = default) => Task.FromResult("{\"status\":\"ok\"}");
        public Task<string> UnloadWidgetAsync(string widgetId, CancellationToken ct = default) => Task.FromResult("{\"status\":\"ok\"}");
        public Task<string> SetThemeModeAsync(string mode, CancellationToken ct = default) => Task.FromResult("{}");
        public Task<string> ReloadAllAsync(CancellationToken ct = default) => Task.FromResult("{}");
        public Task<string> ToggleDesktopWidgetAsync(CancellationToken ct = default) => Task.FromResult("{}");
        public Task<string> SetWidgetPositionAsync(string widgetId, int x, int y, CancellationToken ct = default) => Task.FromResult("{}");
        public Task<string> SetWidgetLockAsync(string widgetId, bool locked, CancellationToken ct = default) => Task.FromResult("{}");
        public Task<string> ToggleWidgetLockAsync(string widgetId, CancellationToken ct = default) => Task.FromResult("{}");
        public Task<List<WidgetInfo>> DiscoverWidgetsAsync(List<string>? searchPaths = null, CancellationToken ct = default) => Task.FromResult(new List<WidgetInfo>());
        public Task<string> SearchMarketplaceAsync(string query, string? category = null, CancellationToken ct = default) => Task.FromResult(_marketplaceResponse);
        public Task<string> CreateSnapshotAsync(string name, CancellationToken ct = default) => Task.FromResult("{}");
        public Task<string> ListSnapshotsAsync(CancellationToken ct = default) => Task.FromResult("{}");
        public Task<string> RestoreSnapshotAsync(string snapshotId, CancellationToken ct = default) => Task.FromResult("{}");
        public Task<string> DeleteSnapshotAsync(string snapshotId, CancellationToken ct = default) => Task.FromResult("{}");
        public Task<string> ExportSnapshotAsync(string snapshotId, string path, CancellationToken ct = default) => Task.FromResult("{}");
        public Task<string> ImportSnapshotAsync(string path, CancellationToken ct = default) => Task.FromResult("{}");
        public Task<string> GetSecurityAuditLogsAsync(CancellationToken ct = default) => Task.FromResult("{}");
        public Task<string> GetDiagnosticsAsync(CancellationToken ct = default) => Task.FromResult("{}");
        public Task<string> GetSubsystemHealthAsync(CancellationToken ct = default) => Task.FromResult("{}");
        public Task<string> GetCrashHistoryAsync(string? widgetId = null, CancellationToken ct = default) => Task.FromResult("{}");
        public Task<string> GetLaunchModeAsync(CancellationToken ct = default) => Task.FromResult("{}");
        public Task<string> ExitSafeModeAsync(CancellationToken ct = default) => Task.FromResult("{}");
        public Task<string> GetQuarantineListAsync(CancellationToken ct = default) => Task.FromResult("{}");
        public Task<string> ReleaseQuarantineAsync(string widgetId, CancellationToken ct = default) => Task.FromResult("{}");
        public Task<string> ListWidgetsAsync(CancellationToken ct = default) => Task.FromResult("{}");
        public Task<string> UpdateWidgetDisplayOptionsAsync(string widgetId, double? opacity = null, double? scale = null, bool? locked = null, bool? enabled = null, CancellationToken ct = default) => Task.FromResult("{}");
        public Task<string> QuickSwapWidgetAsync(string fromId, string toId, string mode = "position", CancellationToken ct = default) => Task.FromResult("{}");
        public Task<string> EnableWidgetAsync(string widgetId, CancellationToken ct = default) => Task.FromResult("{}");
        public Task<string> DisableWidgetAsync(string widgetId, CancellationToken ct = default) => Task.FromResult("{}");
        public Task<string> SetWidgetOpacityAsync(string widgetId, double opacity, CancellationToken ct = default) => Task.FromResult("{}");
        public Task<string> ResetWidgetConfigAsync(string widgetId, CancellationToken ct = default) => Task.FromResult("{}");
    }
}
