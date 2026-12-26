// Copyright (c) Aether Platform. Licensed under the MIT License.

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using CustomWidget.Dashboard.Services.Interfaces;

namespace CustomWidget.Dashboard.Services;

/// <summary>
/// Audits and removes stale temporary artifacts (<c>*.tmp</c>, <c>*.aether.lock</c>, <c>*.partial</c>)
/// across runtime directories while strictly preserving user configs (<c>settings.json</c>) and active <c>.log</c> files (FR-072).
/// </summary>
public sealed class ResidueCleanupService : IResidueCleanupService
{
    private const string LogSource = "ResidueCleanup";

    private static readonly string[] StalePatterns = ["*.tmp", "*.partial", "*.aether.lock"];
    private readonly IProcessManagerService? _processManager;

    public ResidueCleanupService(IProcessManagerService? processManager = null)
    {
        _processManager = processManager;
        DashboardLogger.Debug(LogSource, "ResidueCleanupService initialized");
    }

    public ResidueAuditReport CleanStaleArtifacts(IEnumerable<string>? additionalDirectories = null)
        => ExecuteScan(deleteMatches: true, additionalDirectories);

    public ResidueAuditReport AuditOnly(IEnumerable<string>? additionalDirectories = null)
        => ExecuteScan(deleteMatches: false, additionalDirectories);

    private ResidueAuditReport ExecuteScan(bool deleteMatches, IEnumerable<string>? additionalDirectories)
    {
        var sw = Stopwatch.StartNew();
        var dirs = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

        if (additionalDirectories is not null)
        {
            foreach (var d in additionalDirectories)
            {
                if (!string.IsNullOrWhiteSpace(d) && Directory.Exists(d))
                    dirs.Add(Path.GetFullPath(d));
            }
        }
        else
        {
            if (Directory.Exists(AppContext.BaseDirectory))
                dirs.Add(Path.GetFullPath(AppContext.BaseDirectory));

            if (_processManager is not null)
            {
                string logsDir = Path.Combine(_processManager.WorkspaceRoot, "logs");
                if (Directory.Exists(logsDir))
                    dirs.Add(Path.GetFullPath(logsDir));
            }

            string localAether = Path.Combine(
                Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                "Aether");
            if (Directory.Exists(localAether))
                dirs.Add(Path.GetFullPath(localAether));
        }

        var removed = new List<string>();
        var remaining = new List<string>();

        foreach (var dir in dirs)
        {
            foreach (var pattern in StalePatterns)
            {
                string[] matches;
                try
                {
                    matches = Directory.GetFiles(dir, pattern, SearchOption.TopDirectoryOnly);
                }
                catch (Exception ex)
                {
                    DashboardLogger.Warn(LogSource, $"Failed to enumerate '{pattern}' in '{dir}': {ex.Message}");
                    continue;
                }

                foreach (var file in matches)
                {
                    // Never delete active logs or primary settings files
                    if (file.EndsWith(".log", StringComparison.OrdinalIgnoreCase)
                        || Path.GetFileName(file).Equals("settings.json", StringComparison.OrdinalIgnoreCase))
                    {
                        continue;
                    }

                    if (deleteMatches)
                    {
                        try
                        {
                            File.Delete(file);
                            removed.Add(file);
                            DashboardLogger.Info(LogSource, $"Removed stale temporary residue: {file}");
                        }
                        catch (Exception ex)
                        {
                            remaining.Add(file);
                            DashboardLogger.Warn(LogSource, $"Could not delete residue '{file}': {ex.Message}");
                        }
                    }
                    else
                    {
                        remaining.Add(file);
                    }
                }
            }
        }

        sw.Stop();
        var report = new ResidueAuditReport(
            ScannedDirectories: dirs.ToList(),
            RemovedFiles: removed,
            RemainingTemporaryFiles: remaining,
            ElapsedMs: sw.ElapsedMilliseconds);

        DashboardLogger.Info(
            LogSource,
            $"Residue {(deleteMatches ? "cleanup" : "audit")} completed in {report.ElapsedMs}ms " +
            $"(dirs={report.ScannedDirectories.Count}, removed={report.RemovedFiles.Count}, remaining={report.RemainingTemporaryFiles.Count}, clean={report.IsClean})");

        return report;
    }
}
