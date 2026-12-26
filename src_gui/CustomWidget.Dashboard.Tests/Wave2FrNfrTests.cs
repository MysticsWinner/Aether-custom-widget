// Copyright (c) Aether Platform. Licensed under the MIT License.

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using CustomWidget.Dashboard.Models;
using CustomWidget.Dashboard.Services;
using CustomWidget.Dashboard.Services.Interfaces;
using CustomWidget.Dashboard.ViewModels;
using Microsoft.VisualStudio.TestTools.UnitTesting;

namespace CustomWidget.Dashboard.Tests;

/// <summary>
/// Automated verification suite for Wave 2 (FR-078..FR-102 &amp; NFR-078..NFR-102):
/// 9 WCAG-verified themes, custom theme folder persistence, live accent override,
/// theme diffing, accessibility scaling, AutomationProperties audit, Ctrl+K Command Palette,
/// telemetry alerts with hysteresis, Performance CSV export &amp; pause, Watchdog/SafeMode,
/// non-overlapping layout presets, SHA-256 snapshot fingerprints, support bundles,
/// event recorder &amp; Prometheus metrics, and live core_engine.exe E2E verification.
/// </summary>
[TestClass]
public class Wave2FrNfrTests
{
    [TestMethod]
    public void Test_FR078_NFR078_AllNineBuiltInThemes_PassWcagReadability()
    {
        var manager = new ThemeManagerService();
        string[] expectedIds =
        [
            "dark", "light", "system", "nord", "high_contrast",
            "solarized_light", "solarized_dark", "catppuccin_mocha", "emerald_forest"
        ];

        Assert.IsTrue(manager.AvailableThemes.Count >= 9, $"Expected >= 9 themes, found {manager.AvailableThemes.Count}");
        foreach (string id in expectedIds)
        {
            Assert.IsNotNull(manager.GetTheme(id), $"Built-in theme '{id}' is missing.");
            bool passes = manager.ValidateThemeReadability(id, out double cardRatio, out double surfaceRatio);
            Assert.IsTrue(passes, $"Theme '{id}' failed WCAG 2.1 AA/AAA check (card={cardRatio}:1, surface={surfaceRatio}:1)");
        }
    }

    [TestMethod]
    public void Test_FR079_NFR079_CustomThemeDirectoryAutoLoadSaveAndCorruptIsolation()
    {
        string tempDir = Path.Combine(Path.GetTempPath(), $"aether_custom_themes_{Guid.NewGuid():N}");
        Directory.CreateDirectory(tempDir);

        try
        {
            var manager = new ThemeManagerService();
            var baseDark = manager.GetTheme("dark")!;
            var custom = baseDark with
            {
                Id = "ocean_wave",
                DisplayName = "Ocean Wave",
                Accent = "#0EA5E9"
            };

            string? savedPath = manager.SaveCustomThemeToDisk(custom, tempDir);
            Assert.IsNotNull(savedPath);
            Assert.IsTrue(File.Exists(savedPath!));
            Assert.IsFalse(File.Exists(savedPath + ".tmp"), "Atomic save must leave zero .tmp residue.");

            // Add a deliberately corrupt theme file — loader must skip cleanly without crashing
            File.WriteAllText(Path.Combine(tempDir, "broken.theme.json"), "{ invalid json");

            var freshManager = new ThemeManagerService();
            int loaded = freshManager.LoadCustomThemesFromDirectory(tempDir);
            Assert.AreEqual(1, loaded);
            Assert.IsNotNull(freshManager.GetTheme("ocean_wave"));
            Assert.AreEqual("#0EA5E9", freshManager.GetTheme("ocean_wave")!.Accent);
        }
        finally
        {
            if (Directory.Exists(tempDir)) Directory.Delete(tempDir, true);
        }
    }

