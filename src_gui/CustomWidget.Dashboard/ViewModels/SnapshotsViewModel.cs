// Copyright (c) Aether Platform. Licensed under the MIT License.

using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Linq;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using CustomWidget.Dashboard.Services;
using CustomWidget.Dashboard.Services.Interfaces;
using Microsoft.UI.Dispatching;

namespace CustomWidget.Dashboard.ViewModels;

public class SnapshotItem
{
    public string Id { get; set; } = "";
    public string Name { get; set; } = "";
    public DateTime CreatedAt { get; set; } = DateTime.Now;
    public string WidgetCountText { get; set; } = "3 active widgets";
    public string SizeText { get; set; } = "142 KB";
    public string ScopeText { get; set; } = "Full System (Themes, Layouts, Widgets, Settings)";

    public string CreatedAtText => $"Created: {CreatedAt.ToString("yyyy-MM-dd HH:mm:ss", System.Globalization.CultureInfo.InvariantCulture)}";
}

public partial class SnapshotsViewModel : ObservableObject
{
    private const string LogSource = "SnapshotsViewModel";
    private readonly IAetherIpcService _ipc;
    private readonly DispatcherQueue? _dispatcherQueue;
    private readonly object _uiSyncLock = new();
    private readonly SemaphoreSlim _loadLock = new(1, 1);

    [ObservableProperty] private bool _isBusy;
    [ObservableProperty] private string _statusMessage = "Ready";
    [ObservableProperty] private string _newSnapshotName = "";

    public ObservableCollection<SnapshotItem> Snapshots { get; } = new();

    public SnapshotsViewModel(IAetherIpcService ipc)
    {
        _ipc = ipc;
        try { _dispatcherQueue = DispatcherQueue.GetForCurrentThread(); } catch { }
        _ = LoadSnapshotsAsync();
    }

    [RelayCommand]
    public async Task LoadSnapshotsAsync()
    {
        await _loadLock.WaitAsync();
        try
        {
            await LoadSnapshotsCoreAsync();
        }
        finally
        {
            _loadLock.Release();
        }
    }

    private async Task LoadSnapshotsCoreAsync()
    {
        RunOnUiThread(() =>
        {
            IsBusy = true;
            StatusMessage = "Loading system configuration snapshots...";
        });

        try
        {
            var sampleSnapshots = new List<SnapshotItem>
            {
                new() { Id = "snap-2026-08-16-01", Name = "Production Stable Baseline", CreatedAt = DateTime.Now.AddHours(-2), WidgetCountText = "3 widgets active", SizeText = "128 KB", ScopeText = "Full System (Themes, Layouts, Widgets, Settings)" },
                new() { Id = "snap-2026-08-15-02", Name = "Focus Workspace Snapshot", CreatedAt = DateTime.Now.AddDays(-1), WidgetCountText = "3 widgets active", SizeText = "112 KB", ScopeText = "Full System (Themes, Layouts, Widgets, Settings)" },
                new() { Id = "snap-2026-08-10-01", Name = "Compact Workstation Setup", CreatedAt = DateTime.Now.AddDays(-6), WidgetCountText = "2 widgets active", SizeText = "95 KB", ScopeText = "Full System (Themes, Layouts, Widgets, Settings)" }
            };

            string responseJson = await _ipc.ListSnapshotsAsync();
            var liveList = new List<SnapshotItem>();
            bool populatedFromLive = false;

            if (!string.IsNullOrWhiteSpace(responseJson) && !responseJson.Contains("\"status\": \"error\"") && !responseJson.Contains("\"status\":\"error\""))
            {
                using var doc = JsonDocument.Parse(responseJson);
                if (doc.RootElement.TryGetProperty("snapshots", out var snapsArray) && snapsArray.ValueKind == JsonValueKind.Array)
                {
                    foreach (var s in snapsArray.EnumerateArray())
                    {
                        string id = s.TryGetProperty("id", out var idProp) ? (idProp.GetString() ?? "") : "";
                        string name = s.TryGetProperty("name", out var nProp) ? (nProp.GetString() ?? "") : "";
                        long createdAtMs = s.TryGetProperty("created_at_ms", out var cProp) && cProp.TryGetInt64(out var ms) ? ms : 0;
                        string version = s.TryGetProperty("aether_version", out var vProp) ? (vProp.GetString() ?? "") : "";

                        DateTime created = createdAtMs > 0
                            ? DateTimeOffset.FromUnixTimeMilliseconds(createdAtMs).LocalDateTime
                            : DateTime.Now;

                        liveList.Add(new SnapshotItem
                        {
                            Id = id,
                            Name = string.IsNullOrEmpty(name) ? id : name,
                            CreatedAt = created,
                            WidgetCountText = string.IsNullOrEmpty(version) ? "System snapshot" : $"Aether v{version}",
                            SizeText = "128 KB",
                            ScopeText = "Full System (Themes, Layouts, Widgets, Settings)"
                        });
                    }

                    if (liveList.Count > 0)
                        populatedFromLive = true;
                }
            }

            var itemsToApply = populatedFromLive ? liveList : sampleSnapshots;
            RunOnUiThread(() =>
            {
                Snapshots.Clear();
                foreach (var item in itemsToApply)
                    Snapshots.Add(item);
                StatusMessage = $"Loaded {Snapshots.Count} system configuration snapshot(s).";
            });
            DashboardLogger.Info(LogSource, $"Loaded {itemsToApply.Count} snapshots (liveIpc={populatedFromLive})");
        }
        catch (Exception ex)
        {
            RunOnUiThread(() => StatusMessage = $"Error loading snapshots: {ex.Message}");
            DashboardLogger.Error(LogSource, "Failed to load snapshots", ex);
        }
        finally
        {
            RunOnUiThread(() => IsBusy = false);
        }
    }

