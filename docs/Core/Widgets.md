# Aether Showcase & Built-in Widgets Reference

**Architectural Specification, Telemetry Bindings, and Rendering Profiles for the 3 Built-in Desktop Plugins**

---

## 1. Overview & Architectural Principles

All Aether widgets adhere to the platform's core architecture:
1. **"Collect Once, Publish Everywhere"**: Widgets never invoke low-level Win32 or hardware APIs directly. Instead, they read exclusively from the lock-free `SharedTelemetryCache`.
2. **6-Pillar Lifecycle**: Every widget implements `WidgetLifecycle` (`on_load`, `on_mount`, `on_update`, `on_unmount`, `on_unload`, `state`).
3. **Decoupled Batch Rendering**: Widgets do not touch Direct2D render targets directly; they emit `DrawCommand` batches into `BatchRenderCanvas`, which the core engine composites onto the DirectComposition desktop overlay window.
4. **WCAG 2.1 Contrast Guard**: Text rendering is automatically checked and adapted by `ContrastGuard` against dynamic backgrounds under neutral `theme.default` tokens (Dark / Light / System).
5. **Adaptive Frame Scheduling**: Each widget declares a target refresh interval, which is dynamically scaled by `AdaptiveRefreshScheduler` during low power, window occlusion, or full-screen gaming mode.

---

## 2. Active Plugin Catalog & Specifications

### 2.1 `system_pulse_widget` (System Pulse)
- **Path**: `crates/system_pulse_widget/`
- **Manifest**: `crates/system_pulse_widget/widget.toml` (`[metadata]`, `id = "aether.plugin.system_pulse"`)
- **Marketplace Slug**: `system-pulse` (Category: `Monitoring`)
- **Telemetry Bindings**:
  - `cache.get_snapshot()` (`cpu_usage_pct`, `gpu_usage_pct`, `memory_used_mb`, `memory_total_mb`)
  - `TelemetryAlertEvaluator` warning/critical alert evaluation
  - Reactive `Signal<f32>` & `RenderConfig` settings
- **Visual Presentation**:
  - Neutral dark/light adaptive surface card (`RectF`) with live CPU%, GPU%, RAM%, and alert badge indicators

### 2.2 `focus_clock_widget` (Focus Clock)
- **Path**: `crates/focus_clock_widget/`
- **Manifest**: `crates/focus_clock_widget/widget.toml` (`[metadata]`, `id = "aether.plugin.focus_clock"`)
- **Marketplace Slug**: `focus-clock` (Category: `Productivity`)
- **Capabilities**:
  - Real `SystemTime` UTC clock formatting (`HH:MM:SS UTC`)
  - `PomodoroPhase` focus/short-break/long-break state machine (`toggle_running`, `reset`, `advance_phase`)
  - Interactive pointer `HitTestTree` (`toggle` / `reset` controls)
- **Visual Presentation**:
  - Crisp digital clock readout with Pomodoro countdown pill and hit-tested interactive buttons

### 2.3 `quick_notes_widget` (Quick Notes)
- **Path**: `crates/quick_notes_widget/`
- **Manifest**: `crates/quick_notes_widget/widget.toml` (`[metadata]`, `id = "aether.plugin.quick_notes"`)
- **Marketplace Slug**: `quick-notes` (Category: `Utilities`)
- **Capabilities**:
  - Note CRUD (`add_note`, `remove_note`, `toggle_pin`) with pinned-first ordering
  - Atomic disk persistence via `FileSettingsStore`
- **Visual Presentation**:
  - Clean sticky-note list card displaying pinned badges and top active notes

---

## 3. Configuration & IPC Control

All widgets can be controlled dynamically via the Win32 Named Pipe IPC channel:
- **Query Registered Widgets**: `"ListWidgets"`
- **Update Display Options**: `{"UpdateWidgetDisplayOptions": {"widget_id": "...", "opacity": 0.85, "scale": 1.0, "locked": false, "enabled": true}}`
- **Quick Position/Config Swap**: `{"QuickSwapWidget": {"from_id": "...", "to_id": "...", "mode": "position"}}`
- **Dynamic Opacity Adjustment**: `{"SetWidgetOpacity": {"widget_id": "...", "opacity": 0.9}}`
- **Reset Configuration**: `{"ResetWidgetConfig": {"widget_id": "..."}}`
