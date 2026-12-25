// Copyright (c) Aether Platform. Licensed under the MIT License.

using System;
using System.Diagnostics;
using System.IO;
using System.Threading.Tasks;
using CustomWidget.Dashboard.Services.Interfaces;

namespace CustomWidget.Dashboard.Services;

/// <summary>
/// Manages the lifecycle of the Aether core engine daemon process.
/// Prefers direct compiled <c>core_engine.exe</c> binaries when available (faster startup,
/// zero cargo wrapper residue) and falls back to <c>cargo run -p core_engine</c>.
/// </summary>
public sealed class ProcessManagerService : IProcessManagerService
{
    private const string LogSource = "ProcessManager";

    private Process? _engineProcess;
    private readonly string _workspaceRoot;
    private readonly object _logLock = new();

    public string WorkspaceRoot => _workspaceRoot;

    public event Action<int>? OnEngineExited;
    public event Action<string>? OnEngineOutput;

    /// <summary>
    /// True if the engine process was spawned and is currently owned by this dashboard instance.
    /// </summary>
    public bool IsManagedByDashboard
    {
        get
        {
            try
            {
                return _engineProcess is not null && !_engineProcess.HasExited;
            }
            catch
            {
                return false;
            }
        }
    }

    public bool IsEngineRunning
    {
        get
        {
            if (IsManagedByDashboard)
                return true;

            var procs = Process.GetProcessesByName("core_engine");
            try
            {
                return procs.Length > 0;
            }
            finally
            {
                foreach (var p in procs) p.Dispose();
            }
        }
    }

    public int? EnginePid
    {
        get
        {
            if (IsManagedByDashboard)
                return _engineProcess!.Id;

            var procs = Process.GetProcessesByName("core_engine");
            try
            {
                return procs.Length > 0 ? procs[0].Id : null;
            }
            finally
            {
                foreach (var p in procs) p.Dispose();
            }
        }
    }

    public ProcessManagerService()
    {
        var assemblyDir = AppContext.BaseDirectory;
        var dir = new DirectoryInfo(assemblyDir);

        while (dir is not null && !File.Exists(Path.Combine(dir.FullName, "Cargo.toml")))
        {
            dir = dir.Parent;
        }

        _workspaceRoot = dir?.FullName ?? Path.GetFullPath(Path.Combine(assemblyDir, "..", "..", "..", "..", ".."));

        try
        {
            Directory.CreateDirectory(Path.Combine(_workspaceRoot, "logs"));
        }
        catch (Exception ex)
        {
            DashboardLogger.Warn(LogSource, $"Failed to create logs directory: {ex.Message}");
        }

        DashboardLogger.Info(LogSource, $"ProcessManagerService initialized (workspaceRoot={_workspaceRoot})");
    }

    /// <summary>
    /// Resolves the best engine executable to launch: prefers compiled <c>target/release/core_engine.exe</c>
    /// or <c>target/debug/core_engine.exe</c>, otherwise falls back to <c>cargo run -p core_engine</c> (FR-043).
    /// </summary>
    public (string FileName, string Arguments) ResolveEngineLaunchCommand()
    {
        string releaseExe = Path.Combine(_workspaceRoot, "target", "release", "core_engine.exe");
        if (File.Exists(releaseExe))
            return (releaseExe, "");

        string debugExe = Path.Combine(_workspaceRoot, "target", "debug", "core_engine.exe");
        if (File.Exists(debugExe))
            return (debugExe, "");

        return ("cargo", "run -p core_engine");
    }

    private void WriteToEngineLog(string line)
    {
        try
        {
            string path = Path.Combine(_workspaceRoot, "logs", "engine.log");
            lock (_logLock)
            {
                File.AppendAllText(path, $"[{DateTime.Now:yyyy-MM-dd HH:mm:ss.fff}] {line}{Environment.NewLine}");
            }
        }
        catch (Exception ex)
        {
            DashboardLogger.Warn(LogSource, $"Failed to write engine log: {ex.Message}");
        }
    }