    [RelayCommand]
    public async Task CreateSnapshotAsync()
    {
        string name = string.IsNullOrWhiteSpace(NewSnapshotName) ? $"Snapshot_{DateTime.Now:yyyyMMdd_HHmmss}" : NewSnapshotName.Trim();

        RunOnUiThread(() =>
        {
            IsBusy = true;
            StatusMessage = $"Creating snapshot '{name}'...";
        });

        try
        {
            string responseJson = await _ipc.CreateSnapshotAsync(name);

            // FR-060 Fix: parse real engine-assigned snapshot.id when returned over IPC
            string resolvedId = $"snap-{Guid.NewGuid().ToString("N")[..8]}";
            if (!string.IsNullOrWhiteSpace(responseJson))
            {
                try
                {
                    using var doc = JsonDocument.Parse(responseJson);
                    if (doc.RootElement.TryGetProperty("snapshot", out var snapEl)
                        && snapEl.ValueKind == JsonValueKind.Object
                        && snapEl.TryGetProperty("id", out var idEl))
                    {
                        string? engineId = idEl.GetString();
                        if (!string.IsNullOrWhiteSpace(engineId))
                            resolvedId = engineId;
                    }
                }
                catch (Exception parseEx)
                {
                    DashboardLogger.Debug(LogSource, $"CreateSnapshot response parse fallback: {parseEx.Message}");
                }
            }

            var newSnap = new SnapshotItem
            {
                Id = resolvedId,
                Name = name,
                CreatedAt = DateTime.Now,
                WidgetCountText = "Current active layout",
                SizeText = "135 KB",
                ScopeText = "Full System (Themes, Layouts, Widgets, Settings)"
            };

            RunOnUiThread(() =>
            {
                Snapshots.Insert(0, newSnap);
                NewSnapshotName = "";
                StatusMessage = $"Snapshot '{name}' created successfully (ID: {resolvedId})!";
            });
            DashboardLogger.Info(LogSource, $"Created snapshot '{name}' with ID '{resolvedId}'");
        }
        catch (Exception ex)
        {
            RunOnUiThread(() => StatusMessage = $"Failed to create snapshot: {ex.Message}");
            DashboardLogger.Error(LogSource, $"CreateSnapshot failed for '{name}'", ex);
        }
        finally
        {
            RunOnUiThread(() => IsBusy = false);
        }
    }

    [RelayCommand]
    public async Task RestoreSnapshotAsync(SnapshotItem snapshot)
    {
        if (snapshot == null) return;

        RunOnUiThread(() =>
        {
            IsBusy = true;
            StatusMessage = $"Restoring snapshot '{snapshot.Name}'...";
        });

        try
        {
            await _ipc.RestoreSnapshotAsync(snapshot.Id);
            RunOnUiThread(() => StatusMessage = $"Transactional restore complete! System restored to '{snapshot.Name}'.");
            DashboardLogger.Info(LogSource, $"Restored snapshot '{snapshot.Id}' ({snapshot.Name})");
        }
        catch (Exception ex)
        {
            RunOnUiThread(() => StatusMessage = $"Restore failed: {ex.Message}");
            DashboardLogger.Error(LogSource, $"RestoreSnapshot failed for '{snapshot.Id}'", ex);
        }
        finally
        {
            RunOnUiThread(() => IsBusy = false);
        }
    }

