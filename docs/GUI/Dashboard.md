# WinUI 3 Desktop Dashboard (`CustomWidget.Dashboard`)

**Purpose**: Documentation for the C# WinUI 3 management GUI dashboard app.  
**Audience**: Application Developers, UI Designers, Users.  
**Prerequisites**: [IPC_PROTOCOL.md](../Architecture/IPC_PROTOCOL.md).  
**Related Documents**: [TUI.md](TUI.md), [Settings.md](Settings.md).  
**Last Updated**: 2026-12-25  
**Status**: Active / GUI App  
**Owner**: Desktop Application Team  

---

## 1. Features & Capabilities

- **Live Telemetry Gauges**: Real-time CPU, GPU, RAM, Network, Volume, and Battery meters.
- **Dynamic Multi-Theme Engine (`IThemeManagerService`)**: Extensible WCAG 2.1 AA/AAA theme registry with 9 built-in themes (`Dark`, `Light`, `System`, `Nord`, `High Contrast`, `Solarized Light`, `Solarized Dark`, `Catppuccin Mocha`, `Emerald Forest`), `%LOCALAPPDATA%\Aether\themes\*.theme.json` custom theme auto-loading, live accent overrides, font-scale accessibility (`[0.85, 1.50]`), and token diffing.
- **Global Command Palette & Keyboard Shortcuts (`Ctrl+K`, `Ctrl+Shift+T`, `Ctrl+1..9`)**: Fuzzy-ranked command search (`ICommandPaletteService`) and `AutomationProperties.Name` accessibility annotations across all 13 navigation items.
- **Live Telemetry Alerts & Performance CSV Export**: Cooldown-hysteresis hardware alerts (`ITelemetryAlertService`) in Overview plus Pause/Resume, Clear History, and RFC-4180 CSV export in Performance.
- **Services & Live Engine Diagnostics**: Displays live running state, remote IPC PID, uptime, launch origin (External `launch.ps1` vs Managed), Watchdog status, Launch Mode (Normal vs Safe Mode recovery), Quarantine count, engine version, IPC connection/command metrics, and all 9 subsystem health indicators.
- **Widget Manager**: Fast targeted manifest auto-discovery, observable one-click Load/Unload, Lock, Opacity, Scale, Manifest Validation, Widget Inspector, Hot-Reload, Batch Controls, and 2D Visual Canvas Editor with non-overlapping 16px-snapped layout presets (`Top-Right Stack`, `Corner Dock`, `Horizontal Bar`).
- **Marketplace Hub (Preview / Under Development)**: Displays an explicit Under Development preview page outlining upcoming Ed25519 signed `.cwp` distribution, dependency resolution, and ratings roadmap while local plugin management runs in the Widgets pane.
- **Snapshots & Recovery Hub**: Create (with engine-assigned IDs), list, SHA-256 fingerprint, restore, export, import, and delete transactional system configuration snapshots.
- **Security & Sandbox Visualizer**: Real-time AppContainer process boundary monitor, active capability tokens, Job Object resource limits, live `VerifyAuditChain` cryptographic verification, interactive Network Policy Firewall domain tester, and audit logs.
- **Render Config Panel**: Opacity sliders, glass blur selection, background color picker, display target pinning.
- **Diagnostics Hub & Zero-Residue Hygiene**: Integrated theme-aware log viewer for rolling `logs/engine.log` and `logs/dashboard.log`, live Event Recorder & Replay, Prometheus metrics viewer, one-click redacted Support Bundle exporter, IPC console with history, manual GC triggers, and `IResidueCleanupService` temporary-artifact audits.

---

## 2. Build & Test Verification

Every code modification affecting the GUI application must be verified using both Rust and C# test protocols:

```powershell
# 1. Verify C# WinUI 3 Dashboard build
dotnet build src_gui/CustomWidget.Dashboard/CustomWidget.Dashboard.csproj

# 2. Run C# GUI MSTest Unit Test Suite
dotnet test src_gui/CustomWidget.Dashboard.Tests/CustomWidget.Dashboard.Tests.csproj

# 3. Run Rust Core Engine tests & check
cargo check --workspace
cargo test --workspace
```

---

## Known Issues
- Requires Visual Studio 2022 and Windows App SDK 1.5 to build.

## References
- [src_gui/CustomWidget.Dashboard/](file:///d:/Code/Aether-custom-widget/src_gui/CustomWidget.Dashboard)

## Related Documents
- [IPC_PROTOCOL.md](../Architecture/IPC_PROTOCOL.md)
