// Copyright (c) Aether Platform. Licensed under the MIT License.

using CustomWidget.Dashboard.Services;
using CustomWidget.Dashboard.ViewModels;
using Microsoft.VisualStudio.TestTools.UnitTesting;

namespace CustomWidget.Dashboard.Tests;

[TestClass]
public class SecurityViewModelTests
{
    private AetherIpcService _ipc = null!;
    private SecurityViewModel _viewModel = null!;

    [TestInitialize]
    public void Setup()
    {
        _ipc = new AetherIpcService();
        _viewModel = new SecurityViewModel(_ipc);
    }

    [TestMethod]
    public async Task Test_SecurityViewModel_Initialization_PopulatesCapabilitiesAndAudits()
    {
        await _viewModel.LoadSecurityStatusAsync();
        Assert.IsTrue(_viewModel.Capabilities.Count > 0, "Capability manifest tokens list should be populated.");
        Assert.IsTrue(_viewModel.AuditLogs.Count > 0, "Security audit log stream should be populated.");
    }

    [TestMethod]
    public void Test_CapabilityTokenItem_CategoryTextFormat()
    {
        var item = new CapabilityTokenItem { Category = "Hardware Telemetry" };
        Assert.AreEqual("(Hardware Telemetry)", item.CategoryText);
    }

    [TestMethod]
    public async Task Test_SecurityViewModel_ConcurrentLoads_AreSerializedWithoutCollectionCorruption()
    {
        // Regression test for CI race where constructor fire-and-forget LoadSecurityStatusAsync()
        // and explicit LoadSecurityStatusAsync() completed simultaneously off-UI-thread and corrupted
        // ObservableCollection<T> backing arrays.
        var tasks = new Task[8];
        for (int i = 0; i < tasks.Length; i++)
            tasks[i] = _viewModel.LoadSecurityStatusAsync();

        await Task.WhenAll(tasks);

        Assert.AreEqual(5, _viewModel.Capabilities.Count, "Capabilities must remain intact after concurrent loads.");
        Assert.IsTrue(_viewModel.AuditLogs.Count > 0, "AuditLogs must remain populated after concurrent loads.");
        Assert.IsFalse(_viewModel.IsBusy, "IsBusy must be false once all concurrent loads settle.");
    }
}
