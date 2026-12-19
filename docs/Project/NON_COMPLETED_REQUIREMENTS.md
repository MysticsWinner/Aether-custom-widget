# Aether — Non-Completed Functional Requirements (`FR-NC-001` – `FR-NC-014`)

**Document Role:** Canonical register for **non-completed / partial** functional requirements only.  
**Completed Requirements:** See [`FUNCTIONAL_REQUIREMENTS.md`](FUNCTIONAL_REQUIREMENTS.md) (`FR-001` – `FR-027`).  
**Last Updated:** 2026-12-19

> **Rule:** Every requirement listed here is **NOT yet production-complete**. When a requirement passes its acceptance criteria and real-API verification gate, move it out of this document into [`FUNCTIONAL_REQUIREMENTS.md`](FUNCTIONAL_REQUIREMENTS.md).

---

## Summary Matrix

| ID | Title | Priority | Status | Target Crate / Area |
|---|---|:---:|:---:|---|
| **FR-NC-001** | Real Neural ONNX Runtime (`ort`) Inference | P2 | Partial | `crates/ai_engine` |
| **FR-NC-002** | Real Local Whisper / Windows Speech-to-Text | P2 | Partial | `crates/ai_engine` |
| **FR-NC-003** | Full `wasmtime` JIT WebAssembly Runtime & Host Import SDK | P1 | Partial | `crates/plugin_runtime` |
| **FR-NC-004** | Real-Time WASAPI Loopback 1024-Point FFT Audio Spectrum | P1 | Partial | `crates/system_providers` |
| **FR-NC-005** | Live WinRT SMTC Now-Playing Media Session Tracking | P1 | Partial | `crates/system_providers` |
| **FR-NC-006** | Live Network Weather & Financial Quote Providers via Capability Broker | P1 | Partial | `crates/system_providers` |
| **FR-NC-007** | Signed MSIX/MSI Installer, Authenticode Code Signing & CycloneDX SBOM | P1 | Not Started | `crates/installer` / Release CI |
| **FR-NC-008** | WinUI 3 Dashboard WCAG 2.1 AA Accessibility (`AutomationProperties`) | P1 | Not Started | `src_gui/CustomWidget.Dashboard` |
| **FR-NC-009** | WinUI 3 Dashboard Localization (`.resw` & Multi-Locale Support) | P2 | Not Started | `src_gui/CustomWidget.Dashboard` |
| **FR-NC-010** | Interactive In-Dashboard Widget Authoring Studio | P2 | Not Started | `src_gui/CustomWidget.Dashboard` + `dev_tools` |
| **FR-NC-011** | Signed Full-Desktop Layout Export/Import Bundle & Onboarding Wizard | P2 | Not Started | `config_manager` + WinUI 3 GUI |
| **FR-NC-012** | Reproducible Benchmark Harness, 24h Soak Test, Fuzzing & Coverage Gate | P1 | Not Started | `benchmarks/` + `.github/workflows/` |
| **FR-NC-013** | Native C++ `win32_hooks` Build Integration (`build.rs`) or Deprecation | P2 | Not Started | `native/win32_hooks` |
| **FR-NC-014** | Cross-Platform Linux & macOS Port Support | P3 | Not Started | Platform Abstraction Layer |

---

## Detailed Non-Completed Requirements

### FR-NC-001 — Real Neural ONNX Runtime (`ort`) Inference
- **Status:** Partial (heuristic `IntentClassifier` trait implemented; no neural model runtime)
- **Priority:** P2 · **Target:** `crates/ai_engine/src/onnx_runtime.rs`
- **Current Gap:** Softmax and intent scoring use hand-written heuristics without loading an actual `.onnx` model via `ort`.
- **Acceptance Criteria:** Add optional Cargo feature flag (`onnx-ort`) loading a real quantized `.onnx` model for intent classification with graceful fallback to rule-based inference (and document honestly as rule-based when disabled).
- **Verification Gate:** Integration test loading a real small `.onnx` test fixture and verifying deterministic classification output.

### FR-NC-002 — Real Local Whisper / Windows Speech-to-Text
- **Status:** Partial (VAD / intent parsing exists; no acoustic STT engine)
- **Priority:** P2 · **Target:** `crates/ai_engine/src/voice.rs`, `crates/ai_engine/src/onnx_runtime.rs`
- **Current Gap:** Voice command pipeline parses text strings/RMS activity rather than running local Whisper or Windows Speech Recognition APIs.
- **Acceptance Criteria:** Integrate Windows Speech API or local `whisper-rs` behind a feature flag, routing all resulting transcripts through `AiSecurityGate` with mandatory human confirmation for mutations.
- **Verification Gate:** Automated transcription test on a short recorded `.wav` fixture verifying expected intent text.

