// Copyright (c) Aether Platform. Licensed under the MIT License.

using System;
using System.Collections.Concurrent;
using System.Diagnostics;
using System.IO;
using System.Threading;

namespace CustomWidget.Dashboard.Services;

/// <summary>
/// Centralized structured logging utility for the Aether WinUI 3 Dashboard.
/// Provides thread-safe dual output (Debug console + size-capped rolling log file) with
/// severity levels, session correlation ID, thread ID, source tagging, and consistent timestamps (FR-068).
/// </summary>
public static class DashboardLogger
{
    public enum LogLevel
    {
        Trace = 0,
        Debug = 1,
        Info = 2,
        Warn = 3,
        Error = 4,
        Fatal = 5,
    }

    public static LogLevel MinimumLevel { get; set; } =
#if DEBUG
        LogLevel.Debug;
#else
        LogLevel.Info;
#endif

    public static bool EnableFileLogging { get; set; } = true;

    /// <summary>
    /// Maximum size of the active dashboard.log file before rolling rotation (default 5 MiB).
    /// </summary>
    public static long MaxLogFileBytes { get; set; } = 5 * 1024 * 1024;

    /// <summary>
    /// Maximum number of rotated backup log files retained (dashboard.1.log .. dashboard.N.log).
    /// </summary>
    public static int MaxBackupFiles { get; set; } = 3;

    /// <summary>
    /// Unique short correlation ID for the current dashboard process session.
    /// </summary>
    public static string SessionId { get; } = Guid.NewGuid().ToString("N")[..8];

    /// <summary>
    /// Current log file path if file logging has been initialized.
    /// </summary>
    public static string? LogFilePath => _logFilePath;

    /// <summary>
    /// Cumulative number of log entries accepted at or above <see cref="MinimumLevel"/>.
    /// </summary>
    public static long TotalLinesLogged => Interlocked.Read(ref _totalLinesLogged);

    private static string? _logFilePath;
    private static readonly object _fileLock = new();
    private static readonly ConcurrentQueue<string> _writeQueue = new();
    private static int _isFlushingQueue;
    private static bool _initialized;
    private static long _totalLinesLogged;

    public static void Initialize(string workspaceRoot)
    {
        if (_initialized) return;

        try
        {
            string logsDir = Path.Combine(workspaceRoot, "logs");
            Directory.CreateDirectory(logsDir);
            _logFilePath = Path.Combine(logsDir, "dashboard.log");
            _initialized = true;

            WriteToFile($"\n{"".PadRight(80, '═')}");
            WriteToFile($"  Aether Dashboard Logger Initialized — {DateTime.Now:yyyy-MM-dd HH:mm:ss.fff}");
            WriteToFile($"  Session: {SessionId} | PID: {Environment.ProcessId}");
            WriteToFile($"  Log File: {_logFilePath} (Max {MaxLogFileBytes / (1024 * 1024)} MB × {MaxBackupFiles + 1} files)");
            WriteToFile($"  Minimum Level: {MinimumLevel}");
            WriteToFile($"{"".PadRight(80, '═')}\n");
        }
        catch (Exception ex)
        {
            System.Diagnostics.Debug.WriteLine($"[DashboardLogger] Failed to initialize file logging: {ex.Message}");
            EnableFileLogging = false;
        }
    }

    public static void InitializeDefault()
    {
        if (_initialized) return;

        var dir = new DirectoryInfo(AppContext.BaseDirectory);
        while (dir is not null && !File.Exists(Path.Combine(dir.FullName, "Cargo.toml")))
        {
            dir = dir.Parent;
        }

        string root = dir?.FullName ?? AppContext.BaseDirectory;
        Initialize(root);
    }

    /// <summary>
    /// Rotates <paramref name="logFilePath"/> if its byte size exceeds <paramref name="maxBytes"/> (FR-068).
    /// </summary>
    public static bool RotateLogFileIfNeeded(string logFilePath, long maxBytes, int maxBackups)
    {
        if (string.IsNullOrWhiteSpace(logFilePath) || maxBytes <= 0 || !File.Exists(logFilePath))
            return false;

        try
        {
            var info = new FileInfo(logFilePath);
            if (info.Length < maxBytes)
                return false;

            string dir = Path.GetDirectoryName(logFilePath) ?? ".";
            string baseName = Path.GetFileNameWithoutExtension(logFilePath);
            string ext = Path.GetExtension(logFilePath);

            int backups = Math.Max(1, maxBackups);
            string oldest = Path.Combine(dir, $"{baseName}.{backups}{ext}");
            if (File.Exists(oldest))
                File.Delete(oldest);

            for (int i = backups - 1; i >= 1; i--)
            {
                string src = Path.Combine(dir, $"{baseName}.{i}{ext}");
                string dst = Path.Combine(dir, $"{baseName}.{i + 1}{ext}");
                if (File.Exists(src))
                    File.Move(src, dst, overwrite: true);
            }

            string firstBackup = Path.Combine(dir, $"{baseName}.1{ext}");
            File.Move(logFilePath, firstBackup, overwrite: true);
            return true;
        }
        catch (Exception ex)
        {
            System.Diagnostics.Debug.WriteLine($"[DashboardLogger] Rotation warning: {ex.Message}");
            return false;
        }
    }

