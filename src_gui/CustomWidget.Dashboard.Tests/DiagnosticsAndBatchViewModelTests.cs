// Copyright (c) Aether Platform. Licensed under the MIT License.

using CustomWidget.Dashboard.Models;
using CustomWidget.Dashboard.Services;
using CustomWidget.Dashboard.ViewModels;
using Microsoft.VisualStudio.TestTools.UnitTesting;

namespace CustomWidget.Dashboard.Tests;

[TestClass]
public class DiagnosticsAndBatchViewModelTests
{
    [TestMethod]
    public void Test_FR019_DiagnosticsViewModel_FiltersAndExportsLogs()
    {
        var proc = new ProcessManagerService();
        var logCollector = new LogCollectorService(proc);
        var ipc = new AetherIpcService();
        var vm = new DiagnosticsViewModel(logCollector, ipc);

        logCollector.AddManualEntry("INFO", "telemetry", "Telemetry tick nominal");
        logCollector.AddManualEntry("WARN", "ipc_pipe", "IPC reconnect retry");
        logCollector.AddManualEntry("ERROR", "renderer", "Direct2D surface lost");

        Assert.AreEqual(3, vm.FilteredEntries.Count);

        vm.SelectedLogLevel = "WARN";
        Assert.AreEqual(1, vm.FilteredEntries.Count);
        Assert.AreEqual("ipc_pipe", vm.FilteredEntries[0].Target);

        vm.SelectedLogLevel = "All";
        vm.SearchFilter = "Direct2D";
        Assert.AreEqual(1, vm.FilteredEntries.Count);

        string exported = vm.ExportLogsToText();
        Assert.IsTrue(exported.Contains("[ERROR] renderer: Direct2D surface lost"));
        Assert.IsFalse(exported.Contains("Telemetry tick nominal"));
    }

    [TestMethod]
    public async Task Test_FR020_WidgetsViewModel_BatchLockUnlockAndResetOpacity()
    {
        var ipc = new AetherIpcService();
        var poller = new TelemetryPollerService(ipc);
        var settings = new WidgetSettingsService(ipc);
        var vm = new WidgetsViewModel(ipc, poller, settings);

        var id1 = "fr020_cpu_" + Guid.NewGuid().ToString("N")[..8];
        var id2 = "fr020_gpu_" + Guid.NewGuid().ToString("N")[..8];

        vm.Widgets.Clear();
        vm.Widgets.Add(new WidgetInfo { Id = id1, Name = "CPU", Opacity = 0.55, IsLocked = false });
        vm.Widgets.Add(new WidgetInfo { Id = id2, Name = "GPU", Opacity = 0.40, IsLocked = false });

        await vm.LockAllWidgetsAsync();
        Assert.IsTrue(vm.Widgets.All(w => w.IsLocked));
        Assert.IsTrue(settings.Load(id1).Locked);
        Assert.IsTrue(settings.Load(id2).Locked);

        await vm.UnlockAllWidgetsAsync();
        Assert.IsTrue(vm.Widgets.All(w => !w.IsLocked));
        Assert.IsFalse(settings.Load(id1).Locked);

        await vm.ResetAllOpacityAsync();
        Assert.IsTrue(vm.Widgets.All(w => Math.Abs(w.Opacity - 1.0) < 0.001));
        Assert.AreEqual(1.0, settings.Load(id1).Opacity, 0.01);
        Assert.AreEqual(1.0, settings.Load(id2).Opacity, 0.01);
    }
}
