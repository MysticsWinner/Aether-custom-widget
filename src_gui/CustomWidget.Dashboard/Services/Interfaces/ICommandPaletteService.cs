// Copyright (c) Aether Platform. Licensed under the MIT License.

using System;
using System.Collections.Generic;
using System.Threading.Tasks;

namespace CustomWidget.Dashboard.Services.Interfaces;

/// <summary>
/// Single actionable command entry surfaced in the <c>Ctrl+K</c> Command Palette (FR-085).
/// </summary>
public sealed record PaletteCommandItem(
    string Id,
    string Title,
    string Category,
    string ShortcutHint,
    Func<Task> ExecuteAsync);

/// <summary>
/// Interface-isolated fuzzy-search Command Palette registry for Aether Studio (FR-085).
/// </summary>
public interface ICommandPaletteService
{
    IReadOnlyList<PaletteCommandItem> AllCommands { get; }
    void RegisterCommand(PaletteCommandItem command);
    IReadOnlyList<PaletteCommandItem> Search(string query);
    Task<bool> ExecuteByIdAsync(string commandId);
}