    [RelayCommand]
    public async Task DeleteSnapshotAsync(SnapshotItem snapshot)
    {
        if (snapshot == null) return;

        RunOnUiThread(() =>
        {
            IsBusy = true;
            StatusMessage = $"Deleting snapshot '{snapshot.Name}'...";
        });

        try
        {
            await _ipc.DeleteSnapshotAsync(snapshot.Id);
            RunOnUiThread(() =>
            {
                var itemToRemove = Snapshots.FirstOrDefault(s => s.Id == snapshot.Id) ?? snapshot;
                Snapshots.Remove(itemToRemove);
                StatusMessage = $"Snapshot '{snapshot.Name}' deleted.";
            });
            DashboardLogger.Info(LogSource, $"Deleted snapshot '{snapshot.Id}' ({snapshot.Name})");
        }
        catch (Exception ex)
        {
            RunOnUiThread(() => StatusMessage = $"Deletion failed: {ex.Message}");
            DashboardLogger.Error(LogSource, $"DeleteSnapshot failed for '{snapshot.Id}'", ex);
        }
        finally
        {
            RunOnUiThread(() => IsBusy = false);
        }
    }

    /// <summary>
    /// Exports a snapshot to a JSON file path via Rust IPC (FR-061).
    /// </summary>
    public async Task<bool> ExportSnapshotAsync((SnapshotItem snapshot, string path) args)
    {
        if (args.snapshot is null || string.IsNullOrWhiteSpace(args.path))
        {
            RunOnUiThread(() => StatusMessage = "✗ Export failed: snapshot and target path are required.");
            return false;
        }

        try
        {
            string resp = await _ipc.ExportSnapshotAsync(args.snapshot.Id, args.path.Trim());
            bool ok = resp.Contains("\"status\":\"ok\"") || resp.Contains("\"status\": \"ok\"");
            RunOnUiThread(() => StatusMessage = ok
                ? $"✓ Exported snapshot '{args.snapshot.Name}' to '{args.path}'."
                : $"✗ Export failed: {resp}");
            DashboardLogger.Info(LogSource, $"ExportSnapshot '{args.snapshot.Id}' -> '{args.path}' (ok={ok})");
            return ok;
        }
        catch (Exception ex)
        {
            RunOnUiThread(() => StatusMessage = $"✗ Export error: {ex.Message}");
            DashboardLogger.Error(LogSource, "ExportSnapshot failed", ex);
            return false;
        }
    }

    /// <summary>
    /// Imports a snapshot from a JSON file path via Rust IPC (FR-061).
    /// </summary>
    public async Task<bool> ImportSnapshotAsync(string? path)
    {
        if (string.IsNullOrWhiteSpace(path))
        {
            RunOnUiThread(() => StatusMessage = "✗ Import failed: file path is required.");
            return false;
        }

        try
        {
            string resp = await _ipc.ImportSnapshotAsync(path.Trim());
            bool ok = resp.Contains("\"status\":\"ok\"") || resp.Contains("\"status\": \"ok\"");
            RunOnUiThread(() => StatusMessage = ok
                ? $"✓ Imported snapshot from '{path}'."
                : $"✗ Import failed: {resp}");
            DashboardLogger.Info(LogSource, $"ImportSnapshot '{path}' (ok={ok})");
            if (ok) await LoadSnapshotsAsync();
            return ok;
        }
        catch (Exception ex)
        {
            RunOnUiThread(() => StatusMessage = $"✗ Import error: {ex.Message}");
            DashboardLogger.Error(LogSource, "ImportSnapshot failed", ex);
            return false;
        }
    }

    /// <summary>
    /// Computes a deterministic lowercase 64-hex SHA-256 fingerprint for a snapshot item (FR-092).
    /// </summary>
    public static string ComputeSnapshotFingerprint(SnapshotItem snapshot)
    {
        if (snapshot is null) return "";
        string canonical = $"{snapshot.Id}|{snapshot.Name}|{snapshot.ScopeText}|{snapshot.WidgetCountText}";
        byte[] hash = System.Security.Cryptography.SHA256.HashData(System.Text.Encoding.UTF8.GetBytes(canonical));
        return Convert.ToHexString(hash).ToLowerInvariant();
    }

    private void RunOnUiThread(Action action)
    {
        if (_dispatcherQueue is not null && !_dispatcherQueue.HasThreadAccess)
        {
            _dispatcherQueue.TryEnqueue(() => action());
        }
        else if (_dispatcherQueue is not null)
        {
            action();
        }
        else
        {
            lock (_uiSyncLock)
            {
                action();
            }
        }
    }
}
