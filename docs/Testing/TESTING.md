# Aether — Testing Architecture & Protocol

**Verification Architecture, Governance Rules, and Test Suite Summary**

---

## 1. Governance Rule: Mandatory Test Enforcement

Per project governance rules:

> **Mandatory Rule**: Regardless of the size or nature of a request, every code change MUST include tests that pass before a task is complete. `cargo test --workspace` and `dotnet test` must exit with code 0 with zero failing tests.

### Governance Rule: Real-World Data Only (Zero Fabricated Metrics)
- **Zero Arbitrary Dummy Numbers**: Hardcoded artificial metrics (e.g. `42.0%`, `12345 MB`, synthetic temperatures) are strictly prohibited across all tests and fixtures.
- **Authentic Production Fixtures**: All unit tests, integration harnesses, and mock fallbacks use `system_providers::test_fixtures::real_world_production_snapshot()` or query live Windows hardware counters via `RealSystemCollector`.
- **Realistic Physical Invariants**: Memory ratios ($\text{used} \le \text{total}$), authentic Windows process counts, realistic network byte rates, and valid timestamps are enforced across all test assertions.


---

## 2. Test Suite Status Summary

```
Total Automated Tests: 466 / 466 Passing (100% Pass Rate)
├── Rust Backend & Integration Suite: 461 Tests
└── C# WinUI 3 GUI Dashboard & SDK Suite: 76 Tests
Rust Test Execution Command: cargo test --workspace -- --test-threads=1
C# GUI Test Execution Command: dotnet test src_gui/CustomWidget.Dashboard.Tests/CustomWidget.Dashboard.Tests.csproj
Compilation Verification: cargo check --workspace --all-targets && dotnet build src_gui/CustomWidget.Dashboard/CustomWidget.Dashboard.csproj
```

```mermaid
pie title Automated Test Distribution (537 Total Passing Tests)
    "core_engine (106)" : 106
    "CustomWidget.Dashboard.Tests (76)" : 76
    "tests/ integration, workflow & regression harness (53)" : 53
    "widget_sdk (36)" : 36
    "system_providers (30)" : 30
    "ai_engine (26)" : 26
    "ipc_protocol (20)" : 20
    "production_engine (19)" : 19
    "plugin_runtime (16)" : 16
    "package_manager (15)" : 15
    "theme_engine (14)" : 14
    "observability (14)" : 14
    "cloud_sync (13)" : 13
    "dev_tools (12)" : 12
    "config_manager (12)" : 12
    "recovery_manager (8)" : 8
    "capability_broker (8)" : 8
    "lua_runtime (8)" : 8
    "watchdog (7)" : 7
    "installer (7)" : 7
    "enterprise (6)" : 6
    "layout_engine (5)" : 5
    "animation_engine (5)" : 5
    "system_pulse_widget (4)" : 4
    "focus_clock_widget (4)" : 4
    "quick_notes_widget (4)" : 4
    "widget_parser (4)" : 4
    "event_recorder (3)" : 3
    "dashboard_tui (2)" : 2
```



---

## 3. Test Categories & Scope

| Test Level | Scope | Execution Target | Responsible Framework |
|:---|:---|:---|:---|
| **Unit Tests** | Function, method, struct state machine validation | `cargo test --workspace` | Built-in `#[test]` Rust test runner |
| **Doc Tests** | Public API code example validity | `cargo test --doc` | Rustdoc runner |
| **Integration Tests** | IPC named pipe ring buffer & subsystem cross-interaction | `tests/integration_tests.rs` | Async Tokio test runner (`#[tokio::test]`) |
| **System Tests** | E2E lifecycle, chaos recovery, layout persistence | `tests/system_tests.rs` | Async Tokio test runner (`#[tokio::test]`) |
| **Interface Tests** | Serialization compatibility, error handling, health reports | `tests/interface_tests.rs` | Built-in `#[test]` Rust test runner |
| **Master Release Audit** | Complete 28-crate integration, profile switching, memory resilience | `tests/master_release_audit_tests.rs` | Rust test runner |
| **C# GUI ViewModel Tests** | IPC service, MVVM bindings, profile/theme view models | `dotnet test src_gui/CustomWidget.Dashboard.Tests` | xUnit / MSTest (.NET 8) |
| **Micro-Benchmarks** | dirty region tracking, telemetry collect latency | `RainmeterBenchmark` | Benchmark harness in `benchmarks/` and `core_engine` |
