// Copyright (c) Aether Platform. Licensed under the MIT License.

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using CustomWidget.Dashboard.Converters;
using CustomWidget.Dashboard.Models;
using CustomWidget.Dashboard.Services;
using CustomWidget.Dashboard.Services.Interfaces;
using CustomWidget.Dashboard.ViewModels;
using Microsoft.VisualStudio.TestTools.UnitTesting;

namespace CustomWidget.Dashboard.Tests;

/// <summary>
/// Verification tests for Iteration 1 (FR-028..FR-037 &amp; NFR-028..NFR-037):
/// Dynamic Multi-Theme Engine, WCAG 2.1 readability, JSON theme import/export,
/// atomic settings persistence, and zero hardcoded dark-only hex audit.
/// </summary>
[TestClass]
public class ThemeManagerAndVisualTests
{
    [TestMethod]
    public void Test_FR028_NFR028_ThemeManager_BuiltInThemesAndFastLookup()
    {
        var manager = new ThemeManagerService();
        var available = manager.AvailableThemes;

        Assert.IsTrue(available.Count >= 5, "Must include Dark, Light, System, Nord, High Contrast.");
        CollectionAssert.Contains(available.Select(t => t.Id).ToList(), "dark");
        CollectionAssert.Contains(available.Select(t => t.Id).ToList(), "light");
        CollectionAssert.Contains(available.Select(t => t.Id).ToList(), "system");
        CollectionAssert.Contains(available.Select(t => t.Id).ToList(), "nord");
        CollectionAssert.Contains(available.Select(t => t.Id).ToList(), "high_contrast");

        var sw = Stopwatch.StartNew();
        for (int i = 0; i < 100; i++)
        {
            Assert.IsTrue(manager.ApplyTheme(i % 2 == 0 ? "light" : "dark"));
        }
        sw.Stop();
        Assert.IsTrue(sw.ElapsedMilliseconds < 1600, $"100 theme switches must average <16ms each (total {sw.ElapsedMilliseconds}ms).");
    }

    [TestMethod]
    public void Test_FR029_NFR029_ActiveXamlPages_HaveZeroHardcodedHexBrushes()
    {
        var dir = new DirectoryInfo(AppContext.BaseDirectory);
        while (dir is not null && !File.Exists(Path.Combine(dir.FullName, "Cargo.toml")))
            dir = dir.Parent;

        Assert.IsNotNull(dir, "Workspace root must be discoverable from test directory.");
        string pagesDir = Path.Combine(dir.FullName, "src_gui", "CustomWidget.Dashboard", "Pages");
        var xamlFiles = Directory.GetFiles(pagesDir, "*.xaml");
        Assert.IsTrue(xamlFiles.Length >= 13, "All 13 dashboard XAML pages must exist.");

        var hexAttrRegex = new Regex(@"(Background|Foreground|BorderBrush|Fill)=""#[0-9A-Fa-f]{6,8}""", RegexOptions.Compiled);
        var violations = new List<string>();
        foreach (var file in xamlFiles)
        {
            string content = File.ReadAllText(file);
            foreach (Match m in hexAttrRegex.Matches(content))
            {
                violations.Add($"{Path.GetFileName(file)}: {m.Value}");
            }
        }

        Assert.AreEqual(0, violations.Count, $"Hardcoded hex brush attributes found in Pages XAML: {string.Join(", ", violations)}");
    }

    [TestMethod]
    public void Test_FR030_NFR030_RegisterTheme_ProgrammaticAndJsonImportExport_RejectsMalformed()
    {
        var manager = new ThemeManagerService();
        string? exportedDark = manager.ExportThemeJson("dark");
        Assert.IsFalse(string.IsNullOrWhiteSpace(exportedDark));

        string customJson = exportedDark!
            .Replace("\"id\": \"dark\"", "\"id\": \"emerald_custom\"")
            .Replace("\"display_name\": \"Dark\"", "\"display_name\": \"Emerald Custom\"")
            .Replace("\"accent\": \"#00B4FF\"", "\"accent\": \"#10B981\"");

        Assert.IsTrue(manager.RegisterThemeFromJson(customJson, out var errors), string.Join("; ", errors));
        Assert.IsNotNull(manager.GetTheme("emerald_custom"));
        Assert.IsTrue(manager.ApplyTheme("emerald_custom"));
        Assert.AreEqual("#10B981", manager.ActiveTheme.Accent);

        // NFR-030: Reject malformed hex without mutating active theme
        string badJson = customJson.Replace("\"accent\": \"#10B981\"", "\"accent\": \"NOT_A_HEX\"");
        Assert.IsFalse(manager.RegisterThemeFromJson(badJson, out var badErrors));
        Assert.IsTrue(badErrors.Count > 0);
        Assert.AreEqual("emerald_custom", manager.ActiveThemeId);
    }