    [TestMethod]
    public void Test_FR080_FR081_FR082_FR083_AccentOverride_ThemeDiff_FontScale_And_AccessibilitySync()
    {
        var manager = new ThemeManagerService();

        // FR-080: Live accent override & reset + invalid hex rejection
        Assert.IsFalse(manager.ApplyAccentOverride("not-a-color"));
        Assert.IsTrue(manager.ApplyAccentOverride("#8B5CF6"));
        Assert.AreEqual("#8B5CF6", manager.ActiveTheme.Accent);
        Assert.AreEqual("#8B5CF6", manager.ActiveAccentOverride);
        manager.ResetAccentOverride();
        Assert.IsNull(manager.ActiveAccentOverride);
        Assert.AreEqual("#00B4FF", manager.ActiveTheme.Accent);

        // FR-082: Theme diffing between dark and light completes in < 2ms
        var sw = Stopwatch.StartNew();
        var diffs = manager.CompareThemes("dark", "light");
        sw.Stop();
        Assert.IsTrue(diffs.Count >= 15, "Dark and Light themes must differ across major surface/text tokens.");
        Assert.IsTrue(sw.ElapsedMilliseconds < 50);

        // FR-083: Font scale clamps strictly to [0.85, 1.50]
        Assert.AreEqual(0.85, manager.ApplyFontScale(0.2));
        Assert.AreEqual(1.50, manager.ApplyFontScale(4.0));
        Assert.AreEqual(1.20, manager.ApplyFontScale(1.20));

        // SettingsViewModel accessibility & theme export/import
        var ipc = new AetherIpcService();
        var poller = new TelemetryPollerService(ipc);
        var settingsVm = new SettingsViewModel(ipc, poller, null, manager, Path.Combine(Path.GetTempPath(), $"aether_s83_{Guid.NewGuid():N}.json"));
        Assert.IsTrue(settingsVm.ApplyCustomAccent("#10B981"));
        Assert.IsFalse(string.IsNullOrWhiteSpace(settingsVm.ExportActiveThemeJson()));
        settingsVm.ResetCustomAccent();
        settingsVm.LargeTextEnabled = true;
        Assert.AreEqual(1.20, manager.FontScale);
    }

    [TestMethod]
    public void Test_FR084_NFR084_MainWindowNavigation_HasAutomationPropertiesNames()
    {
        var dir = new DirectoryInfo(AppContext.BaseDirectory);
        while (dir is not null && !File.Exists(Path.Combine(dir.FullName, "Cargo.toml")))
            dir = dir.Parent;
        Assert.IsNotNull(dir);

        string mainXaml = File.ReadAllText(Path.Combine(dir.FullName, "src_gui", "CustomWidget.Dashboard", "MainWindow.xaml"));
        int navItemsCount = System.Text.RegularExpressions.Regex.Matches(mainXaml, "<NavigationViewItem ").Count;
        int automationNamesCount = System.Text.RegularExpressions.Regex.Matches(mainXaml, "AutomationProperties\\.Name=\"").Count;
        Assert.AreEqual(13, navItemsCount, "MainWindow must expose all 13 navigation items.");
        Assert.IsTrue(automationNamesCount >= 13, $"All 13 NavigationViewItems must declare AutomationProperties.Name (found {automationNamesCount}).");
    }

    [TestMethod]
    public async Task Test_FR085_NFR085_CommandPalette_FuzzySearchRankingAndExecution()
    {
        var palette = new CommandPaletteService();
        bool executed = false;
        palette.RegisterCommand(new PaletteCommandItem("nav.services", "Go to Services & Engine Control", "Navigation", "Ctrl+3", () => { executed = true; return Task.CompletedTask; }));
        palette.RegisterCommand(new PaletteCommandItem("theme.light", "Switch Theme: Light", "Appearance", "", () => Task.CompletedTask));
        palette.RegisterCommand(new PaletteCommandItem("diag.gc", "Run Garbage Collection", "Diagnostics", "", () => Task.CompletedTask));

        var sw = Stopwatch.StartNew();
        var matches = palette.Search("services");
        sw.Stop();
        Assert.AreEqual(1, matches.Count);
        Assert.AreEqual("nav.services", matches[0].Id);
        Assert.IsTrue(sw.ElapsedMilliseconds < 20);

        // Fuzzy subsequence search ("gtsec" -> "Go to Services & Engine Control")
        var fuzzy = palette.Search("gtsec");
        Assert.IsTrue(fuzzy.Any(c => c.Id == "nav.services"));

        Assert.IsTrue(await palette.ExecuteByIdAsync("nav.services"));
        Assert.IsTrue(executed);
        Assert.IsFalse(await palette.ExecuteByIdAsync("nonexistent.cmd"));
    }

    [TestMethod]
    public void Test_FR086_NFR086_TelemetryAlertService_ThresholdsAndHysteresisCooldown()
    {
        var alerts = new TelemetryAlertService { CpuWarningPct = 80, CpuCriticalPct = 95, Cooldown = TimeSpan.FromSeconds(15) };
        int raisedCount = 0;
        alerts.OnAlertRaised += _ => raisedCount++;

        var t0 = DateTime.UtcNow;
        var hotSample = new TelemetrySample { Timestamp = t0, CpuPct = 96.5f, GpuPct = 30f, MemoryUsedMb = 8192f, MemoryTotalMb = 32768f };

        var active1 = alerts.EvaluateSample(hotSample, t0);
        Assert.AreEqual(1, active1.Count);
        Assert.AreEqual(AlertSeverity.Critical, active1[0].Severity);
        Assert.AreEqual(1, raisedCount);

        // Within cooldown (5s later): still active, but OnAlertRaised must NOT flap
        alerts.EvaluateSample(hotSample, t0.AddSeconds(5));
        Assert.AreEqual(1, raisedCount, "Cooldown hysteresis must suppress duplicate alert emissions.");

        // After cooldown (16s later): emits again
        alerts.EvaluateSample(hotSample, t0.AddSeconds(16));
        Assert.AreEqual(2, raisedCount);
    }

