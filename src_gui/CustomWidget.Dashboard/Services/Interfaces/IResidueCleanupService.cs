// Copyright (c) Aether Platform. Licensed under the MIT License.

using System.Collections.Generic;

namespace CustomWidget.Dashboard.Services.Interfaces;

/// <summary>
/// Result of a workspace / runtime residue audit or cleanup pass (FR-072).
/// </summary>
public sealed record ResidueAuditReport(
    IReadOnlyList<string> ScannedDirectories,
    IReadOnlyList<string> RemovedFiles,
    IReadOnlyList<string> RemainingTemporaryFiles,
    long ElapsedMs)
{
    public bool IsClean => RemainingTemporaryFiles.Count == 0;
}

/// <summary>
/// Interface-isolated service auditing and cleaning temporary residue files
/// (e.g., stale .tmp, .lock, .bak.tmp artifacts) while strictly preserving user settings and active logs.
/// </summary>
public interface IResidueCleanupService
{
    /// <summary>
    /// Scans runtime directories and removes stale temporary residue artifacts.
    /// </summary>
    ResidueAuditReport CleanStaleArtifacts(IEnumerable<string>? additionalDirectories = null);

    /// <summary>
    /// Performs a read-only audit of runtime directories reporting any leftover temporary files.
    /// </summary>
    ResidueAuditReport AuditOnly(IEnumerable<string>? additionalDirectories = null);
}
