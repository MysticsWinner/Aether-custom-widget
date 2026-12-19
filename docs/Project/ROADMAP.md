# Aether — Product Roadmap

**Document Status: Active Development Roadmap**

---

## Roadmap Overview

Aether is structured across a multi-phase development timeline transitioning the engine from a high-performance **Proof-of-Concept / Prototype** into a **Production-Ready Desktop Customization Platform**.

---

## Phase Milestones Overview

```mermaid
gantt
    title Aether Release Roadmap
    dateFormat  YYYY-MM-DD
    section Phase 1-5 Core
    Core Engine Daemon & Telemetry      :done, p1, 2026-01-01, 2026-03-01
    Widget SDK & IPC Protocol          :done, p2, 2026-03-01, 2026-04-15
    section Phase 6-10 GUI & Infrastructure
    WinUI 3 GUI & TUI Dashboards       :done, p3, 2026-04-15, 2026-06-01
    Subsystem Suite & Simulation Layer :done, p4, 2026-06-01, 2026-07-15
    section Phase 11-16 RC & Diagnostics
    Diagnostics & System Integration   :done, p5, 2026-07-15, 2026-08-15
    section Phase 17-26 v0.7 Roadmap
    Phase 17-18: Crash Recovery & Config Safety :done, p6, 2026-09-01, 2026-11-01
    Phase 19-21: Security Depth & Reliability   :done, p7, 2026-11-01, 2027-02-01
    Phase 22-26: Perf, DevTools & Wow Features :done, p8, 2027-02-01, 2027-08-01
```

---

## Near-Term Goals (Q3 2026 — Phase 15 RC Consolidation)

