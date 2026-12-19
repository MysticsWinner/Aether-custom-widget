<div align="center">

# Aether

### Hardware-Accelerated, Zero-Trust Desktop Customization Platform for Windows 11

[![Version: v0.7.0](https://img.shields.io/badge/Version-v0.7.0--RC-7C3AED?style=flat-square)](docs/Release/RELEASE_NOTES.md)
[![Platform: Windows 11](https://img.shields.io/badge/Platform-Windows%2011%20(x86__64%20%7C%20ARM64)-0078D4?style=flat-square&logo=windows11&logoColor=white)](docs/Platform/Windows.md)
[![Rust 2021](https://img.shields.io/badge/Rust-2021%20%2B%20WinUI%203-E05D44?style=flat-square&logo=rust&logoColor=white)](docs/Development/BUILD.md)
[![Tests: 537/537 Passing](https://img.shields.io/badge/Tests-537%2F537%20Passing-2EA44F?style=flat-square)](docs/Testing/TESTING.md)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-blue?style=flat-square)](LICENSE)

[Features](#-key-features) · [Built-in Plugins](#-built-in-universal-plugins) · [Architecture](#-architecture-at-a-glance) · [Quick Start](#-getting-started) · [Build a Plugin](#-create-a-plugin-in-minutes) · [FAQ](#-security-safety--faq) · [Documentation](#-documentation-hub)

</div>

---

## What is Aether?

**Aether** brings fast, modular, live desktop widgets to **Windows 11** without the overhead, crashes, or trust risks of legacy scripting engines. A single Rust daemon collects real hardware telemetry once per cycle and composites GPU-accelerated widget surfaces directly behind your desktop icons (`WorkerW` via **DirectComposition / Direct2D**).

- **Non-invasive by design:** Aether never patches Windows system files, Explorer binaries, or core OS DLLs. It runs as a clean user-mode overlay with automatic `Explorer.exe` crash recovery and clean uninstall support.
- **Fault-isolated:** Plugins run behind strict capability permissions, sandbox limits, and crash circuit breakers — a misbehaving widget is quarantined instead of taking down your desktop.
- **Built for daily use:** Manage everything from a native **WinUI 3 dashboard** (13 MVVM pages with Mica backdrop) or a lightweight **Ratatui terminal dashboard**.

> **Status:** `v0.7.0` Release Candidate · **28 Cargo workspace members** (27 crates under `crates/` + `tests`) · **27** completed functional requirements (`FR-001`–`FR-027`) · **14** tracked non-completed requirements ([`NON_COMPLETED_REQUIREMENTS.md`](docs/Project/NON_COMPLETED_REQUIREMENTS.md)) · **537/537** automated tests passing with **0 warnings**.

---

## ✨ Key Features

| Capability | What You Get |
|---|---|
| **GPU-Accelerated Rendering** | Direct3D 11 swapchain presentation with DirectComposition visual trees, retained Direct2D/DirectWrite factories, dirty-region tracking, and adaptive refresh scaling up to **144 Hz+**. |
| **"Collect Once, Publish Everywhere" Telemetry** | A single 10 ms engine tick gathers real Win32 hardware metrics (CPU, RAM, GPU, Network, Battery, Audio, Processes) into `SharedTelemetryCache` — zero redundant OS API calls per widget. |
| **Multi-Runtime Plugin Ecosystem** | Author widgets in **Rust**, **Lua 5.4** (bounded instruction hooks), **WebAssembly**, **C# (.NET 8)**, or **TypeScript** using a single unified `WidgetLifecycle` contract and Schema A `widget.toml` manifest. |
| **Native Management Dashboards** | Control widgets, diagnostics, profiles, marketplace packages, snapshots, design tokens, and security policies from the **WinUI 3 Dashboard** (13 pages) or **Ratatui TUI**. |
| **Neutral Adaptive Design System** | 12-category semantic design token system (`theme_engine`) built on a neutral `theme.default` fallback with **Dark / Light / System** mode toggling, wallpaper palette extraction, and **WCAG 2.1** contrast protection. |
| **Zero-Trust Security & Resilience** | AppContainer SID derivation, JobObject limits, Ed25519-signed `.cwp` packages, BLAKE3 integrity checks, `NetworkPolicyFirewall` domain/rate caps, Windows Hello `AuthGate`, Registry Group Policy, atomic snapshots, and Safe Mode recovery. |

---

## 🧩 Built-in Universal Plugins

Aether ships with **3 clean, first-party plugins** available across workspace discovery, static linting, marketplace search/install, Named Pipe IPC, desktop profiles, the `DesktopWidgetWindow` overlay, TUI, and WinUI 3 Dashboard:

| Plugin | Manifest ID | Marketplace Slug | Category | Refresh | Highlights |
|---|---|---|---|---|---|
| **System Pulse Telemetry** | `aether.plugin.system_pulse` | `system-pulse` | Monitoring | `250 ms` | Live CPU%, GPU%, and RAM readouts from `SharedTelemetryCache`, reactive signals, and `TelemetryAlertEvaluator` warning/critical badges. |
| **Focus Clock & Pomodoro** | `aether.plugin.focus_clock` | `focus-clock` | Productivity | `500 ms` | Real `SystemTime` UTC clock (`HH:MM:SS UTC`), Pomodoro phase state machine (focus / short break / long break), and interactive `HitTestTree` controls. |
| **Quick Notes & Command Pad** | `aether.plugin.quick_notes` | `quick-notes` | Utilities | `1000 ms` | Sticky note CRUD (`add`, `remove`, `toggle_pin`), pinned-first ordering, and atomic disk persistence via `FileSettingsStore`. |

---

## 🏗 Architecture at a Glance

```mermaid
graph TB
    subgraph UI["1. Management & UI Layer"]
        WinUI["WinUI 3 Dashboard (13 MVVM Pages, Mica)"]
        TUI["Ratatui Terminal Dashboard (dashboard_tui)"]
    end

    subgraph IPC["2. IPC & Transport Layer"]
        Pipe["Named Pipe Server\n(\\\\.\\pipe\\CustomWidgetEngineControlPipe)"]
        Shm["SPMC Shared-Memory Ring Buffer"]
    end

    subgraph Core["3. Rust Core Daemon (core_engine)"]
        Loop["10 ms Async Engine Loop & EventBus"]
        Subsystems["Subsystems: Telemetry · Render · Theme · Plugin\nMarketplace · Cloud Sync · AI · Production"]
        Plugins["Built-in Universal Plugins\nsystem_pulse · focus_clock · quick_notes"]
    end

    subgraph OS["4. Windows 11 OS & Hardware Layer"]
        Cache["SharedTelemetryCache\n(Atomic Scalars + RwLock Snapshots)"]
        Win32["Win32 / WinRT APIs\n(D3D11 · D2D · DWrite · CNG · Hello · GPO)"]
        Shell["Desktop Surface (WorkerW / DirectComposition)"]
    end

    WinUI <--> Pipe
    TUI <--> Pipe
    WinUI -.-> Shm
    Pipe <--> Loop
    Loop --> Subsystems
    Subsystems --> Cache
    Plugins --> Cache
    Subsystems --> Shell
    Cache --> Win32
    Shell --> Win32
```

Deep dives: **[ARCHITECTURE.md](docs/Architecture/ARCHITECTURE.md)** · **[ADR.md](docs/Architecture/ADR.md)** · **[DATA_FLOW.md](docs/Architecture/DATA_FLOW.md)** · **[IPC_PROTOCOL.md](docs/Architecture/IPC_PROTOCOL.md)** · **[RENDER_PIPELINE.md](docs/Architecture/RENDER_PIPELINE.md)**

---

## ⚡ Performance & Efficiency

Target and benchmarked comparisons against legacy desktop widget engines (methodology and raw metrics in [PERFORMANCE_OVERVIEW.md](docs/Performance/PERFORMANCE_OVERVIEW.md) and [BENCHMARK_METHODOLOGY.md](docs/Performance/BENCHMARK_METHODOLOGY.md)):

| Metric | Aether Platform | Rainmeter (Legacy) | Improvement | Reference |
|---|---|---|---|---|
| **Idle CPU Usage (100 Widgets)** | `< 0.08% CPU` | 8.5% – 12.0% CPU | **40x+ Lower CPU** | [BENCHMARK_METHODOLOGY.md](docs/Performance/BENCHMARK_METHODOLOGY.md) |
| **Physical RAM Footprint** | `< 22 MB RAM` | 120 MB – 350 MB+ | **80%+ RAM Savings** | [PERFORMANCE_OVERVIEW.md](docs/Performance/PERFORMANCE_OVERVIEW.md) |
| **Cold Startup Latency** | `< 45 ms` | 1,650 ms | **37x Faster Boot** | [Startup_Shutdown.md](docs/Architecture/Startup_Shutdown.md) |
| **Max Refresh Rate** | `144 Hz+ Native` | 30 Hz – 60 Hz | **Zero Tear / Adaptive Pacing** | [CORE_RENDERING.md](docs/Architecture/CORE_RENDERING.md) |
| **Crash Fault Isolation** | AppContainer (`< 5 ms` recovery) | Full Process Crash | **100% Host Uptime** | [SANDBOX.md](docs/Security/SANDBOX.md) |

---

## 🚀 Getting Started

### Prerequisites

| Component | Requirement |
|---|---|
| **OS** | Windows 11 (`x86_64` or `ARM64`, build 22000+) |
| **Rust Engine** | Rust 1.78+ (`stable-x86_64-pc-windows-msvc` or ARM64 MSVC target), Edition 2021 |
| **WinUI 3 Dashboard** *(optional)* | .NET 8.0 SDK + Visual Studio 2022 with Windows App SDK 1.5 workload |
| **C++ WorkerW Hook** *(optional)* | MSVC v143 toolset / CMake 3.20+ |

### Option 1: Package & Install Local Binaries

Build the runtime binaries and package them cleanly into `%LOCALAPPDATA%\Aether\bin\` (strictly compiled executables and runtime assets — **no source code** — plus a Windows Add/Remove Programs uninstall entry):

```powershell
cargo build -p core_engine -p dashboard_tui
cargo run -p aether_installer
```

### Option 2: Run from Source

```powershell
# Launch core engine daemon + TUI together in separate windows:
.\launch.ps1

# Or run components manually:
cargo run -p core_engine       # Terminal 1: Background engine daemon
cargo run -p dashboard_tui     # Terminal 2: Ratatui live TUI dashboard

# Build the WinUI 3 GUI management dashboard:
dotnet build src_gui/CustomWidget.Dashboard/CustomWidget.Dashboard.csproj
```

### Verify Compilation & Run All 537 Automated Tests

```powershell
# Rust workspace check (0 warnings, 0 errors):
cargo check --workspace --all-targets

# Rust backend & integration suite (461 tests passing):
cargo test --workspace -- --test-threads=1

# C# WinUI 3 GUI & SDK suite (76 tests passing):
dotnet test src_gui/CustomWidget.Dashboard.Tests/CustomWidget.Dashboard.Tests.csproj
```

---

## 🛠 Create a Plugin in Minutes

Every Aether widget uses a clean Schema A `widget.toml` manifest (validated by `WidgetManifest::validate()` and `aether widget lint`). Here is the real manifest for `system_pulse_widget`:

```toml
[metadata]
id = "aether.plugin.system_pulse"
name = "System Pulse Telemetry"
version = "1.0.0"
author = "Aether Platform"
update_interval_ms = 250

[layout]
width = 360.0
height = 240.0
padding = 16.0
gap = 8.0
dock = "top_right"

[[elements]]
id = "cpu_usage_label"
element_type = "text"
binding = "sys.cpu_usage"
font_size = 13.0
color_token = "theme.text_primary"

[[elements]]
id = "cpu_usage_bar"
element_type = "progress_bar"
binding = "sys.cpu_usage"
color_token = "theme.accent"
```

Implement the 6-pillar `WidgetLifecycle` trait (`on_load`, `on_mount`, `on_update`, `on_unmount`, `on_unload`, `state`), emit `DrawCommand` batches via `BatchRenderCanvas`, and verify with the CLI linter.

SDK Guides: **[WIDGET_API.md](docs/API/WIDGET_API.md)** · **[RUST_SDK.md](docs/API/RUST_SDK.md)** · **[CSHARP_API.md](docs/API/CSHARP_API.md)** · **[TYPESCRIPT_API.md](docs/API/TYPESCRIPT_API.md)** · **[LUA_API.md](docs/API/LUA_API.md)** · **[PLUGIN_API.md](docs/API/PLUGIN_API.md)** · **[MARKETPLACE_CLI.md](docs/Development/MARKETPLACE_CLI.md)**

---

<details>
<summary><b>📂 Repository Layout (27 crates under <code>crates/</code> + <code>tests/</code> + WinUI 3 GUI)</b></summary>

```text
Aether-custom-widget/
├── Cargo.toml                 # Workspace manifest (28 members: 27 crates + tests)
├── launch.ps1                 # PowerShell launcher for daemon + TUI
├── AETHER_MASTER_REPORT.md    # Source-verified master technical reference
├── .agents/AGENTS.md          # Governance rules, crate map & testing protocol
├── crates/
│   ├── core_engine/           # Async daemon, subsystems, IPC server, D2D/DComp overlay
│   ├── system_providers/      # Win32 hardware collectors, alerts & SharedTelemetryCache
│   ├── widget_sdk/            # WidgetLifecycle, BatchRenderCanvas, signals, settings
│   ├── system_pulse_widget/   # Built-in plugin: live CPU/GPU/RAM & alert pulse
│   ├── focus_clock_widget/    # Built-in plugin: UTC clock & interactive Pomodoro timer
│   ├── quick_notes_widget/    # Built-in plugin: pinned sticky notes & atomic persistence
│   ├── widget_parser/         # TOML widget manifest schema & strict validator
│   ├── ipc_protocol/          # ControlCommand/DomainCommand enums & SPMC ring buffer
│   ├── plugin_runtime/        # AppContainer sandbox supervisor & Wasm VM interpreter
│   ├── layout_engine/         # taffy Flexbox layout, grid snapping & position store
│   ├── theme_engine/          # 12-category design tokens & neutral theme.default engine
│   ├── animation_engine/      # Spring physics, easing curves, CubicBezier & timelines
│   ├── lua_runtime/           # Sandboxed Lua 5.4 scripting host with instruction caps
│   ├── package_manager/       # Ed25519-verified .cwp installer, catalog & IPFS CIDv1
│   ├── cloud_sync/            # CRDT sync, CNG AES-256-GCM WAL & TCP relay
│   ├── ai_engine/             # AI composer, wallpaper palette extractor & security gate
│   ├── production_engine/     # Security audits, stress harness, chaos & updater
│   ├── dashboard_tui/         # Ratatui terminal dashboard over Named Pipe IPC
│   ├── installer/             # Windows setup wizard & ARP uninstall registration
│   ├── recovery_manager/      # Crash loop detection, circuit breaker, Safe Mode & rollback
│   ├── config_manager/        # Atomic config persistence, 5-gen backups & snapshots
│   ├── capability_broker/     # Permission tokens, GrantStore & NetworkPolicyFirewall
│   ├── watchdog/              # Heartbeat supervisor & Windows SCM integration
│   ├── event_recorder/        # Time-travel event stream recorder & JSONL replay
│   ├── observability/         # Prometheus, ETW, MiniDumpWriteDump & OTLP exporter
│   ├── dev_tools/             # Hot-reloader, discovery scanner, linter & aether CLI
│   └── enterprise/            # Registry GPO engine, SHA-256 audit log & Windows Hello
├── src_gui/
│   ├── CustomWidget.Dashboard/        # WinUI 3 management app (13 MVVM pages)
│   └── CustomWidget.Dashboard.Tests/  # 76 MSTest unit & integration tests
├── bindings/                  # C# (.NET 8) and TypeScript widget SDK bindings
├── native/                    # Native C++ WorkerW desktop shell hook
├── tests/                     # Cross-crate integration, interface, system & workflow tests
└── docs/                      # Complete 15-domain documentation portal (see docs/README.md)
```

Full crate-by-crate breakdown: **[docs/Development/WORKSPACE.md](docs/Development/WORKSPACE.md)**

</details>

---

## 🔐 Security, Safety & FAQ

<details>
<summary><b>Does Aether modify Windows system files or Explorer?</b></summary>
No. Aether attaches a user-mode overlay surface behind desktop icons via the standard <code>WorkerW</code> / DirectComposition pipeline and automatically rebinds if <code>Explorer.exe</code> restarts.
</details>

<details>
<summary><b>Where are binaries, configs, and widget settings stored?</b></summary>
<ul>
<li><strong>Installed binaries:</strong> <code>%LOCALAPPDATA%\Aether\bin\</code> (compiled executables and runtime assets only — zero source code).</li>
<li><strong>Installed packages:</strong> <code>%LOCALAPPDATA%\Aether\packages\</code> (Ed25519-verified atomic disk store).</li>
<li><strong>Per-widget settings:</strong> <code>%LOCALAPPDATA%\Aether\widget_settings\&lt;widget_id&gt;.json</code>.</li>
</ul>
</details>

<details>
<summary><b>What happens if a plugin crashes or misbehaves?</b></summary>
<code>recovery_manager</code> detects repeated crashes, trips the circuit breaker, quarantines the offending widget with TTL expiry, and offers Safe Mode boot and atomic snapshot rollback — keeping the host daemon and desktop unaffected.
</details>

<details>
<summary><b>How does theming work without bundled theme presets?</b></summary>
Aether uses a neutral <code>theme.default</code> token schema (<code>theme_engine</code>) with live <strong>Dark / Light / System</strong> mode switching, WCAG 2.1 contrast enforcement, and dynamic wallpaper accent extraction.
</details>

<details>
<summary><b>Will unsigned or locally built binaries trigger Windows SmartScreen?</b></summary>
Local developer builds from source are unsigned by default, so SmartScreen may prompt on first run if redistributed. Review <a href="docs/Security/SIGNATURES_AND_UPDATES.md">SIGNATURES_AND_UPDATES.md</a> for package signing and verification details.
</details>

---

## 🗺 Roadmap & Current Status

- [x] Core async engine daemon, 10 ms `SharedTelemetryCache`, and Named Pipe IPC server
- [x] Native Direct3D 11 / DirectComposition / Direct2D / DirectWrite desktop rendering pipeline
- [x] Real Windows APIs across telemetry, minidumps (`MiniDumpWriteDump`), CNG AES-256-GCM, AppContainer SIDs, Windows Hello, Registry GPO, SCM watchdog, and Add/Remove Programs
- [x] Clean-slate reset to **3 universal built-in plugins** (`system_pulse`, `focus_clock`, `quick_notes`) + neutral `theme.default`
- [x] **27** completed formal functional requirements (`FR-001`–`FR-027`) verified across Rust backend, CLI/IPC, security hardening, real Windows telemetry, and WinUI 3 GUI
- [x] **537/537** automated tests passing (**461 Rust** + **76 C# GUI/SDK**), **0 warnings**
- [ ] **14** remaining non-completed/partial requirements (`FR-NC-001`–`FR-NC-014`) — tracked exclusively in **[NON_COMPLETED_REQUIREMENTS.md](docs/Project/NON_COMPLETED_REQUIREMENTS.md)** and **[PLAN_0_8.md](docs/Project/PLAN_0_8.md)**

---

## 📚 Documentation Hub

> ### 👉 **[Open the Master Documentation Index (`docs/README.md`)](docs/README.md)**
> Complete, role-guided catalog covering all **100 documentation files** across 15 domains with governance priority order and quick navigation.

### Essential Links

| Category | Document | Description |
|---|---|---|
| **Master Index** | **[docs/README.md](docs/README.md)** | Full directory of every document in `docs/` organized by role and domain |
| **Technical Reference** | [AETHER_MASTER_REPORT.md](AETHER_MASTER_REPORT.md) | Source-code-verified project encyclopedia and remediation summary |
| **Architecture** | [ARCHITECTURE.md](docs/Architecture/ARCHITECTURE.md) | System topology, 9-state subsystem & 11-state widget lifecycles |
| **Decisions (ADRs)** | [ADR.md](docs/Architecture/ADR.md) | Formal Architectural Decision Records and trade-off rationales |
| **Active Plugins** | [Widgets.md](docs/Core/Widgets.md) | Specs for `system_pulse`, `focus_clock`, and `quick_notes` |
| **Widget & SDK APIs** | [WIDGET_API.md](docs/API/WIDGET_API.md) · [IPC_API.md](docs/API/IPC_API.md) | 6-pillar widget API, SDK bindings, and Named Pipe JSON protocol |
| **Security & Sandbox** | [SECURITY_ARCHITECTURE.md](docs/Security/SECURITY_ARCHITECTURE.md) | Zero-trust model, STRIDE threat model, AppContainer, and firewall |
| **Performance** | [PERFORMANCE_OVERVIEW.md](docs/Performance/PERFORMANCE_OVERVIEW.md) | Benchmarks, memory analysis, and profiling reports |
| **Status & Requirements** | [FEATURE_STATUS.md](docs/Project/FEATURE_STATUS.md) · [FUNCTIONAL_REQUIREMENTS.md](docs/Project/FUNCTIONAL_REQUIREMENTS.md) · [NON_COMPLETED_REQUIREMENTS.md](docs/Project/NON_COMPLETED_REQUIREMENTS.md) | Subsystem matrix, completed `FR-001`–`FR-027`, and non-completed `FR-NC-001`–`FR-NC-014` |
| **Build & Crates** | [BUILD.md](docs/Development/BUILD.md) · [WORKSPACE.md](docs/Development/WORKSPACE.md) | Build instructions and 27-crate + `tests/` inventory |
| **Testing & QA** | [TESTING.md](docs/Testing/TESTING.md) · [QA_CHECKLIST.md](docs/Testing/QA_CHECKLIST.md) | Testing governance and 537-test distribution |
| **Release & PRs** | [PR_DESCRIPTION.md](docs/Release/PR_DESCRIPTION.md) · [RELEASE_NOTES.md](docs/Release/RELEASE_NOTES.md) | Release engineering notes and latest PR summary |

---

## 🤝 Contributing, Governance & License

- Contributions must follow **[CONTRIBUTING.md](docs/Development/CONTRIBUTING.md)** and the mandatory testing and documentation rules in **[.agents/AGENTS.md](.agents/AGENTS.md)**.
- Security vulnerabilities: review **[SECURITY.md](SECURITY.md)** before reporting.
- Every change requires passing Rust and C# builds/tests, documentation updates, and zero compiler warnings.
- Dual-licensed under **`MIT OR Apache-2.0`** — see **[LICENSE](LICENSE)** and **[Cargo.toml](Cargo.toml)**.