    // ── Convenience Methods ──────────────────────────────────────────────────

    public static void Trace(string source, string message)
        => Log(LogLevel.Trace, source, message);

    public static void Debug(string source, string message)
        => Log(LogLevel.Debug, source, message);

    public static void Info(string source, string message)
        => Log(LogLevel.Info, source, message);

    public static void Warn(string source, string message, Exception? ex = null)
        => Log(LogLevel.Warn, source, message, ex);

    public static void Error(string source, string message, Exception? ex = null)
        => Log(LogLevel.Error, source, message, ex);

    public static void Fatal(string source, string message, Exception? ex = null)
        => Log(LogLevel.Fatal, source, message, ex);

    // ── Core Log Method ─────────────────────────────────────────────────────

    public static void Log(LogLevel level, string source, string message, Exception? ex = null)
    {
        if (level < MinimumLevel) return;

        Interlocked.Increment(ref _totalLinesLogged);
        string timestamp = DateTime.Now.ToString("yyyy-MM-dd HH:mm:ss.fff");
        string levelTag = level.ToString().ToUpperInvariant().PadRight(5);
        int tid = Environment.CurrentManagedThreadId;
        string logLine = $"[{timestamp}] [{levelTag}] [S:{SessionId}] [T:{tid}] [{source}] {message}";

        if (ex is not null)
        {
            logLine += $"\n  Exception: {ex.GetType().FullName}: {ex.Message}";
            if (ex.InnerException is not null)
            {
                logLine += $"\n  Inner: {ex.InnerException.GetType().FullName}: {ex.InnerException.Message}";
            }
            if (ex.StackTrace is not null)
            {
                var frames = ex.StackTrace.Split('\n');
                int maxFrames = Math.Min(5, frames.Length);
                for (int i = 0; i < maxFrames; i++)
                {
                    logLine += $"\n  {frames[i].Trim()}";
                }
                if (frames.Length > maxFrames)
                {
                    logLine += $"\n  ... ({frames.Length - maxFrames} more frames)";
                }
            }
        }

        System.Diagnostics.Debug.WriteLine(logLine);

        if (level >= LogLevel.Info)
        {
            Console.WriteLine(logLine);
        }

        if (EnableFileLogging && _initialized)
        {
            _writeQueue.Enqueue(logLine);
            FlushQueueAsync();
        }
    }

    // ── File Writing Infrastructure ─────────────────────────────────────────

    private static void FlushQueueAsync()
    {
        if (Interlocked.CompareExchange(ref _isFlushingQueue, 1, 0) != 0)
            return;

        ThreadPool.QueueUserWorkItem(_ =>
        {
            try
            {
                FlushQueue();
            }
            finally
            {
                Interlocked.Exchange(ref _isFlushingQueue, 0);

                if (!_writeQueue.IsEmpty)
                {
                    FlushQueueAsync();
                }
            }
        });
    }

    private static void FlushQueue()
    {
        if (string.IsNullOrEmpty(_logFilePath)) return;

        lock (_fileLock)
        {
            try
            {
                RotateLogFileIfNeeded(_logFilePath, MaxLogFileBytes, MaxBackupFiles);

                using var fs = new FileStream(_logFilePath, FileMode.Append, FileAccess.Write, FileShare.ReadWrite);
                using var writer = new StreamWriter(fs);
                while (_writeQueue.TryDequeue(out string? line))
                {
                    writer.WriteLine(line);
                }
                writer.Flush();
            }
            catch
            {
                while (_writeQueue.TryDequeue(out _)) { }
            }
        }
    }

    private static void WriteToFile(string line)
    {
        if (!EnableFileLogging || string.IsNullOrEmpty(_logFilePath)) return;

        _writeQueue.Enqueue(line);
        FlushQueueAsync();
    }

    public static void Flush()
    {
        if (!_writeQueue.IsEmpty)
        {
            FlushQueue();
        }
    }
}