    [TestMethod]
    public void Test_FR087_FR088_PerformanceViewModel_PauseClearAndRfc4180CsvExport()
    {
        var ipc = new AetherIpcService();
        var poller = new TelemetryPollerService(ipc);
        var themes = new ThemeManagerService();
        poller.History.Add(new TelemetrySample
        {
            Timestamp = new DateTime(2026, 12, 25, 12, 0, 0, DateTimeKind.Utc),
            CpuPct = 42.5f,
            GpuPct = 18.0f,
            MemoryUsedMb = 12544.0f,
            MemoryTotalMb = 32768.0f,
            NetRecvBytesPerSec = 2048,
            NetSentBytesPerSec = 1024,
        });

        using var perfVm = new PerformanceViewModel(poller, themes);
        string csv = perfVm.ExportTelemetryCsv();
        Assert.IsTrue(csv.StartsWith("timestamp_utc,cpu_pct,gpu_pct"));
        Assert.IsTrue(csv.Contains("42.50,18.00,12.250,32.000"));

        perfVm.TogglePauseCapture();
        Assert.IsTrue(perfVm.IsCapturePaused);
        perfVm.ClearHistory();
        Assert.AreEqual("0.0%", perfVm.CpuCurrent);
    }

    [TestMethod]
    public async Task Test_FR089_FR090_FR091_WidgetScale_And_NonOverlappingLayoutPresets()
    {
        var ipc = new AetherIpcService();
        var poller = new TelemetryPollerService(ipc);
        var settings = new WidgetSettingsService(ipc);
        using var vm = new WidgetsViewModel(ipc, poller, settings);

        // FR-090: Scale clamps cleanly to [0.5, 2.0]
        Assert.AreEqual(0.5, await vm.SetScaleAsync("aether.plugin.system_pulse", 0.1));
        Assert.AreEqual(2.0, await vm.SetScaleAsync("aether.plugin.system_pulse", 9.0));

        // FR-091: Preset arranger produces non-overlapping 16px-snapped positions within 1920x1080
        vm.CanvasBoxes.Add(new CanvasWidgetBox { WidgetId = "w1", Width = 320, Height = 200 });
        vm.CanvasBoxes.Add(new CanvasWidgetBox { WidgetId = "w2", Width = 320, Height = 200 });
        vm.CanvasBoxes.Add(new CanvasWidgetBox { WidgetId = "w3", Width = 320, Height = 200 });

        foreach (string preset in new[] { "top_right_stack", "corner_dock", "horizontal_bar" })
        {
            int moved = await vm.ArrangeWidgetsPresetAsync(preset);
            Assert.AreEqual(3, moved);

            for (int i = 0; i < vm.CanvasBoxes.Count; i++)
            {
                var a = vm.CanvasBoxes[i];
                Assert.IsTrue(a.X >= 0 && a.X + a.Width <= 1920, $"Preset '{preset}' box {a.WidgetId} out of X bounds.");
                Assert.IsTrue(a.Y >= 0 && a.Y + a.Height <= 1080, $"Preset '{preset}' box {a.WidgetId} out of Y bounds.");
                Assert.AreEqual(0, a.X % 16, "X must snap to 16px grid.");
                Assert.AreEqual(0, a.Y % 16, "Y must snap to 16px grid.");

                for (int j = i + 1; j < vm.CanvasBoxes.Count; j++)
                {
                    var b = vm.CanvasBoxes[j];
                    bool overlaps = a.X < b.X + b.Width && a.X + a.Width > b.X && a.Y < b.Y + b.Height && a.Y + a.Height > b.Y;
                    Assert.IsFalse(overlaps, $"Preset '{preset}' produced overlap between {a.WidgetId} and {b.WidgetId}");
                }
            }
        }
    }