    public async Task<bool> StartEngineAsync()
    {
        if (IsEngineRunning)
        {
            DashboardLogger.Info(LogSource, $"Engine already running (PID={EnginePid}, managed={IsManagedByDashboard})");
            return true;
        }

        var (fileName, arguments) = ResolveEngineLaunchCommand();
        DashboardLogger.Info(LogSource, $"Starting core engine daemon via '{fileName} {arguments}'...");

        try
        {
            var psi = new ProcessStartInfo
            {
                FileName = fileName,
                Arguments = arguments,
                WorkingDirectory = _workspaceRoot,
                UseShellExecute = false,
                CreateNoWindow = true,
                RedirectStandardOutput = true,
                RedirectStandardError = true,
            };

            _engineProcess = Process.Start(psi);

            if (_engineProcess is null)
            {
                DashboardLogger.Error(LogSource, "Process.Start returned null — failed to start engine");
                return false;
            }

            int pid = _engineProcess.Id;
            DashboardLogger.Info(LogSource, $"Engine process started (PID={pid})");

            var procRef = _engineProcess;
            procRef.EnableRaisingEvents = true;
            procRef.Exited += (_, _) =>
            {
                int exitCode = -1;
                try { exitCode = procRef.ExitCode; } catch { }
                DashboardLogger.Info(LogSource, $"Engine process exited (PID={pid}, exitCode={exitCode})");
                OnEngineExited?.Invoke(exitCode);
            };

            _ = Task.Run(async () =>
            {
                try
                {
                    while (!procRef.HasExited)
                    {
                        var line = await procRef.StandardOutput.ReadLineAsync();
                        if (line is null) break;
                        OnEngineOutput?.Invoke(line);
                        WriteToEngineLog(line);
                    }
                }
                catch (Exception ex)
                {
                    DashboardLogger.Debug(LogSource, $"Stdout reader exited: {ex.Message}");
                }
            });

            _ = Task.Run(async () =>
            {
                try
                {
                    while (!procRef.HasExited)
                    {
                        var line = await procRef.StandardError.ReadLineAsync();
                        if (line is null) break;
                        OnEngineOutput?.Invoke(line);
                        WriteToEngineLog(line);
                    }
                }
                catch (Exception ex)
                {
                    DashboardLogger.Debug(LogSource, $"Stderr reader exited: {ex.Message}");
                }
            });

            await Task.Delay(1500);
            bool running = IsEngineRunning;
            DashboardLogger.Info(LogSource, $"Engine start result: running={running}, pid={EnginePid}");
            return running;
        }
        catch (Exception ex)
        {
            DashboardLogger.Error(LogSource, "Failed to start engine", ex);
            return false;
        }
    }

    public async Task StopEngineAsync()
    {
        DashboardLogger.Info(LogSource, "Stopping engine...");

        if (_engineProcess is not null)
        {
            try
            {
                if (!_engineProcess.HasExited)
                {
                    int pid = _engineProcess.Id;
                    _engineProcess.Kill(entireProcessTree: true);
                    await _engineProcess.WaitForExitAsync();
                    DashboardLogger.Info(LogSource, $"Managed engine process killed (PID={pid})");
                }
            }
            catch (Exception ex)
            {
                DashboardLogger.Warn(LogSource, $"Error killing managed engine process: {ex.Message}");
            }
            finally
            {
                _engineProcess.Dispose();
                _engineProcess = null;
            }
        }

        foreach (var proc in Process.GetProcessesByName("core_engine"))
        {
            try
            {
                int pid = proc.Id;
                proc.Kill(entireProcessTree: true);
                await proc.WaitForExitAsync();
                DashboardLogger.Info(LogSource, $"External engine process killed (PID={pid})");
            }
            catch (Exception ex)
            {
                DashboardLogger.Warn(LogSource, $"Error killing external engine process: {ex.Message}");
            }
            finally
            {
                proc.Dispose();
            }
        }

        DashboardLogger.Info(LogSource, "Engine stop completed — zero core_engine processes remaining");
    }

    public async Task<bool> RestartEngineAsync()
    {
        DashboardLogger.Info(LogSource, "Restarting engine...");
        await StopEngineAsync();
        await Task.Delay(1000);
        return await StartEngineAsync();
    }

    public void Dispose()
    {
        try
        {
            if (_engineProcess is not null)
            {
                if (!_engineProcess.HasExited)
                {
                    int pid = _engineProcess.Id;
                    _engineProcess.Kill(entireProcessTree: true);
                    DashboardLogger.Info(LogSource, $"Engine process killed during Dispose (PID={pid})");
                }
                _engineProcess.Dispose();
                _engineProcess = null;
            }
        }
        catch (Exception ex)
        {
            DashboardLogger.Warn(LogSource, $"Error during Dispose: {ex.Message}");
        }
    }
}