### FR-NC-003 — Full `wasmtime` JIT WebAssembly Runtime & Host Import SDK
- **Status:** Partial (header/section parser & basic stack-machine interpreter exist; no `wasmtime`)
- **Priority:** P1 · **Target:** `crates/plugin_runtime/src/wasm.rs`
- **Current Gap:** `WasmPluginEngine` validates v1 bytecode headers and executes a minimal subset of opcodes, but does not execute arbitrary Rust-compiled `.wasm` widgets via `wasmtime`.
- **Acceptance Criteria:** Embed `wasmtime` with deterministic fuel metering, linear memory caps, and capability-gated host imports (`draw_rect`, `draw_text`, `get_metric`).
- **Verification Gate:** End-to-end test compiling a sample widget to `.wasm`, loading it, verifying fuel trap on infinite loop, and capturing emitted `DrawCommand`s.

### FR-NC-004 — Real-Time WASAPI Loopback 1024-Point FFT Audio Spectrum
- **Status:** Partial (real `IAudioMeterInformation` endpoint peak levels & decay implemented; no multi-band FFT)
- **Priority:** P1 · **Target:** `crates/system_providers/src/providers/wasapi_audio.rs`
- **Current Gap:** Endpoint peak metering (`GetPeakValue` / `GetChannelsPeakValues`) is now real and zero fabricated sine waves remain, but `fft_bins_16` currently reflects scaled broadband peak energy rather than true frequency bins.
- **Acceptance Criteria:** Capture PCM frames via WASAPI loopback (`AUDCLNT_STREAMFLAGS_LOOPBACK`), apply Hann windowing + 1024-point FFT (`rustfft`), and map output into 16 logarithmic frequency bins at ≤ 60 Hz.
- **Verification Gate:** Unit test feeding a known 440 Hz sine buffer into the FFT pipeline and confirming energy peaks in the expected mid-band bin.

### FR-NC-005 — Live WinRT SMTC Now-Playing Media Session Tracking
- **Status:** Partial (returns truthful `"Stopped"` default + accepts real injected metadata via `set_media_metadata`)
- **Priority:** P1 · **Target:** `crates/system_providers/src/providers/wasapi_audio.rs`
- **Current Gap:** Hardcoded fake tracks have been removed, but live polling of `GlobalSystemMediaTransportControlsSessionManager` is not yet wired.
- **Acceptance Criteria:** Query WinRT `GlobalSystemMediaTransportControlsSessionManager::RequestAsync()` for active media session title, artist, album, position, duration, and playback status; return empty/stopped state when no session exists.
- **Verification Gate:** Windows integration test validating non-panicking session query and correct empty-state reporting when idle.

### FR-NC-006 — Live Network Weather & Financial Quote Providers via Capability Broker
- **Status:** Partial (`CryptoFinancialProvider` returns truthful `is_live: false` / `0.0` until `update_price` is called)
- **Priority:** P1 · **Target:** `crates/system_providers/src/providers/crypto_financial.rs` (plus pluggable weather adapter)
- **Current Gap:** Fabricated static prices have been removed, but no live HTTP fetchers exist yet.
- **Acceptance Criteria:** Introduce a pluggable async market/weather provider trait backed by one keyless weather provider (e.g., Open-Meteo) and one quote endpoint, enforcing `NetworkPolicyFirewall` domain allowlists, rate limits, and local response caching.
- **Verification Gate:** Integration test verifying cache hits, firewall rejection of unapproved domains, and graceful offline handling (`is_live: false`).

