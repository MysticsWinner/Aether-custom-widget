// Copyright (c) Aether Platform. Licensed under the MIT License.

using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Tasks;
using CustomWidget.Dashboard.Services.Interfaces;

namespace CustomWidget.Dashboard.Services;

/// <summary>
/// Fuzzy-ranked Command Palette service backing <c>Ctrl+K</c> quick navigation &amp; actions (FR-085).
/// Ranks exact match &gt; prefix &gt; substring &gt; fuzzy subsequence deterministically in &lt;2ms.
/// </summary>
public sealed class CommandPaletteService : ICommandPaletteService
{
    private const string LogSource = "CommandPalette";
    private readonly Dictionary<string, PaletteCommandItem> _commands = new(StringComparer.OrdinalIgnoreCase);
    private readonly List<string> _order = new();
    private readonly object _lock = new();

    public IReadOnlyList<PaletteCommandItem> AllCommands
    {
        get
        {
            lock (_lock) return _order.Select(id => _commands[id]).ToList();
        }
    }

    public void RegisterCommand(PaletteCommandItem command)
    {
        if (command is null || string.IsNullOrWhiteSpace(command.Id)) return;
        lock (_lock)
        {
            _commands[command.Id] = command;
            if (!_order.Contains(command.Id, StringComparer.OrdinalIgnoreCase))
                _order.Add(command.Id);
        }
    }

    public IReadOnlyList<PaletteCommandItem> Search(string query)
    {
        var snapshot = AllCommands;
        if (string.IsNullOrWhiteSpace(query))
            return snapshot;

        string q = query.Trim().ToLowerInvariant();
        return snapshot
            .Select(cmd => (Command: cmd, Score: ScoreCommand(cmd, q)))
            .Where(x => x.Score > 0)
            .OrderByDescending(x => x.Score)
            .ThenBy(x => x.Command.Title, StringComparer.OrdinalIgnoreCase)
            .Select(x => x.Command)
            .ToList();
    }

    public async Task<bool> ExecuteByIdAsync(string commandId)
    {
        PaletteCommandItem? cmd;
        lock (_lock)
        {
            _commands.TryGetValue(commandId, out cmd);
        }

        if (cmd is null) return false;
        DashboardLogger.Info(LogSource, $"Executing palette command '{cmd.Id}' ({cmd.Title})");
        await cmd.ExecuteAsync();
        return true;
    }

    private static int ScoreCommand(PaletteCommandItem cmd, string q)
    {
        string title = cmd.Title.ToLowerInvariant();
        string cat = cmd.Category.ToLowerInvariant();
        string combined = $"{title} {cat} {cmd.Id.ToLowerInvariant()}";

        if (title == q) return 1000;
        if (title.StartsWith(q, StringComparison.Ordinal)) return 800 - title.Length;
        if (title.Contains(q, StringComparison.Ordinal)) return 600 - title.IndexOf(q, StringComparison.Ordinal);
        if (combined.Contains(q, StringComparison.Ordinal)) return 400;

        // Fuzzy subsequence match on title
        int qi = 0;
        for (int i = 0; i < title.Length && qi < q.Length; i++)
        {
            if (title[i] == q[qi]) qi++;
        }
        return qi == q.Length ? 200 - title.Length : 0;
    }
}
