# Diagnostics & Live Profiler (`dev_tools`)

**Purpose**: Guide to using Chrome-style DOM inspector, layout grid overlay, and ETW profiling.  
**Audience**: Developers, Performance Engineers.  
**Prerequisites**: [Dashboard.md](Dashboard.md).  
**Related Documents**: [BENCHMARK_METHODOLOGY.md](../Performance/BENCHMARK_METHODOLOGY.md).  
**Last Updated**: 2026-12-25  
**Status**: Active / Diagnostic Tool  
**Owner**: Dev Tools Team  

---

## 1. Dev Tools Diagnostics Panel

- **`InspectWidget` IPC Command**: Returns microsecond frame execution breakdown and memory allocations.
- **`ToggleLayoutGrid` IPC Command**: Draws aligned 8px grid overlay over desktop window for visual debugging.

---

## 2. Comprehensive Logging & Zero-Residue Diagnostics (`DashboardLogger`, `core_engine`, `IResidueCleanupService`)

- **Rolling Dashboard Logging (`DashboardLogger`)**: Writes structured `[timestamp] [LEVEL] [S:<session>] [T:<thread>] [source] message` entries to `logs/dashboard.log` with 5 MiB size-capped rotation (3 backups) and unified `LogCollectorService` routing (zero file-lock contention).
- **Dual Rust Engine Logging (`core_engine/src/main.rs`)**: Mirrors tracing output to both stdout and `logs/engine.log` so Diagnostics Hub shows real engine logs even when launched externally via `launch.ps1`.
- **Residue Cleanup Service (`IResidueCleanupService`)**: Audits and removes stale `.tmp`, `.partial`, and `.aether.lock` artifacts automatically during shutdown and on-demand from the Diagnostics Hub while strictly preserving `settings.json` and active `.log` files.

---

## Future Work
- Add remote web browser WebSocket debugging port.

## Known Issues
- None.

## References
- [crates/dev_tools/src/inspector.rs](file:///d:/Code/Aether-custom-widget/crates/dev_tools/src/inspector.rs)

## Related Documents
- [Dashboard.md](Dashboard.md)
