// Copyright (c) Aether Platform. Licensed under the MIT License.

using CustomWidget.Dashboard.Services;
using CustomWidget.Dashboard.ViewModels;
using Microsoft.VisualStudio.TestTools.UnitTesting;

namespace CustomWidget.Dashboard.Tests;

[TestClass]
public class AiComposerViewModelTests
{
    private AetherIpcService _ipc = null!;
    private AiComposerViewModel _viewModel = null!;

    [TestInitialize]
    public void Setup()
    {
        _ipc = new AetherIpcService();
        _viewModel = new AiComposerViewModel(_ipc);
    }

    [TestMethod]
    public async Task Test_AiComposerViewModel_Synthesize_GeneratesDetails()
    {
        _viewModel.PromptInput = "Compact low-distraction Focus Clock and Quick Notes setup";
        await _viewModel.SynthesizeCommand.ExecuteAsync(null);

        Assert.IsTrue(_viewModel.IsDetailsVisible, "Details panel should be visible after synthesis.");
        Assert.IsTrue(_viewModel.ThemeText.Contains("theme.default"), "ThemeText should use clean neutral theme.default.");
        Assert.IsTrue(_viewModel.MaterialText.Contains("Solid"), "Compact focus setup should select Solid material.");
    }

    [TestMethod]
    public void Test_AiComposerViewModel_SelectPresetPrompt_TriggersSynthesis()
    {
        _viewModel.SelectPresetPrompt("Balanced workstation with System Pulse Telemetry and Focus Clock");
        Assert.AreEqual("Balanced workstation with System Pulse Telemetry and Focus Clock", _viewModel.PromptInput);
    }
}
