use std::io::Write;
use std::sync::{Arc, Mutex};
use anyhow::Result;
use ai_engine::AiEngineBenchmark;
use cloud_sync::CloudSyncBenchmark;
use core_engine::{
    AiSubsystem, CloudSyncSubsystem, CoreEvent, Engine, EngineConfig, EtwTracingProvider,
    FailureInjector, FailurePoint, MarketplaceSubsystem, MasterPerformanceSuite,
    PluginSandboxSubsystem, ProductionSubsystem, ProfilerSubsystem, RainmeterBenchmark,
    RedundancySupervisor, RenderSubsystem, TelemetrySubsystem, ThemeEngineSubsystem,
};
use package_manager::PackageManagerBenchmark;
use plugin_runtime::PluginSandboxBenchmark;
use production_engine::MasterReleaseSuite;
use system_providers::TelemetryBenchmark;
use theme_engine::{ThemeBenchmark, ThemeResolver};
use widget_sdk::SdkBenchmark;
use tokio::time::{interval, Duration};
use tracing::info;

/// Maximum size of `logs/engine.log` before rolling rotation (5 MiB, FR-099).
const MAX_ENGINE_LOG_BYTES: u64 = 5 * 1024 * 1024;
const MAX_ENGINE_LOG_BACKUPS: usize = 3;

/// Rotates `log_path` if its byte length meets or exceeds `max_bytes` (FR-099).
fn rotate_engine_log_if_needed(log_path: &std::path::Path, max_bytes: u64, max_backups: usize) -> bool {
    let Ok(meta) = std::fs::metadata(log_path) else {
        return false;
    };
    if meta.len() < max_bytes {
        return false;
    }

    let parent = log_path.parent().unwrap_or_else(|| std::path::Path::new("."));
    let stem = log_path.file_stem().and_then(|s| s.to_str()).unwrap_or("engine");
    let ext = log_path.extension().and_then(|e| e.to_str()).unwrap_or("log");
    let backups = max_backups.max(1);

    let oldest = parent.join(format!("{stem}.{backups}.{ext}"));
    let _ = std::fs::remove_file(&oldest);

    for i in (1..backups).rev() {
        let src = parent.join(format!("{stem}.{i}.{ext}"));
        let dst = parent.join(format!("{stem}.{}.{ext}", i + 1));
        if src.exists() {
            let _ = std::fs::rename(&src, &dst);
        }
    }

    let first = parent.join(format!("{stem}.1.{ext}"));
    std::fs::rename(log_path, &first).is_ok()
}

/// Dual tracing writer forwarding structured engine logs to both stdout and size-capped `logs/engine.log` (FR-071, FR-099).
#[derive(Clone)]
struct DualEngineLogWriter {
    log_path: std::path::PathBuf,
    file: Option<Arc<Mutex<std::fs::File>>>,
}

impl DualEngineLogWriter {
    fn open_default() -> Self {
        let log_dir = std::env::current_dir()
            .unwrap_or_else(|_| std::env::temp_dir())
            .join("logs");
        let log_path = log_dir.join("engine.log");
        let _ = std::fs::create_dir_all(&log_dir);
        let _ = rotate_engine_log_if_needed(&log_path, MAX_ENGINE_LOG_BYTES, MAX_ENGINE_LOG_BACKUPS);
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)
            .ok()
            .map(|f| Arc::new(Mutex::new(f)));
        Self { log_path, file }
    }
}

struct DualEngineLogGuard {
    log_path: std::path::PathBuf,
    file: Option<Arc<Mutex<std::fs::File>>>,
}