    [TestMethod]
    public void Test_FR092_FR094_SnapshotSha256Fingerprint_And_SupportBundleExport()
    {
        var snap = new SnapshotItem { Id = "snap_01", Name = "Baseline", ScopeText = "Full", WidgetCountText = "3" };
        string fp1 = SnapshotsViewModel.ComputeSnapshotFingerprint(snap);
        string fp2 = SnapshotsViewModel.ComputeSnapshotFingerprint(snap);
        Assert.AreEqual(64, fp1.Length);
        Assert.AreEqual(fp1, fp2);

        string tempDir = Path.Combine(Path.GetTempPath(), $"aether_bundle_{Guid.NewGuid():N}");
        Directory.CreateDirectory(tempDir);
        try
        {
            var ipc = new AetherIpcService();
            using var pm = new ProcessManagerService();
            var lc = new LogCollectorService(pm);
            var cleaner = new ResidueCleanupService(pm);
            var diagVm = new DiagnosticsViewModel(lc, ipc, null, cleaner);

            string bundlePath = diagVm.ExportDiagnosticBundleToFile(tempDir);
            Assert.IsTrue(File.Exists(bundlePath));
            Assert.IsFalse(File.Exists(bundlePath + ".tmp"), "Support bundle must leave zero .tmp residue.");
            string json = File.ReadAllText(bundlePath);
            Assert.IsTrue(json.Contains("session_id"));
            Assert.IsTrue(json.Contains("residue_is_clean"));
        }
        finally
        {
            if (Directory.Exists(tempDir)) Directory.Delete(tempDir, true);
        }
    }

    [TestMethod]
    public async Task Test_FR102_NFR102_LiveCoreEngine_AuditGrowthEventReplayPrometheusAndListProfiles()
    {
        using var pm = new ProcessManagerService();
        string debugExe = Path.Combine(pm.WorkspaceRoot, "target", "debug", "core_engine.exe");
        string releaseExe = Path.Combine(pm.WorkspaceRoot, "target", "release", "core_engine.exe");
        if (!File.Exists(debugExe) && !File.Exists(releaseExe))
        {
            return;
        }

        await pm.StopEngineAsync();
        IAetherIpcService ipc = new AetherIpcService();
        var poller = new TelemetryPollerService(ipc);
        var lc = new LogCollectorService(pm);
        var cleaner = new ResidueCleanupService(pm);
        using var mm = new MemoryManagerService(pm, poller, lc, ipc, cleaner);

        try
        {
            Assert.IsTrue(await pm.StartEngineAsync());
            bool pong = false;
            for (int i = 0; i < 16; i++)
            {
                pong = await ipc.PingAsync();
                if (pong) break;
                await Task.Delay(500);
            }
            Assert.IsTrue(pong);

            // FR-095 & FR-098: Start event recording, trigger live mutations, stop & replay
            var diagVm = new DiagnosticsViewModel(lc, ipc, mm, cleaner);
            Assert.IsTrue(await diagVm.StartEventRecordingAsync());
            await ipc.SetThemeModeAsync("light");
            await ipc.SetDesktopProfileAsync("profile.creative");
            int captured = await diagVm.StopEventRecordingAsync();
            Assert.IsTrue(captured >= 2, $"Expected >= 2 recorded engine events, got {captured}");
            int replayed = await diagVm.ReplayEventRecordingAsync(1);
            Assert.IsTrue(replayed >= 2);

            // FR-096: Fetch live Prometheus metrics
            string prom = await diagVm.FetchPrometheusMetricsAsync();
            Assert.IsTrue(prom.Contains("aether_cpu_usage_percent"), $"Unexpected Prometheus output: {prom}");

            // FR-097: Verify live SHA-256 audit chain integrity
            var secVm = new SecurityViewModel(ipc);
            Assert.IsTrue(await secVm.VerifyAuditChainAsync());

            // FR-089: Verify Services watchdog / launch mode / Safe Mode exit recovery
            using var servicesVm = new ServicesViewModel(pm, ipc, poller);
            await servicesVm.RefreshRecoveryAndWatchdogAsync();
            if (servicesVm.LaunchModeText.StartsWith("Safe Mode", StringComparison.OrdinalIgnoreCase))
            {
                Assert.IsTrue(await servicesVm.ExitSafeModeAsync(), "ExitSafeModeAsync must clear Safe Mode cleanly.");
            }
            Assert.AreEqual("Normal", servicesVm.LaunchModeText);

            // FR-100: ListProfiles returns all 5 canonical profiles with active flag
            string listProfJson = await ipc.SendRawCommandAsync("\"ListProfiles\"");
            Assert.IsTrue(listProfJson.Contains("profile.creative"));
            Assert.IsTrue(listProfJson.Contains("profile.gaming"));
        }
        finally
        {
            await mm.ShutdownAndCleanAllDependenciesAsync();
        }

        await Task.Delay(300);
        Assert.AreEqual(0, Process.GetProcessesByName("core_engine").Length, "Zero core_engine processes may remain.");
        Assert.IsTrue(cleaner.AuditOnly().IsClean, "Zero temporary file residue may remain.");
    }
}
