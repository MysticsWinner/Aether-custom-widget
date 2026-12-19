# Aether — Master Documentation Index

Welcome to the central documentation portal for **Aether**, a hardware-accelerated, zero-trust desktop customization platform for Windows 11 (`x86_64` & `ARM64`).

> **← Back to [Root README](../README.md)** · **Source-verified Audit: [AETHER_MASTER_REPORT.md](../AETHER_MASTER_REPORT.md)** · **Workspace Governance: [AGENTS.md](../.agents/AGENTS.md)**

---

## Governance Priority Order

When resolving conflicts between specifications, follow this strict precedence order defined in [AGENTS.md](../.agents/AGENTS.md):

| Priority | Domain | Scope |
|:---:|---|---|
| **1** | **[AGENTS.md](../.agents/AGENTS.md)** | Governance, workflow rules, mandatory testing protocol, and project knowledge base |
| **2** | **[Architecture/](#architecture)** | System topology, rendering pipeline, IPC protocol, threading, memory model, and ADRs |
| **3** | **[Development/](#development)** | Build guide, coding standards, contributing rules, workspace crate map, and CLI docs |
| **4** | **[Testing/](#testing)** | Testing governance, unit/integration/stress test suites, and QA checklists |
| **5** | **[Security/](#security)** | Zero-trust architecture, STRIDE threat model, AppContainer sandbox, and signatures |
| **6** | **[Performance/](#performance)** | Benchmark methodology, profiling results, and memory allocation analysis |
| **7** | **[API/](#api--sdks)** | Rust, C#, TypeScript, Lua, native C ABI, IPC JSON, and widget development APIs |

---

## Start Here by Role

| Role | Recommended Reading Path |
|---|---|
| **New User / Evaluator** | [Root README](../README.md) → [PROJECT_OVERVIEW.md](Project/PROJECT_OVERVIEW.md) → [Widgets.md](Core/Widgets.md) → [Dashboard.md](GUI/Dashboard.md) → [TUI.md](GUI/TUI.md) |
| **Plugin / Widget Author** | [WIDGET_API.md](API/WIDGET_API.md) → [RUST_SDK.md](API/RUST_SDK.md) / [LUA_API.md](API/LUA_API.md) / [TYPESCRIPT_API.md](API/TYPESCRIPT_API.md) / [CSHARP_API.md](API/CSHARP_API.md) → [MARKETPLACE_CLI.md](Development/MARKETPLACE_CLI.md) |
| **Core Rust Contributor** | [AGENTS.md](../.agents/AGENTS.md) → [ARCHITECTURE.md](Architecture/ARCHITECTURE.md) → [BUILD.md](Development/BUILD.md) → [WORKSPACE.md](Development/WORKSPACE.md) → [CONTRIBUTING.md](Development/CONTRIBUTING.md) → [TESTING.md](Testing/TESTING.md) |
| **WinUI 3 GUI Developer** | [Dashboard.md](GUI/Dashboard.md) → [Diagnostics.md](GUI/Diagnostics.md) → [Settings.md](GUI/Settings.md) → [IPC_API.md](API/IPC_API.md) → [CSHARP_API.md](API/CSHARP_API.md) |
| **Security / Enterprise Reviewer** | [SECURITY_ARCHITECTURE.md](Security/SECURITY_ARCHITECTURE.md) → [THREAT_MODEL.md](Security/THREAT_MODEL.md) → [SANDBOX.md](Security/SANDBOX.md) → [PERMISSIONS.md](Security/PERMISSIONS.md) → [SIGNATURES_AND_UPDATES.md](Security/SIGNATURES_AND_UPDATES.md) |

---

## Quick Domain Navigation

[Architecture](#architecture) · [Development](#development) · [Testing](#testing) · [Security](#security) · [Performance](#performance) · [API & SDKs](#api--sdks) · [Core Subsystems](#core-subsystems) · [Rendering](#rendering) · [GUI & TUI](#gui--tui) · [Project & Roadmap](#project--roadmap) · [Release](#release) · [Platform Support](#platform-support) · [AI & Agent Guides](#ai--agent-guides) · [Bugs & Tech Debt](#bugs--tech-debt) · [Archive](#archive)

---

## Root Governance & Master References

| Document | Description |
|---|---|
| [README.md](../README.md) | Product overview, active plugins, quick start, FAQ, and architecture summary |
| [AETHER_MASTER_REPORT.md](../AETHER_MASTER_REPORT.md) | Source-code-verified master technical reference and remediation report |
| [SECURITY.md](../SECURITY.md) | Vulnerability reporting policy and security hardening summary |
| [LICENSE](../LICENSE) | Dual MIT / Apache-2.0 license notice matching `Cargo.toml` |
| [.agents/AGENTS.md](../.agents/AGENTS.md) | Workspace rules, crate map, mandatory testing protocol, and engineering standards |

---

## Architecture

| Document | Description |
|---|---|
| [Architecture/ARCHITECTURE.md](Architecture/ARCHITECTURE.md) | High-level system architecture, topology, and subsystem/widget lifecycles |
| [Architecture/SYSTEM_OVERVIEW.md](Architecture/SYSTEM_OVERVIEW.md) | Executive overview of Aether components and platform boundaries |
| [Architecture/ADR.md](Architecture/ADR.md) | Formal Architectural Decision Records (ADR index and rationales) |
| [Architecture/CORE_RENDERING.md](Architecture/CORE_RENDERING.md) | Core rendering engine architecture and composition strategy |
| [Architecture/RENDER_PIPELINE.md](Architecture/RENDER_PIPELINE.md) | End-to-end frame submission and Direct2D/DirectComposition pipeline |
| [Architecture/DATA_FLOW.md](Architecture/DATA_FLOW.md) | "Collect Once, Publish Everywhere" telemetry and draw-command data flow |
| [Architecture/DEPENDENCY_GRAPH.md](Architecture/DEPENDENCY_GRAPH.md) | Workspace crate dependency graph and layering constraints |
| [Architecture/EVENT_SYSTEM.md](Architecture/EVENT_SYSTEM.md) | Broadcast event bus, replay taxonomy, and snapshot reconciliation |
| [Architecture/IPC_PROTOCOL.md](Architecture/IPC_PROTOCOL.md) | Named Pipe control channel and SPMC shared-memory ring buffer protocol |
| [Architecture/Memory_Model.md](Architecture/Memory_Model.md) | Concurrency guarantees, atomic scalar fast-path, and seqlock snapshots |
| [Architecture/Startup_Shutdown.md](Architecture/Startup_Shutdown.md) | Daemon boot sequence, initialization rollback, and graceful shutdown |
| [Architecture/THREADING_MODEL.md](Architecture/THREADING_MODEL.md) | Tokio async runtime topology, UI thread affinity, and worker scheduling |

## Development

| Document | Description |
|---|---|
| [Development/BUILD.md](Development/BUILD.md) | Toolchain prerequisites, build commands, and running the stack |
| [Development/WORKSPACE.md](Development/WORKSPACE.md) | Full inventory of all 27 crates under `crates/`, `tests/`, and SDKs |
| [Development/CONTRIBUTING.md](Development/CONTRIBUTING.md) | Contribution workflow, PR requirements, and review expectations |
| [Development/CODING_STANDARDS.md](Development/CODING_STANDARDS.md) | Rust and C# coding conventions, linting, and style guidelines |
| [Development/CODE_REVIEW.md](Development/CODE_REVIEW.md) | Pull request review checklist and quality gates |
| [Development/DESIGN_DECISIONS.md](Development/DESIGN_DECISIONS.md) | Implementation-level design rationale and trade-off notes |
| [Development/ERROR_HANDLING.md](Development/ERROR_HANDLING.md) | Error propagation strategy (`thiserror` / `anyhow`) and fault boundaries |
| [Development/LOGGING.md](Development/LOGGING.md) | Structured tracing (`tracing`), log levels, and diagnostic capture |
| [Development/MARKETPLACE_CLI.md](Development/MARKETPLACE_CLI.md) | `aether` CLI, `.cwp` package layout, and `widget.toml` manifest schema |
| [Development/REFACTORING_GUIDE.md](Development/REFACTORING_GUIDE.md) | Guidelines for safe modular refactors across workspace crates |

## Testing

| Document | Description |
|---|---|
| [Testing/TESTING.md](Testing/TESTING.md) | Testing strategy, execution commands, and 504-test distribution |
| [Testing/TEST_STRUCTURE.md](Testing/TEST_STRUCTURE.md) | Organization of unit, integration, system, and GUI test projects |
| [Testing/UNIT_TESTS.md](Testing/UNIT_TESTS.md) | Unit test inventory across core crates and built-in plugins |
| [Testing/INTEGRATION_TESTS.md](Testing/INTEGRATION_TESTS.md) | Cross-crate integration, IPC, and end-to-end workflow test coverage |
| [Testing/STRESS_TESTING.md](Testing/STRESS_TESTING.md) | Concurrency, scheduler fairness, and chaos fault-injection testing |
| [Testing/QA_CHECKLIST.md](Testing/QA_CHECKLIST.md) | Pre-release quality assurance verification checklist |

## Security

| Document | Description |
|---|---|
| [Security/SECURITY_ARCHITECTURE.md](Security/SECURITY_ARCHITECTURE.md) | Zero-trust security model, boundaries, and defense-in-depth layers |
| [Security/THREAT_MODEL.md](Security/THREAT_MODEL.md) | STRIDE threat model and mitigation matrix |
| [Security/SANDBOX.md](Security/SANDBOX.md) | Windows AppContainer SID isolation, JobObject caps, and crash containment |
| [Security/PERMISSIONS.md](Security/PERMISSIONS.md) | Capability broker, grant store, and `NetworkPolicyFirewall` rules |
| [Security/SIGNATURES_AND_UPDATES.md](Security/SIGNATURES_AND_UPDATES.md) | Ed25519 `.cwp` package signing, BLAKE3 integrity, and update verification |

## Performance

| Document | Description |
|---|---|
| [Performance/PERFORMANCE_OVERVIEW.md](Performance/PERFORMANCE_OVERVIEW.md) | Performance targets, competitor comparisons, and empirical summary |
| [Performance/BENCHMARK_METHODOLOGY.md](Performance/BENCHMARK_METHODOLOGY.md) | How CPU, RAM, frame time, and boot benchmarks are measured |
| [Performance/MEMORY_ALLOCATION_ANALYSIS.md](Performance/MEMORY_ALLOCATION_ANALYSIS.md) | Allocation budgets, `FrameArena`, LRU caches, and working-set trimming |
| [Performance/PROFILING_RESULTS.md](Performance/PROFILING_RESULTS.md) | Recorded profiling snapshots and hotspot findings |

## API & SDKs

| Document | Description |
|---|---|
| [API/WIDGET_API.md](API/WIDGET_API.md) | 6-pillar `WidgetLifecycle` contract, rendering canvas, and reactive bindings |
| [API/RUST_SDK.md](API/RUST_SDK.md) | Rust `widget_sdk` reference (`BatchRenderCanvas`, signals, `FileSettingsStore`) |
| [API/CSHARP_API.md](API/CSHARP_API.md) | .NET 8 `CustomWidget.SDK` bindings (`IWidget`, `IRenderCanvas`) |
| [API/TYPESCRIPT_API.md](API/TYPESCRIPT_API.md) | `@aether/custom-widget-sdk` TypeScript definitions and usage |
| [API/LUA_API.md](API/LUA_API.md) | Sandboxed Lua 5.4 scripting API and bounded execution hooks |
| [API/PLUGIN_API.md](API/PLUGIN_API.md) | Native plugin C ABI and sandboxed WebAssembly module interface |
| [API/IPC_API.md](API/IPC_API.md) | JSON wire examples for `ControlCommand` IPC endpoints |

## Core Subsystems

| Document | Description |
|---|---|
| [Core/Engine.md](Core/Engine.md) | `core_engine` async host daemon and subsystem orchestrator |
| [Core/Scheduler.md](Core/Scheduler.md) | Cadence-scheduled subsystem runner and deadline-miss tracking |
| [Core/Telemetry.md](Core/Telemetry.md) | Hardware collectors (`system_providers`), alert evaluator, and shared cache |
| [Core/Widget_Runtime.md](Core/Widget_Runtime.md) | Widget host lifecycle, reactive signals, and resource management |
| [Core/Widgets.md](Core/Widgets.md) | Specification for the 3 built-in plugins (`system_pulse`, `focus_clock`, `quick_notes`) |
| [Core/Plugin_Runtime.md](Core/Plugin_Runtime.md) | AppContainer supervisor, API version checks, and Wasm VM runtime |
| [Core/Theme_Engine.md](Core/Theme_Engine.md) | 12-category design token engine, neutral `theme.default`, and hot reload |
| [Core/Layout.md](Core/Layout.md) | `taffy` Flexbox layout, grid snapping, and position persistence |
| [Core/Animation.md](Core/Animation.md) | Spring physics, easing curves, `CubicBezier` solver, and timelines |
| [Core/Package_Manager.md](Core/Package_Manager.md) | `.cwp` package installation, Ed25519 verification, and atomic store |
| [Core/Marketplace.md](Core/Marketplace.md) | Marketplace catalog, topological dependency planner, and IPFS CIDv1 refs |
| [Core/Cloud_Sync.md](Core/Cloud_Sync.md) | CRDT sync, vector clocks, AES-256-GCM WAL, and TCP relay |
| [Core/AI_Engine.md](Core/AI_Engine.md) | AI composer, wallpaper palette extractor, security gate, and intent classifier |

## Rendering

| Document | Description |
|---|---|
| [Rendering/Direct2D.md](Rendering/Direct2D.md) | Retained Direct2D / DirectWrite factories and text layout measurement |
| [Rendering/DirectComposition.md](Rendering/DirectComposition.md) | DirectComposition visual tree and DX11 swapchain presentation |
| [Rendering/Dirty_Regions.md](Rendering/Dirty_Regions.md) | Dirty-rectangle invalidation tracking and bounding-box collapse |
| [Rendering/GPU_Pipeline.md](Rendering/GPU_Pipeline.md) | GPU scheduling, frame pacing, and adaptive refresh-rate scaling |
| [Rendering/WorkerW.md](Rendering/WorkerW.md) | `Progman` / `WorkerW` desktop attachment behind icons and shell recovery |

## GUI & TUI

| Document | Description |
|---|---|
| [GUI/Dashboard.md](GUI/Dashboard.md) | WinUI 3 management dashboard (13 MVVM pages, Mica backdrop) |
| [GUI/Diagnostics.md](GUI/Diagnostics.md) | Real-time telemetry charts, log search/export, and process manager |
| [GUI/Settings.md](GUI/Settings.md) | Theme mode switcher, polling intervals, and per-widget JSON settings |
| [GUI/TUI.md](GUI/TUI.md) | Ratatui terminal dashboard (`dashboard_tui`) over Named Pipe IPC |

## Project & Roadmap

| Document | Description |
|---|---|
| [Project/README.md](Project/README.md) | Domain 00 portal for project metadata and canonical status documents |
| [Project/PROJECT_OVERVIEW.md](Project/PROJECT_OVERVIEW.md) | High-level product vision, scope, and platform goals |
| [Project/Architecture_Overview.md](Project/Architecture_Overview.md) | Executive summary of the Aether architecture |
| [Project/Detailed_Project_Report.md](Project/Detailed_Project_Report.md) | Comprehensive living encyclopedia and subsystem audit |
| [Project/FEATURE_STATUS.md](Project/FEATURE_STATUS.md) | Completed / skeleton / missing matrix across all crates and GUI pages |
| [Project/Project_Status.md](Project/Project_Status.md) | Per-crate readiness and verified test pass matrix |
| [Project/FUNCTIONAL_REQUIREMENTS.md](Project/FUNCTIONAL_REQUIREMENTS.md) | Completed formal functional requirements (`FR-001`–`FR-027`) and verification tests |
| [Project/NON_COMPLETED_REQUIREMENTS.md](Project/NON_COMPLETED_REQUIREMENTS.md) | **Canonical tracker for non-completed / partial functional requirements (`FR-NC-001`–`FR-NC-014`)** |
| [Project/ROADMAP.md](Project/ROADMAP.md) | Phased delivery roadmap from core daemon to v0.7+ production RC |
| [Project/DEVELOPMENT_PHASES.md](Project/DEVELOPMENT_PHASES.md) | Historical and active phase breakdown across the repository lifecycle |
| [Project/PLAN_0_7.md](Project/PLAN_0_7.md) | Milestone plan for Aether v0.7 |
| [Project/PLAN_0_8.md](Project/PLAN_0_8.md) | Planned scope and follow-up goals for Aether v0.8 |
| [Project/Changelog.md](Project/Changelog.md) | Chronological project changelog |
| [Project/Release_Notes.md](Project/Release_Notes.md) | Project-level release notes for v0.7.0 RC |

## Release

| Document | Description |
|---|---|
| [Release/PR_DESCRIPTION.md](Release/PR_DESCRIPTION.md) | Detailed PR / commit summary across features, architecture, and tests |
| [Release/RELEASE_NOTES.md](Release/RELEASE_NOTES.md) | Release engineering notes and verification highlights |
| [Release/RELEASE_PROCESS.md](Release/RELEASE_PROCESS.md) | Packaging, installer verification, and release workflow |
| [Release/PRODUCTION_CHECKLIST.md](Release/PRODUCTION_CHECKLIST.md) | Production readiness sign-off checklist |
| [Release/CHANGELOG_GUIDE.md](Release/CHANGELOG_GUIDE.md) | Conventions for documenting version changes |
| [Release/VERSIONING.md](Release/VERSIONING.md) | Semantic versioning policy for workspace crates and plugin APIs |

## Platform Support

| Document | Description |
|---|---|
| [Platform/Windows.md](Platform/Windows.md) | Primary supported platform: Windows 11 (`x86_64` & `ARM64`) |
| [Platform/Linux.md](Platform/Linux.md) | Planned Linux desktop compatibility notes |
| [Platform/macOS.md](Platform/macOS.md) | Planned macOS desktop compatibility notes |

## AI & Agent Guides

| Document | Description |
|---|---|
| [AI/AGENT_WORKFLOW.md](AI/AGENT_WORKFLOW.md) | AI-assisted engineering workflow and approval gates |
| [AI/AI_GUIDELINES.md](AI/AI_GUIDELINES.md) | Design rules for AI-driven layout/theme/widget features |
| [AI/AI_LIMITATIONS.md](AI/AI_LIMITATIONS.md) | Current boundaries and heuristic fallbacks of `ai_engine` |
| [AI/AI_TASK_CHECKLIST.md](AI/AI_TASK_CHECKLIST.md) | Checklist for verifying AI-generated proposals and edits |
| [AI/PROMPT_LIBRARY.md](AI/PROMPT_LIBRARY.md) | Reusable prompt patterns for Aether workflows |

## Bugs & Tech Debt

| Document | Description |
|---|---|
| [Bugs/README.md](Bugs/README.md) | Issue tracking index and triage conventions |
| [Bugs/BUGS.md](Bugs/BUGS.md) | Tracked defects and resolution status |
| [Bugs/ARCHITECTURE_CONCERNS.md](Bugs/ARCHITECTURE_CONCERNS.md) | Architectural review concerns (`AC-001`–`AC-003`) and resolutions |
| [Bugs/TECH_DEBT.md](Bugs/TECH_DEBT.md) | Technical debt register and remediation notes |
| [Bugs/FUTURE_IDEAS.md](Bugs/FUTURE_IDEAS.md) | Backlog of exploratory enhancements and feature ideas |

## Archive

| Document | Description |
|---|---|
| [archive/MASTER_RELEASE_AUDIT_REPORT.md](archive/MASTER_RELEASE_AUDIT_REPORT.md) | Archived master release audit report and historical verification log |
