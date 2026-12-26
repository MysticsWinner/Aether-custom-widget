// Copyright (c) Aether Platform. Licensed under the MIT License.

using System;
using System.Collections.ObjectModel;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using CustomWidget.Dashboard.Models;
using CustomWidget.Dashboard.Services.Interfaces;

namespace CustomWidget.Dashboard.Services;

/// <summary>
/// Captures and parses log output from the Aether core engine process.
/// Routes disk persistence through <see cref="DashboardLogger"/> to eliminate concurrent
/// file-sharing contention on <c>dashboard.log</c> (FR-070).
/// </summary>
public sealed partial class LogCollectorService : ILogCollectorService
{
    private const string LogSource = "LogCollector";

    private readonly IProcessManagerService _processManager;
    private readonly Microsoft.UI.Dispatching.DispatcherQueue? _dispatcherQueue;

    public ObservableCollection<LogEntry> Entries { get; } = new();
    public ObservableCollection<LogEntry> Logs => Entries;

    public int MaxEntries { get; set; } = 1000;
    public int WarnCount { get; private set; }
    public int ErrorCount { get; private set; }

    public event Action<LogEntry>? OnNewEntry;
    public event Action<LogEntry>? OnNewLog;

    public LogCollectorService(IProcessManagerService processManager)
    {
        _processManager = processManager;
        _processManager.OnEngineOutput += HandleOutputLine;
        try
        {
            _dispatcherQueue = Microsoft.UI.Dispatching.DispatcherQueue.GetForCurrentThread();
        }
        catch { }

        DashboardLogger.Debug(LogSource, $"LogCollectorService created (maxEntries={MaxEntries})");
    }

    public void Clear()
    {
        int prevCount = Entries.Count;
        Entries.Clear();
        WarnCount = 0;
        ErrorCount = 0;
        DashboardLogger.Info(LogSource, $"Log buffer cleared ({prevCount} entries removed)");
    }

    public Task ClearLogsAsync()
    {
        Clear();
        return Task.CompletedTask;
    }

    public void AddManualEntry(string level, string target, string message)
    {
        var entry = new LogEntry
        {
            Timestamp = DateTime.Now,
            Level = level,
            Target = target,
            Message = message,
            RawLine = $"[{level}] {target}: {message}",
        };
        AddEntry(entry);
    }

    public void AppendLog(string level, string message, string source)
    {
        AddManualEntry(level, source, message);
    }

    private void HandleOutputLine(string line)
    {
        var entry = ParseTracingLine(line);
        AddEntry(entry);
    }

    private static void RouteToDashboardLogger(LogEntry entry)
    {
        var level = entry.Level.ToUpperInvariant() switch
        {
            "TRACE" => DashboardLogger.LogLevel.Trace,
            "DEBUG" => DashboardLogger.LogLevel.Debug,
            "WARN" => DashboardLogger.LogLevel.Warn,
            "ERROR" => DashboardLogger.LogLevel.Error,
            "FATAL" => DashboardLogger.LogLevel.Fatal,
            _ => DashboardLogger.LogLevel.Info,
        };
        DashboardLogger.Log(level, $"Collector:{entry.Target}", entry.Message);
    }

    private void AddEntry(LogEntry entry)
    {
        if (_dispatcherQueue is not null)
        {
            _dispatcherQueue.TryEnqueue(() =>
            {
                try
                {
                    if (entry.Level == "WARN") WarnCount++;
                    if (entry.Level == "ERROR") ErrorCount++;

                    Entries.Add(entry);
                    while (Entries.Count > MaxEntries)
                        Entries.RemoveAt(0);

                    RouteToDashboardLogger(entry);
                    OnNewEntry?.Invoke(entry);
                    OnNewLog?.Invoke(entry);
                }
                catch (Exception ex)
                {
                    DashboardLogger.Error(LogSource, "UI update dispatch failed", ex);
                }
            });
        }
        else
        {
            if (entry.Level == "WARN") WarnCount++;
            if (entry.Level == "ERROR") ErrorCount++;

            lock (Entries)
            {
                Entries.Add(entry);
                while (Entries.Count > MaxEntries)
                    Entries.RemoveAt(0);
            }

            RouteToDashboardLogger(entry);
            OnNewEntry?.Invoke(entry);
            OnNewLog?.Invoke(entry);
        }
    }

    private static LogEntry ParseTracingLine(string line)
    {
        var match = TracingLineRegex().Match(line);
        if (match.Success)
        {
            return new LogEntry
            {
                Timestamp = DateTime.TryParse(match.Groups["ts"].Value, out var ts) ? ts : DateTime.Now,
                Level = match.Groups["level"].Value.Trim().ToUpperInvariant(),
                Target = match.Groups["target"].Value.Trim(),
                Message = match.Groups["msg"].Value.Trim(),
                RawLine = line,
            };
        }

        return new LogEntry
        {
            Timestamp = DateTime.Now,
            Level = "INFO",
            Target = "engine",
            Message = line.Trim(),
            RawLine = line,
        };
    }

    [GeneratedRegex(@"^(?<ts>\S+)\s+(?<level>TRACE|DEBUG|INFO|WARN|ERROR)\s+(?<target>[^:]+):\s*(?<msg>.*)$",
        RegexOptions.Compiled)]
    private static partial Regex TracingLineRegex();
}