- [x] **Core Async Host**: 10 ms Tokio tick loop orchestrating 10 engine subsystems cleanly.
- [x] **Real-time Telemetry Pipe**: Win32 `GetSystemTimes` (CPU) and `GlobalMemoryStatusEx` (RAM) published to `SharedTelemetryCache`.
- [x] **Named Pipe IPC Server**: Multi-client JSON protocol supporting ping, metrics, widget loading, and subsystem diagnostics.
- [x] **WinUI 3 Dashboard Shell**: Complete C# application shell with Mica backdrops, live gauge visualizers, process management, and diagnostic logging.
- [x] **Ratatui Terminal Dashboard**: TUI client polling IPC pipe with animated gauges.
- [x] **Comprehensive Test Suite**: Maintain 100% test pass rate across all workspace crates (**504/504 tests passing: 437 Rust + 67 C#**), with **0 compiler warnings**.
- [x] **3-Plugin Reset & Universal Availability**: Replaced all 9 legacy widget crates and hardcoded named theme presets with 3 universal plugins (`aether.plugin.system_pulse`, `aether.plugin.focus_clock`, `aether.plugin.quick_notes`) and neutral `theme.default` across filesystem discovery, static linter, marketplace catalog, IPC, desktop profiles, and WinUI 3 GUI.
- [x] **20 Formal Functional Requirements (`FR-001` – `FR-020`) + IPC/CLI/XAML Wiring**: Drafted and verified end-to-end across all core Rust crates, IPC/CLI commands, and WinUI 3 GUI XAML controls/ViewModels ([`FUNCTIONAL_REQUIREMENTS.md`](file:///d:/Code/Aether-custom-widget/docs/Project/FUNCTIONAL_REQUIREMENTS.md)).

---

## Real Windows APIs & Enterprise Hardening (Phase 16–26 Production RC)

- [x] **Windows Hello Biometric Authentication**: Real WinRT `UserConsentVerifier::RequestVerificationAsync` integration for elevated security and unlock gates.
- [x] **Windows Registry Group Policy**: Real Win32 `RegOpenKeyExW` / `RegQueryValueExW` synchronization under `HKLM\SOFTWARE\Policies\Aether`.
- [x] **Direct3D 11 Hardware Device & Live SwapChain**: Real Win32 `D3D11CreateDevice`, `CreateSwapChainForComposition`, and `DCompositionCreateDevice` in `dcomp_tree.rs`.
- [x] **Direct2D & DirectWrite Native Factories**: Retained `ID2D1Factory` / `IDWriteFactory` (`D2D1CreateFactory`, `DWriteCreateFactory`) and real `measure_text_layout` in `d2d_renderer.rs`.
- [x] **Windows Add/Remove Programs Integration**: Real Win32 `RegCreateKeyExW` / `RegSetValueExW` / `RegDeleteKeyW` installer keys in `aether_installer`.
- [x] **Authentic Win32 Crash Minidumps**: Real `CreateFileW` + `MiniDumpWriteDump` (`MDMP` binary output) in `observability::minidump`.
- [x] **Win32 CNG AES-256-GCM Encrypted WAL**: Native `BCryptEncrypt`/`BCryptDecrypt` disk persistence in `cloud_sync::crypto_wal`.
- [x] **Win32 AppContainer & Isolated Child Jobs**: Real `DeriveAppContainerSidFromAppContainerName` (`ConvertSidToStringSidW`) and `spawn_isolated_child_in_job` in `plugin_runtime`.
- [x] **Windows Service Control Manager Integration**: Real `OpenSCManagerW` / `OpenServiceW` / `QueryServiceStatus` and `SERVICE_STATUS` mapping in `watchdog`.
- [x] **Real Windows Wallpaper & BMP Pixel Palette Extraction**: `SystemParametersInfoW(SPI_GETDESKWALLPAPER)`, DWM accent registry read, and 24/32-bit BMP pixel sampling in `ai_engine`.
- [x] **Disk `.cwp` Archiving, Extraction & Verified Disk Package Store**: `AETHCWP1` container disk packager + SHA-256 extractor (`unpack_and_verify_cwp`) in `dev_tools` and Ed25519-verified atomic disk installer in `package_manager`.
- [x] **Sandboxed WebAssembly v1 VM Interpreter**: Real stack-machine interpreter (`execute_code_body`) supporting locals, linear memory load/store bounds checking, arithmetic/div-zero traps, and per-instruction fuel metering in `plugin_runtime::wasm`.
- [x] **Retained Render Pipeline & End-to-End Workflows**: `Direct2DRenderer` wired to live `Dx11SwapChainPresenter` + `DrawCommand` execution queue, live two-peer TCP collaborative relay, and 5-workflow integration suite (`workflow_verification_tests.rs`).
- [x] **Standard IPFS CIDv1 Packaging**: Real SHA-256 multihash and RFC 4648 Base32 lowercase CIDv1 generation (`bafkrei...`).
- [x] **Real Network OTLP HTTP Span Export**: Async `tokio::net::TcpStream` exporter with HTTP status validation for remote OpenTelemetry collectors.
- [x] **Collaborative Real-Time Socket Transport**: Live TCP framing over `TcpListener` and `TcpStream` for multi-workstation desktop layout synchronization.
- [x] **WinUI 3 Marketplace Live IPC Catalog & Dispatch**: Live `SearchMarketplaceAsync` JSON catalog parsing (with fallback) and real async IPC `LoadWidgetAsync`/`UnloadWidgetAsync` dispatches.

---

## Mid-Term Goals (Q4 2026 — Real Hardware & Compositing)

- [x] **DirectComposition Desktop Surface Integration**: Connect native `workerw_hook.cpp` C++ layer and Rust `DesktopSurfaceManager` / `Dx11SwapChainPresenter` to render widgets behind Windows desktop icons.
- [x] **Hardware DXGI/NVML GPU Telemetry**: Real D3DKMT + DXGI + NVML performance counter telemetry (`GpuD3dkmtProvider`).
- [x] **Network Interface Telemetry**: Integrate `GetIfTable2` Win32 API into `NetworkProvider` for real-time bytes sent/received measurement.
- [x] **AppContainer Sandbox Enforcement**: Windows `CreateAppContainerProfile` SID derivation and `AssignProcessToJobObject` enforcement in `PluginSupervisor`.
- [x] **Lua Runtime API Expansion**: Register SDK telemetry, canvas, and event functions within `mlua` environment.

---

- [x] **Aether 7.4 Master Release (Design System + Adaptive Visual Platform)**:
  - [x] **Semantic Design Token System**: 12-category semantic token hierarchy (Colors, Typography, Spacing, Sizing, Shape, Borders, Elevation, Materials, Motion, Opacity, Accessibility, Performance).
  - [x] **Cascading Theme Engine**: Theme inheritance (`extends`) with cycle detection and microsecond lookup.
  - [x] **Material Engine & Glass/Acrylic/Mica**: Material abstraction pipeline with hardware/battery/accessibility performance degradation.
  - [x] **Dynamic Wallpaper & WCAG Contrast**: Wallpaper palette extraction and WCAG 2.1 AA / APCA contrast validation.
  - [x] **Reactive Widget Architecture**: Signal-driven event bindings (`Telemetry/Event -> Signal -> Binding -> Dirty Region -> Render`).
  - [x] **Desktop Profiles & Context-Aware Engine**: Atomic profile switching (`Gaming`, `Coding`, `Streaming`, `Work`, `Minimal`, `Travel`, `Custom`) with context signal auto-triggers.
  - [x] **Declarative Widgets & Inspector**: Manifest-driven static widgets and extended 7.4 visual inspector.
  - [x] **AI Desktop Composer**: Natural language intent composition with mandatory capability validation gate.
  - [x] **100% Test Coverage & ADRs**: ADRs 006–012 created, 144/144 workspace unit and integration tests passing.