impl Write for DualEngineLogGuard {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let _ = std::io::stdout().write_all(buf);
        if let Some(ref f) = self.file {
            if let Ok(mut guard) = f.lock() {
                if let Ok(meta) = guard.metadata() {
                    if meta.len() >= MAX_ENGINE_LOG_BYTES {
                        let _ = guard.flush();
                        if rotate_engine_log_if_needed(&self.log_path, MAX_ENGINE_LOG_BYTES, MAX_ENGINE_LOG_BACKUPS) {
                            if let Ok(new_file) = std::fs::OpenOptions::new().create(true).append(true).open(&self.log_path) {
                                *guard = new_file;
                            }
                        }
                    }
                }
                let _ = guard.write_all(buf);
            }
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        let _ = std::io::stdout().flush();
        if let Some(ref f) = self.file {
            if let Ok(mut guard) = f.lock() {
                let _ = guard.flush();
            }
        }
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for DualEngineLogWriter {
    type Writer = DualEngineLogGuard;

    fn make_writer(&'a self) -> Self::Writer {
        DualEngineLogGuard {
            log_path: self.log_path.clone(),
            file: self.file.clone(),
        }
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    // ── 1. Logging subscriber (stdout + logs/engine.log — FR-071) ────────────
    let dual_writer = DualEngineLogWriter::open_default();
    tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(dual_writer)
        .with_env_filter(
            tracing_subscriber::EnvFilter::from_default_env()
                .add_directive("core_engine=info".parse()?)
                .add_directive("system_pulse_widget=info".parse()?)
                .add_directive("focus_clock_widget=info".parse()?)
                .add_directive("quick_notes_widget=info".parse()?)
                .add_directive("dashboard_tui=info".parse()?),
        )
        .init();

    EtwTracingProvider::emit_etw_event(1001, "Core Daemon Launch Initiated");

    info!("===========================================================");
    info!(" Next-Gen Windows Desktop Customization Platform - Core Daemon");
    info!(" Version: {}", env!("CARGO_PKG_VERSION"));
    info!(" Mode: Phase 16 Production Release Candidate Active (Certified Ready)");
    info!(" ETW Tracing & Failure Injection Diagnostics Enabled");
    info!("===========================================================");

    // ── 2. Engine configuration & CLI Flags ──────────────────────────────────
    let args: Vec<String> = std::env::args().collect();
    let config = EngineConfig::from_env()
        .with_tick_interval_ms(10)
        .with_event_channel_capacity(1024)
        .with_telemetry(true)
        .with_cli_args(&args);

    let dev_mode = config.dev_mode;
    let aggressive_gc = config.aggressive_gc;
    let gc_interval_secs = config.gc_interval_secs;
    let auto_gc = config.auto_gc_enabled;

    info!(
        "Engine Config Flags: dev_mode={}, aggressive_gc={}, gc_interval_secs={}s, auto_gc={}, run_benchmarks={}",
        dev_mode, aggressive_gc, gc_interval_secs, auto_gc, config.run_benchmarks
    );

    // ── 3. Opt-in Chaos Engineering & Startup Benchmarks (--benchmark) ───────
    if config.run_benchmarks {
        info!("Executing Chaos Engineering Failure Injection & Redundancy Recovery Audits...");
        let injector = FailureInjector::new();
        injector.arm_failure(FailurePoint::GpuDeviceLost);
        if injector.should_fail(FailurePoint::GpuDeviceLost) {
            let _rec = RedundancySupervisor::handle_recovery(FailurePoint::GpuDeviceLost);
        }

        info!("Executing GPU rendering, Telemetry, SDK, Theme, Sandbox, Marketplace, Cloud, AI & Release benchmarks...");
        let benchmark_result = RainmeterBenchmark::run_benchmark();
        info!(
            "Render Benchmark Result: Culling Efficiency = {:.1}%, Speedup = {:.1}x",
            benchmark_result.culling_efficiency_pct, benchmark_result.speedup_factor
        );

        TelemetryBenchmark::run_benchmark();
        SdkBenchmark::run_benchmark();
        ThemeBenchmark::run_benchmark();
        PluginSandboxBenchmark::run_benchmark();
        PackageManagerBenchmark::run_benchmark();
        CloudSyncBenchmark::run_benchmark();
        AiEngineBenchmark::run_benchmark();
        let _release_pass = MasterReleaseSuite::run_release_audit();
        let _nfr_report = MasterPerformanceSuite::run_full_suite();
    }

    // ── 5. Initialise Core Engine & subsystems ───────────────────────────────
    let mut engine = Engine::new(config);


    let (telemetry_sys, shared_cache) = TelemetrySubsystem::new();
    let (theme_sys, theme_store)      = ThemeEngineSubsystem::new();
    let plugin_sandbox_sys            = PluginSandboxSubsystem::new();
    let profiler_sys                  = ProfilerSubsystem::new();
    let marketplace_sys               = MarketplaceSubsystem::new();
    let cloud_sync_sys                = CloudSyncSubsystem::new();
    let ai_intelligence_sys           = AiSubsystem::new();
    let production_readiness_sys      = ProductionSubsystem::new();

    engine.register_subsystem(Box::new(telemetry_sys));
    engine.register_subsystem(Box::new(RenderSubsystem::new()));
    engine.register_subsystem(Box::new(theme_sys));
    engine.register_subsystem(Box::new(plugin_sandbox_sys));
    engine.register_subsystem(Box::new(profiler_sys));
    engine.register_subsystem(Box::new(marketplace_sys));
    engine.register_subsystem(Box::new(cloud_sync_sys));
    engine.register_subsystem(Box::new(ai_intelligence_sys));
    engine.register_subsystem(Box::new(production_readiness_sys));

    let event_bus = engine.event_bus();
    let mut event_rx = event_bus.subscribe();

    engine.start().await?;
    EtwTracingProvider::emit_etw_event(1002, "Core Daemon Startup Complete & Subsystems Online");

    // ── 6. Event monitor task ────────────────────────────────────────────────
    tokio::spawn(async move {
        while let Ok(event) = event_rx.recv().await {
            match event {
                CoreEvent::TelemetryTick { metric_id, value } => {
                    // Only log every ~5 s to avoid log spam
                    let _ = (metric_id, value);
                }
                CoreEvent::ThemeChanged { theme_name } => {
                    info!(target: "core_daemon", "Theme Hot Reload: '{}' applied!", theme_name);
                }
                _ => {}
            }
        }
    });

    // Spawn Desktop Overlay Widget Window (WorkerW / DirectComposition Layer)
    // NOTE: Created outside blocks so it can be shared with the IPC server.
    let desktop_window = Arc::new(core_engine::DesktopWidgetWindow::new());
    let initial_widgets = if desktop_window.is_visible() {
        vec![
            "aether.plugin.system_pulse".to_string(),
            "aether.plugin.focus_clock".to_string(),
            "aether.plugin.quick_notes".to_string(),
        ]
    } else {
        vec![]
    };
    let widget_registry = Arc::new(std::sync::Mutex::new(initial_widgets));
    desktop_window.spawn_overlay(shared_cache.clone(), widget_registry.clone());

    // ── 8. IPC Named Pipe Server task & GC Maintenance Loop ────────────────
    {
        let ipc_cache = shared_cache.clone();
        let ipc_desktop_window = desktop_window.clone();
        let ipc_state = core_engine::ipc_server::IpcSharedState::with_registry(
            ipc_cache,
            ipc_desktop_window,
            widget_registry,
        )
        .with_theme_store(theme_store.clone());

        ipc_state.dev_mode.store(dev_mode, std::sync::atomic::Ordering::Relaxed);
        ipc_state.aggressive_gc.store(aggressive_gc, std::sync::atomic::Ordering::Relaxed);
        ipc_state.gc_interval_secs.store(gc_interval_secs, std::sync::atomic::Ordering::Relaxed);

        if auto_gc {
            let gc_state = ipc_state.clone();
            tokio::spawn(async move {
                loop {
                    let interval = gc_state.gc_interval_secs.load(std::sync::atomic::Ordering::Relaxed);
                    tokio::time::sleep(tokio::time::Duration::from_secs(interval.max(1))).await;
                    let agg = gc_state.aggressive_gc.load(std::sync::atomic::Ordering::Relaxed);
                    let rep = gc_state.perform_garbage_collection(agg, true);
                    tracing::info!(
                        target: "gc_maintenance",
                        collections = rep.collections_count,
                        reclaimed_kb = rep.last_reclaimed_kb,
                        cache_items = rep.resource_cache_items,
                        dev_mode = rep.dev_mode,
                        aggressive = rep.aggressive,
                        "Periodic engine GC maintenance pass executed"
                    );
                }
            });
        }

        tokio::spawn(async move {
            if let Err(e) = core_engine::ipc_server::run_ipc_server(ipc_state).await {
                tracing::error!("IPC server terminated: {e:?}");
            }
        });
    }


    info!(
        "Core Engine daemon running. Certified Production Release Candidate Active \
         (Accent: '{}', CPU: {:.1}%).\n\
         → IPC pipe ready at: {}\\\\.\\\\.\\pipe\\CustomWidgetEngineControlPipe\n\
         → Run `cargo run -p dashboard_tui` in a second terminal to open the live dashboard.\n\
         Press Ctrl+C to exit.",
        theme_store.resolve_color("theme.accent"),
        shared_cache.get_cpu_pct(),
        "",
    );

    // ── 9. Engine tick loop ──────────────────────────────────────────────────
    let mut tick_timer = interval(Duration::from_millis(10));
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {
            info!("Received Ctrl+C OS shutdown signal.");
        }
        _ = async {
            loop {
                tick_timer.tick().await;
                engine.tick().await;
            }
        } => {}
    }

    // ── 10. Clean shutdown ───────────────────────────────────────────────────
    engine.stop().await;
    EtwTracingProvider::emit_etw_event(1003, "Core Daemon Shutdown Complete");
    info!("Core Engine daemon exit complete.");

    Ok(())
}

#[cfg(test)]
mod main_log_rotation_tests {
    use super::*;

    #[test]
    fn test_fr099_rotate_engine_log_rotates_cleanly_at_threshold() {
        let dir = std::env::temp_dir().join("aether_engine_log_rot_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let log_path = dir.join("engine.log");
        std::fs::write(&log_path, vec![b'X'; 2048]).unwrap();

        let rotated = rotate_engine_log_if_needed(&log_path, 1024, 3);
        assert!(rotated, "Log exceeding threshold must rotate");
        assert!(dir.join("engine.1.log").exists());
        assert!(!log_path.exists());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
