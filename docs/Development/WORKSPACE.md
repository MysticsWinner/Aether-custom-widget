# Workspace Layout & Crate Map

**Inventory and Responsibilities of all 27 Member Crates + Test Harness in the Aether Workspace**

---

## 1. Workspace Crate Map (27 Member Crates + Test Harness)

| Crate | Responsibility | Path | Test Count |
|:---|:---|:---|:---|
| `core_engine` | Async daemon host, subsystem orchestrator, Direct2D renderer, desktop overlay, Virtual Desktops | `crates/core_engine` | 104 tests |
| `system_providers` | Hardware collectors (CPU, RAM, GPU, WASAPI audio, crypto, network) & `SharedTelemetryCache` | `crates/system_providers` | 29 tests |
| `widget_sdk` | Standardized 6-pillar widget API, `WidgetLifecycle`, `BatchRenderCanvas`, SVG, FrameArena | `crates/widget_sdk` | 36 tests |
| `system_pulse_widget` | Built-in live CPU/GPU/RAM telemetry & alert pulse plugin (`aether.plugin.system_pulse`) | `crates/system_pulse_widget` | 4 tests |
| `focus_clock_widget` | Built-in UTC clock & interactive Pomodoro focus timer plugin (`aether.plugin.focus_clock`) | `crates/focus_clock_widget` | 4 tests |
| `quick_notes_widget` | Built-in sticky notes plugin with pin sorting & atomic persistence (`aether.plugin.quick_notes`) | `crates/quick_notes_widget` | 4 tests |
| `widget_parser` | TOML manifest schema (`WidgetManifest`, `LayoutSpec`, `PermissionManifest`) | `crates/widget_parser` | 4 tests |
| `ipc_protocol` | Dual-channel IPC types (`ControlCommand`, `MetricPayload`, lock-free shared memory ring buffer) | `crates/ipc_protocol` | 20 tests |
| `plugin_runtime` | AppContainer sandbox supervisor, Wasm linear memory engine & JobObject limits | `crates/plugin_runtime` | 16 tests |
| `layout_engine` | Flexbox layout engine powered by `taffy` | `crates/layout_engine` | 5 tests |
| `theme_engine` | 12-category design token system, neutral `theme.default` fallback, JSON parser, hot-swapper & `MaterialEngine` | `crates/theme_engine` | 14 tests |
| `animation_engine` | Spring physics, cubic bezier easing curves & timeline scheduling | `crates/animation_engine` | 5 tests |
| `lua_runtime` | Sandboxed Lua 5.4 scripting bridge (`mlua`) with live state-preserving HCR | `crates/lua_runtime` | 6 tests |
| `package_manager` | npm-style `.cwp` package installer & Ed25519 cryptographic verifier | `crates/package_manager` | 15 tests |
| `cloud_sync` | CRDT state-based config synchronization with AES-256-GCM encryption | `crates/cloud_sync` | 13 tests |
| `ai_engine` | 6-pillar AI synthesizer (layout, theme, widget, voice intent parser, workflow automation) | `crates/ai_engine` | 26 tests |
| `production_engine` | Security auditor, stress testing harness, crash analytics & auto-updater | `crates/production_engine` | 17 tests |
| `installer` | Windows local setup wizard and binary packaging tool (`AetherSetup.exe`) | `crates/installer` | 6 tests |
| `dashboard_tui` | Animated Ratatui terminal dashboard with live gauges | `crates/dashboard_tui` | 2 tests |
| `recovery_manager` | Crash recovery supervisor & Safe Mode sentinel | `crates/recovery_manager` | 8 tests |
| `config_manager` | Transactional atomic configuration store with 5-generation rolling backups & profile manager | `crates/config_manager` | 12 tests |
| `capability_broker` | Sandboxing capability token grant store & `WidgetFirewall` | `crates/capability_broker` | 8 tests |
| `watchdog` | Heartbeat supervisor daemon | `crates/watchdog` | 7 tests |
| `event_recorder` | Time-travel event stream recorder & replayer | `crates/event_recorder` | 3 tests |
| `observability` | Prometheus metrics exporter, ETW tracing provider, minidump & flight recorder | `crates/observability` | 14 tests |
| `dev_tools` | File watcher hot-reloader, discovery scanner, widget linter & `aether` CLI | `crates/dev_tools` | 12 tests |
| `enterprise` | Group Policy (GPO) engine & SHA-256 tamper-evident audit logger | `crates/enterprise` | 6 tests |
| `tests/` | Workspace integration, interface, system, workflow verification, and master release audit suite | `tests/` | 37 tests |

---

## 2. Additional Project Components

| Component | Path | Responsibility |
|:---|:---|:---|
| **WinUI 3 GUI Dashboard** | `src_gui/CustomWidget.Dashboard` | C# .NET 8 WinUI 3 management dashboard app (12 pages, MVVM architecture, 6 services, 30 tests) |
| **C# SDK Bindings** | `bindings/csharp/CustomWidget.SDK` | C# widget interface (`IWidget`) and MVVM models |
| **TypeScript SDK** | `bindings/typescript/custom-widget-sdk` | TypeScript declarations (`index.d.ts`) |
| **Win32 Hook DLLs** | `native/win32_hooks` | Native C++ WorkerW / Progman desktop shell attachment hooks |
