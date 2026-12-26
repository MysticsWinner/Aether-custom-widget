// Copyright (c) Aether Platform. Licensed under the MIT License.

using System;
using System.IO;
using System.IO.Pipes;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using CustomWidget.Dashboard.Services;

namespace CustomWidget.Dashboard.IPCClient;

/// <summary>
/// Named Pipe IPC Client connecting the WinUI 3 Management Dashboard
/// to the Aether Core Engine Daemon via <c>\\.\pipe\CustomWidgetEngineControlPipe</c>.
///
/// Features split connect timeout (fast offline detection) vs I/O timeout (heavy commands),
/// chunked memory-stream reading, cancellation token propagation, and structured error generation.
/// </summary>
public sealed class NamedPipeClient
{
    private const string LogSource = "NamedPipeClient";
    private const string PipeName = "CustomWidgetEngineControlPipe";
    public const int DefaultConnectTimeoutMs = 500;
    public const int DefaultIoTimeoutMs = 5000;
    private const int ChunkBufferSize = 8192;
    public const int MaxResponseBytes = 2 * 1024 * 1024;

    /// <summary>
    /// Ensures outgoing JSON commands are newline-terminated for unambiguous IPC framing.
    /// </summary>
    public static string FrameCommand(string commandJson)
        => commandJson.EndsWith('\n') ? commandJson : commandJson + "\n";

    /// <summary>
    /// Sends a JSON command to the Aether core engine and returns the full JSON response string.
    /// Uses separate connect timeout (<paramref name="timeoutMs"/>) and read/write I/O timeout (<paramref name="ioTimeoutMs"/>)
    /// so offline probes fail fast while multi-file commands never spuriously time out (FR-042).
    /// </summary>
    public async Task<string> SendCommandAsync(
        string commandJson,
        CancellationToken ct = default,
        int timeoutMs = DefaultConnectTimeoutMs,
        int maxRetries = 2,
        int ioTimeoutMs = DefaultIoTimeoutMs)
    {
        if (string.IsNullOrWhiteSpace(commandJson))
            return BuildErrorJson("Command string is empty.");

        int effectiveConnectTimeout = Math.Max(50, timeoutMs);
        int effectiveIoTimeout = Math.Max(effectiveConnectTimeout, ioTimeoutMs);

        return await Task.Run(async () =>
        {
            int attempt = 0;
            while (true)
            {
                try
                {
                    using var pipeStream = new NamedPipeClientStream(
                        serverName: ".",
                        pipeName: PipeName,
                        direction: PipeDirection.InOut,
                        options: PipeOptions.Asynchronous);

                    // Phase 1: Connect with fast connect timeout
                    using (var connectTimeoutCts = new CancellationTokenSource(effectiveConnectTimeout))
                    using (var linkedConnectCts = CancellationTokenSource.CreateLinkedTokenSource(ct, connectTimeoutCts.Token))
                    {
                        DashboardLogger.Trace(LogSource, $"Connecting to pipe '{PipeName}' (attempt {attempt + 1}/{maxRetries + 1}, connectTimeout={effectiveConnectTimeout}ms)");
                        await pipeStream.ConnectAsync(effectiveConnectTimeout, linkedConnectCts.Token).ConfigureAwait(false);
                        DashboardLogger.Trace(LogSource, "Pipe connected");
                    }

                    // Phase 2: Write + Read with generous I/O timeout
                    using var ioTimeoutCts = new CancellationTokenSource(effectiveIoTimeout);
                    using var linkedIoCts = CancellationTokenSource.CreateLinkedTokenSource(ct, ioTimeoutCts.Token);

                    byte[] commandBytes = Encoding.UTF8.GetBytes(FrameCommand(commandJson));
                    await pipeStream.WriteAsync(commandBytes, linkedIoCts.Token).ConfigureAwait(false);
                    await pipeStream.FlushAsync(linkedIoCts.Token).ConfigureAwait(false);

                    using var ms = new MemoryStream();
                    byte[] buffer = new byte[ChunkBufferSize];

                    int bytesRead;
                    while ((bytesRead = await pipeStream.ReadAsync(buffer, linkedIoCts.Token).ConfigureAwait(false)) > 0)
                    {
                        if (ms.Length + bytesRead > MaxResponseBytes)
                        {
                            return BuildErrorJson($"IPC response exceeded maximum size ({MaxResponseBytes} bytes).");
                        }
                        int nlIndex = Array.IndexOf(buffer, (byte)'\n', 0, bytesRead);
                        if (nlIndex >= 0)
                        {
                            ms.Write(buffer, 0, nlIndex);
                            break;
                        }
                        ms.Write(buffer, 0, bytesRead);
                    }

                    string response = Encoding.UTF8.GetString(ms.ToArray()).Trim();
                    DashboardLogger.Trace(LogSource, $"IPC exchange complete: sent {commandBytes.Length} bytes, received {ms.Length} bytes");
                    return response;
                }
                catch (OperationCanceledException) when (ct.IsCancellationRequested)
                {
                    DashboardLogger.Info(LogSource, "IPC request cancelled by user cancellation token.");
                    return BuildErrorJson("IPC request was cancelled by user.");
                }
                catch (OperationCanceledException)
                {
                    DashboardLogger.Debug(LogSource, "Pipe connection/IO timed out");
                    return BuildErrorJson("Connection timed out — is the core engine running?");
                }
                catch (TimeoutException)
                {
                    DashboardLogger.Debug(LogSource, "Pipe connection timed out (TimeoutException)");
                    return BuildErrorJson("Connection timed out — is the core engine running?");
                }
                catch (Exception retryEx) when (attempt < maxRetries && !ct.IsCancellationRequested && retryEx is not TimeoutException and not OperationCanceledException)
                {
                    attempt++;
                    int delayMs = 100 * attempt;
                    DashboardLogger.Debug(LogSource, $"Pipe connection attempt {attempt} failed: {retryEx.Message}. Retrying in {delayMs}ms...");
                    try
                    {
                        await Task.Delay(delayMs, ct).ConfigureAwait(false);
                    }
                    catch (OperationCanceledException)
                    {
                        return BuildErrorJson("IPC request was cancelled by user.");
                    }
                }
                catch (IOException ex) when (ex.Message.Contains("pipe", StringComparison.OrdinalIgnoreCase))
                {
                    DashboardLogger.Warn(LogSource, $"Pipe I/O error: {ex.Message}");
                    return BuildErrorJson($"Pipe I/O error: {ex.Message}");
                }
                catch (Exception ex)
                {
                    DashboardLogger.Error(LogSource, "Unexpected IPC error", ex);
                    return BuildErrorJson(ex.Message);
                }
            }
        }, CancellationToken.None).ConfigureAwait(false);
    }

    public static string BuildErrorJson(string message)
    {
        string escaped = message.Replace("\\", "\\\\").Replace("\"", "\\\"").Replace("\n", "\\n").Replace("\r", "");
        return $"{{\"status\": \"error\", \"message\": \"{escaped}\"}}";
    }
}