### FR-NC-007 — Signed MSIX/MSI Installer, Authenticode Code Signing & CycloneDX SBOM
- **Status:** Not Started
- **Priority:** P1 · **Target:** `crates/installer/`, `.github/workflows/`
- **Current Gap:** `aether_installer` packages unsigned local executables into `%LOCALAPPDATA%\Aether\bin\` without MSIX/MSI packaging, Authenticode signatures, or SBOM generation.
- **Acceptance Criteria:** Add release workflow generating a signed MSIX or MSI installer, signing binaries, and attaching a CycloneDX SBOM JSON artifact per GitHub Release.
- **Verification Gate:** Clean Windows 11 install/upgrade/uninstall smoke test + signature and SBOM validation in CI.

### FR-NC-008 — WinUI 3 Dashboard WCAG 2.1 AA Accessibility
- **Status:** Not Started
- **Priority:** P1 · **Target:** `src_gui/CustomWidget.Dashboard/Pages/*.xaml`
- **Current Gap:** XAML pages lack comprehensive `AutomationProperties.Name` / keyboard-navigation annotations and automated Accessibility Insights verification.
- **Acceptance Criteria:** Annotate interactive controls across all 13 XAML pages with `AutomationProperties.Name`, verify full keyboard tab order and Windows High Contrast support.
- **Verification Gate:** Accessibility Insights for Windows scan reports 0 errors.

### FR-NC-009 — WinUI 3 Dashboard Localization (`.resw`)
- **Status:** Not Started
- **Priority:** P2 · **Target:** `src_gui/CustomWidget.Dashboard/Strings/`
- **Current Gap:** UI strings are currently embedded directly in XAML/C# without `.resw` resource files.
- **Acceptance Criteria:** Extract UI strings to `Strings/en-US/Resources.resw`, ship at least one additional locale, and ensure numbers/dates respect system culture.
- **Verification Gate:** Unit test verifying resource keys resolve cleanly across shipped locales.

### FR-NC-010 — Interactive In-Dashboard Widget Authoring Studio
- **Status:** Not Started
- **Priority:** P2 · **Target:** `src_gui/CustomWidget.Dashboard/`, `crates/dev_tools/`
- **Current Gap:** Users can lint/validate via CLI and IPC, but cannot edit `widget.toml` + Lua scripts live inside the WinUI 3 dashboard with inline diagnostics.
- **Acceptance Criteria:** Provide a dashboard page to scaffold, edit, validate (`ValidateWidgetManifest` / `LintWidgetDirectory`), save, and hot-reload widgets with inline error banners.
- **Verification Gate:** ViewModel tests verifying validation errors surface inline and valid saves trigger `HotReloadWidget`.

### FR-NC-011 — Signed Full-Desktop Layout Export/Import Bundle & Onboarding Wizard
- **Status:** Not Started
- **Priority:** P2 · **Target:** `crates/config_manager/`, `src_gui/CustomWidget.Dashboard/`
- **Current Gap:** Individual config snapshots exist, but there is no single signed portable export/import bundle or first-run onboarding wizard (start-with-Windows, default plugin toggle, telemetry opt-in).
- **Acceptance Criteria:** Support atomic signed `.aether-layout` bundle export/import and a first-run WinUI 3 wizard persisting all user choices.
- **Verification Gate:** Roundtrip clean-machine restore test + ViewModel onboarding persistence test.

### FR-NC-012 — Reproducible Benchmark Harness, 24h Soak Test, Fuzzing & Coverage Gate
- **Status:** Not Started
- **Priority:** P1 · **Target:** `benchmarks/`, `.github/workflows/ci.yml`
- **Current Gap:** Performance claims in docs lack an automated reproducible script, `cargo-fuzz` targets, `cargo-audit`/`cargo-deny` CI gates, `cargo llvm-cov` coverage gate, and 24-hour soak test.
- **Acceptance Criteria:** Add scripted benchmark runner (`GetProcessTimes` / ETW), CI `cargo clippy -- -D warnings`, `cargo audit`, `cargo deny`, `cargo-fuzz` harnesses for IPC JSON & `widget.toml`, and ≥ 70% coverage target on core crates.
- **Verification Gate:** CI pipeline green with published measured benchmark JSON and zero advisories.

### FR-NC-013 — Native C++ `win32_hooks` Build Integration or Formal Deprecation
- **Status:** Not Started
- **Priority:** P2 · **Target:** `native/win32_hooks/`
- **Current Gap:** `native/win32_hooks/` is not built or linked via `build.rs`, because WorkerW hooking is already implemented natively in Rust (`crates/core_engine/src/rendering/workerw.rs`).
- **Acceptance Criteria:** Either wire CMake/`cc` compilation and FFI linkage in a `build.rs`, or formally archive/remove `native/win32_hooks/` and update docs to reflect pure-Rust WorkerW management.
- **Verification Gate:** Clean build verifying zero orphaned native source directories.

### FR-NC-014 — Cross-Platform Linux & macOS Port Support
- **Status:** Not Started
- **Priority:** P3 · **Target:** `docs/Platform/Linux.md`, `docs/Platform/macOS.md`
- **Current Gap:** Core engine rendering, IPC Named Pipes, and Windows security primitives target Windows 11 exclusively.
- **Acceptance Criteria:** Abstract compositor, IPC transport, and telemetry traits behind platform modules to support Wayland/X11 (Linux) and Metal/AppKit (macOS) backends.
- **Verification Gate:** CI matrix building and passing core non-Windows unit tests on Linux and macOS runners.
