// Copyright (c) Aether Platform. Licensed under the MIT License.

using System.Text.Json;
using CustomWidget.Dashboard.IPCClient;
using CustomWidget.Dashboard.Models;
using CustomWidget.Dashboard.Services;
using CustomWidget.Dashboard.ViewModels;
using Microsoft.VisualStudio.TestTools.UnitTesting;

namespace CustomWidget.Dashboard.Tests;

[TestClass]
public class RegressionAndWorkflowTests
{
    [TestMethod]
    public async Task Test_Reg_NamedPipeClient_EmptyAndWhitespaceCommands_ReturnErrorJson()
    {
        var client = new NamedPipeClient();
        string emptyResp = await client.SendCommandAsync("");
        string wsResp = await client.SendCommandAsync("   \t\n  ");

        Assert.IsTrue(emptyResp.Contains("\"status\": \"error\""));
        Assert.IsTrue(wsResp.Contains("\"status\": \"error\""));
    }

    [TestMethod]
    public void Test_Reg_NamedPipeClient_BuildErrorJson_EscapesSpecialCharactersToValidJson()
    {
        string json = NamedPipeClient.BuildErrorJson("Path C:\\Aether\\\"bad\"\nline2\r");
        using var doc = JsonDocument.Parse(json);
        Assert.AreEqual("error", doc.RootElement.GetProperty("status").GetString());
        Assert.IsTrue(doc.RootElement.GetProperty("message").GetString()!.Contains("C:\\Aether"));
    }

    [TestMethod]
    public void Test_Reg_NamedPipeClient_FrameCommand_AppendsSingleNewline()
    {
        Assert.AreEqual("\"GetStatus\"\n", NamedPipeClient.FrameCommand("\"GetStatus\""));
        Assert.AreEqual("\"GetStatus\"\n", NamedPipeClient.FrameCommand("\"GetStatus\"\n"));
    }

    [TestMethod]
    public async Task Test_Reg_MarketplaceViewModel_ExposesOnlyThreeNewPluginsAndZeroLegacy()
    {
        var ipc = new AetherIpcService();
        var vm = new MarketplaceViewModel(ipc);
        await vm.LoadCatalogAsync();

        var ids = vm.FilteredPackages.Select(p => p.Id).ToList();
        Assert.AreEqual(3, ids.Count);
        CollectionAssert.Contains(ids, "aether.plugin.system_pulse");
        CollectionAssert.Contains(ids, "aether.plugin.focus_clock");
        CollectionAssert.Contains(ids, "aether.plugin.quick_notes");
        Assert.IsFalse(ids.Any(id => id.Contains("weather") || id.Contains("perf_monitor") || id.Contains("crypto")));
    }

    [TestMethod]
    public async Task Test_Reg_MarketplaceViewModel_SearchAndCategoryFiltering()
    {
        var ipc = new AetherIpcService();
        var vm = new MarketplaceViewModel(ipc);
        await vm.LoadCatalogAsync();

        vm.SelectedCategory = "Utilities";
        Assert.AreEqual(1, vm.FilteredPackages.Count);
        Assert.AreEqual("aether.plugin.quick_notes", vm.FilteredPackages[0].Id);

        vm.SelectedCategory = "All";
        vm.SearchQuery = "nonexistent_widget_xyz";
        Assert.AreEqual(0, vm.FilteredPackages.Count);
    }

    [TestMethod]
    public async Task Test_Reg_AiComposerViewModel_UsesNeutralDefaultThemeWithoutLegacyPresets()
    {
        var ipc = new AetherIpcService();
        var vm = new AiComposerViewModel(ipc)
        {
            PromptInput = "Balanced desktop setup with System Pulse Telemetry"
        };
        await vm.SynthesizeCommand.ExecuteAsync(null);

        Assert.IsTrue(vm.ThemeText.Contains("theme.default"));
        Assert.IsFalse(vm.ThemeText.Contains("cyberpunk", StringComparison.OrdinalIgnoreCase));
        Assert.IsFalse(vm.ThemeText.Contains("aero", StringComparison.OrdinalIgnoreCase));
    }

    [TestMethod]
    public async Task Test_Reg_WidgetsViewModel_BatchLockUnlockAndResetOpacity()
    {
        var ipc = new AetherIpcService();
        var poller = new TelemetryPollerService(ipc);
        var settings = new WidgetSettingsService(ipc);
        var vm = new WidgetsViewModel(ipc, poller, settings);

        var id1 = "reg_w1_" + Guid.NewGuid().ToString("N")[..8];
        var id2 = "reg_w2_" + Guid.NewGuid().ToString("N")[..8];
        vm.Widgets.Clear();
        vm.Widgets.Add(new WidgetInfo { Id = id1, Name = "Pulse", Opacity = 0.4, IsLocked = false });
        vm.Widgets.Add(new WidgetInfo { Id = id2, Name = "Notes", Opacity = 0.7, IsLocked = false });

        await vm.LockAllWidgetsAsync();
        Assert.IsTrue(vm.Widgets.All(w => w.IsLocked));

        await vm.UnlockAllWidgetsAsync();
        Assert.IsTrue(vm.Widgets.All(w => !w.IsLocked));

        await vm.ResetAllOpacityAsync();
        Assert.IsTrue(vm.Widgets.All(w => Math.Abs(w.Opacity - 1.0) < 0.001));
    }

    [TestMethod]
    public async Task Test_Reg_SnapshotsViewModel_CreateAndDeleteLifecycle()
    {
        var ipc = new AetherIpcService();
        var vm = new SnapshotsViewModel(ipc);
        await vm.LoadSnapshotsAsync();
        int initial = vm.Snapshots.Count;

        vm.NewSnapshotName = "CI Regression Baseline";
        await vm.CreateSnapshotCommand.ExecuteAsync(null);
        Assert.AreEqual(initial + 1, vm.Snapshots.Count);

        var created = vm.Snapshots[0];
        Assert.AreEqual("CI Regression Baseline", created.Name);

        await vm.DeleteSnapshotCommand.ExecuteAsync(created);
        Assert.AreEqual(initial, vm.Snapshots.Count);
    }
}
