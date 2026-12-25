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
- **Dynamic Multi-Theme Engine (`IThemeManagerService`)**: Extensible WCAG 2.1 AA/AAA theme registry (`Dark`, `Light`, `System`, `Nord`, `High Contrast`, plus runtime code/JSON registration) that updates native WinUI 3 control polarity, live `SolidColorBrush` resources across all 13 cached pages, LiveChartsCore axes, and titlebar caption colors immediately.
- **Services & Live Engine Diagnostics**: Displays live running state, remote IPC PID, uptime, launch origin (External `launch.ps1` vs Managed), engine version, IPC connection/command metrics, and all 9 subsystem health indicators.
- **Widget Manager**: Fast targeted manifest auto-discovery, observable one-click Load/Unload, Lock, Opacity, Manifest Validation, Widget Inspector, Hot-Reload, Batch Controls, and 2D Visual Canvas Editor.
- **Marketplace Hub (Preview / Under Development)**: Displays an explicit Under Development preview page outlining upcoming Ed25519 signed `.cwp` distribution, dependency resolution, and ratings roadmap while local plugin management runs in the Widgets pane.
- **Snapshots & Recovery Hub**: Create (with engine-assigned IDs), list, restore, export, import, and delete transactional system configuration snapshots.
- **Security & Sandbox Visualizer**: Real-time AppContainer process boundary monitor, active capability tokens, Job Object resource limits, live `VerifyAuditChain` cryptographic verification, firewall/alert IPC probes, and audit logs.
- **Render Config Panel**: Opacity sliders, glass blur selection, background color picker, display target pinning.
- **Diagnostics Hub & Zero-Residue Hygiene**: Integrated theme-aware log viewer for `logs/engine.log` and `logs/dashboard.log`, rolling size-capped `DashboardLogger`, live IPC console with history, manual GC triggers, and `IResidueCleanupService` temporary-artifact audits.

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