    [TestMethod]
    public void Test_FR031_NFR031_AllBuiltInThemes_PassWcagReadabilityThresholds()
    {
        var manager = new ThemeManagerService();
        foreach (var theme in manager.AvailableThemes)
        {
            bool passes = manager.ValidateThemeReadability(theme.Id, out double cardRatio, out double surfaceRatio);
            Assert.IsTrue(passes,
                $"Theme '{theme.Id}' failed WCAG 2.1 readability: card={cardRatio}:1, surface={surfaceRatio}:1");
        }

        double hcRatio = manager.GetPrimaryContrastRatio("high_contrast");
        Assert.IsTrue(hcRatio >= 7.0, $"High Contrast must exceed WCAG AAA 7.0:1 (actual {hcRatio}:1)");
    }

    [TestMethod]
    public void Test_FR032_NFR032_SettingsViewModel_PersistsThemeAtomicallyAndRecoversFromCorruption()
    {
        string tempDir = Path.Combine(Path.GetTempPath(), $"aether_theme_test_{Guid.NewGuid():N}");
        Directory.CreateDirectory(tempDir);
        string settingsPath = Path.Combine(tempDir, "settings.json");

        try
        {
            // Corrupt JSON recovery
            File.WriteAllText(settingsPath, "{ invalid json !!!");
            var ipc = new AetherIpcService();
            var poller = new TelemetryPollerService(ipc);
            var themes = new ThemeManagerService();

            var vm1 = new SettingsViewModel(ipc, poller, null, themes, settingsPath);
            Assert.AreEqual("dark", vm1.SelectedThemeId, "Corrupt settings must safely fall back to dark.");

            // Atomic save of light theme + zero leftover .tmp file
            vm1.SelectedThemeId = "light";
            Assert.IsFalse(File.Exists(settingsPath + ".tmp"), "Atomic save must not leave .tmp residue.");

            var vm2 = new SettingsViewModel(ipc, poller, null, themes, settingsPath);
            Assert.AreEqual("light", vm2.SelectedThemeId, "Theme selection must persist across sessions.");
        }
        finally
        {
            if (Directory.Exists(tempDir)) Directory.Delete(tempDir, true);
        }
    }

    [TestMethod]
    public void Test_FR033_FR034_FR035_FR036_FR037_DynamicThemePropagationAcrossViewModels()
    {
        var ipc = new AetherIpcService();
        var poller = new TelemetryPollerService(ipc);
        var themes = new ThemeManagerService();

        // FR-033: Dynamic themes exposed in SettingsViewModel without XAML edits
        var settingsVm = new SettingsViewModel(ipc, poller, null, themes, Path.Combine(Path.GetTempPath(), $"aether_s_{Guid.NewGuid():N}.json"));
        Assert.IsTrue(settingsVm.ThemeOptions.Contains("Light"));
        Assert.IsTrue(settingsVm.ThemeOptions.Contains("Nord"));
        Assert.IsTrue(settingsVm.ThemeOptions.Contains("High Contrast"));

        // FR-034: PerformanceViewModel updates axes on theme switch
        using var perfVm = new PerformanceViewModel(poller, themes);
        themes.ApplyTheme("light");
        Assert.IsNotNull(perfVm.PercentYAxes[0].LabelsPaint);

        // FR-035: HealthToColorConverter resolves theme-aware resource keys cleanly for foreground & Bg parameter
        Assert.AreEqual("AetherSuccessBrush", HealthToColorConverter.ResolveResourceKey("Healthy", false));
        Assert.AreEqual("AetherBadgeWarningBgBrush", HealthToColorConverter.ResolveResourceKey("Degraded", true));
        Assert.AreEqual("AetherErrorBrush", HealthToColorConverter.ResolveResourceKey("Failed", false));
        var conv = new HealthToColorConverter();
        Assert.IsNotNull(conv.Convert("Healthy", typeof(object), null!, "en-US"));
        Assert.IsNotNull(conv.Convert("Degraded", typeof(object), "Bg", "en-US"));

        // FR-036: DesignTokensViewModel reflects active light palette & live WCAG contrast
        using var tokensVm = new DesignTokensViewModel(ipc, themes);
        Assert.AreEqual("light", tokensVm.SelectedThemeId);
        Assert.IsTrue(tokensVm.IsWcagPassed);
        Assert.IsTrue(tokensVm.ColorTokens.Any(t => t.Value == themes.ActiveTheme.Card));

        // FR-037: OverviewViewModel cycles through ThemeManagerService
        using var overviewVm = new OverviewViewModel(poller, ipc, themes);
        string before = themes.ActiveThemeId;
        overviewVm.ToggleThemeCommand.Execute(null);
        Assert.AreNotEqual(before, themes.ActiveThemeId);
    }
}
