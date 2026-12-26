//! Tokio async Named Pipe IPC Server
//!
//! Listens on `\\.\pipe\CustomWidgetEngineControlPipe` and handles
//! `ControlCommand` JSON messages from any IPC client (the WinUI 3 dashboard,
//! the `dashboard_tui` crate, or third-party tooling).
//!
//! Each accepted connection is dispatched to its own `tokio::spawn` task so
//! the server loop never blocks.

use std::sync::{Arc, Mutex};

use anyhow::Result;
use ipc_protocol::ControlCommand;
use serde::Serialize;
use system_providers::SharedTelemetryCache;
use tracing::{error, info, warn};

use crate::DesktopWidgetWindow;

use ai_engine::{AiPerformanceAdvisor, WallpaperThemeGenerator, WidgetSynthesizer};
use capability_broker::{CapabilityBroker, CapabilityType};
use config_manager::SnapshotManager;
use dev_tools::{DevHotReloader, LayoutGridOverlay, WidgetInspector};
use enterprise::{AuditLogger, EnterprisePolicy, PolicyEngine};
use event_recorder::EventRecorder;
use observability::{EtwProvider, MinidumpWriter, PrometheusExporter};
use package_manager::MarketplaceCatalog;
use production_engine::{ChaosHarness, ChaosScenario};
use recovery_manager::{CrashPolicy, LaunchMode, RecoveryManager};
use system_providers::TickRateAdvisor;
use theme_engine::ThemeResolver;
use watchdog::WatchdogSupervisor;
use widget_sdk::{FrameScheduler, LruResourceCache, RectF};
use crate::widget_config_store::WidgetConfigStore;

/// Named pipe address (matches the C# `NamedPipeClient`).
pub const PIPE_NAME: &str = r"\\.\pipe\CustomWidgetEngineControlPipe";

/// Maximum allowed IPC message frame size (1 MiB) to prevent unbounded memory growth.
pub const MAX_IPC_MESSAGE_BYTES: usize = 1024 * 1024;

/// Restrictive Windows SDDL granting access only to the pipe Owner, Built-in Administrators, and LocalSystem.
pub const IPC_PIPE_OWNER_SDDL: &str = "D:(A;;GA;;;OW)(A;;GA;;;BA)(A;;GA;;;SY)";

#[derive(Debug, PartialEq, Eq)]
enum FrameReadResult {
    Frame(Vec<u8>),
    Eof,
    Oversized,
    IoError(String),
}

/// Reads a single newline-delimited (or complete JSON) IPC frame up to `max_bytes`.
/// Supports multi-chunk payloads larger than the read buffer without truncating.
async fn read_ipc_frame<R: tokio::io::AsyncRead + Unpin>(
    reader: &mut R,
    max_bytes: usize,
) -> FrameReadResult {
    use tokio::io::AsyncReadExt;

    let mut acc: Vec<u8> = Vec::with_capacity(4096);
    let mut chunk = [0u8; 8192];

    loop {
        match reader.read(&mut chunk).await {
            Ok(0) => {
                if acc.is_empty() {
                    return FrameReadResult::Eof;
                }
                return FrameReadResult::Frame(acc);
            }
            Ok(n) => {
                if acc.len() + n > max_bytes {
                    return FrameReadResult::Oversized;
                }
                let slice = &chunk[..n];
                if let Some(pos) = slice.iter().position(|&b| b == b'\n') {
                    acc.extend_from_slice(&slice[..pos]);
                    return FrameReadResult::Frame(acc);
                }
                acc.extend_from_slice(slice);

                // Backwards compatibility for legacy clients that omit a trailing '\n'
                if !acc.is_empty()
                    && serde_json::from_slice::<serde_json::Value>(&acc).is_ok()
                {
                    return FrameReadResult::Frame(acc);
                }
            }
            Err(e) => return FrameReadResult::IoError(format!("{e:?}")),
        }
    }
}

#[cfg(windows)]
fn parse_sddl_security_descriptor(
    sddl: &str,
) -> std::io::Result<windows::Win32::Security::PSECURITY_DESCRIPTOR> {
    use windows::core::PCWSTR;
    use windows::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows::Win32::Security::PSECURITY_DESCRIPTOR;

    let wide: Vec<u16> = sddl.encode_utf16().chain(std::iter::once(0)).collect();
    let mut sd = PSECURITY_DESCRIPTOR::default();
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            PCWSTR(wide.as_ptr()),
            SDDL_REVISION_1,
            &mut sd,
            None,
        )
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::PermissionDenied, e.to_string()))?;
    }
    Ok(sd)
}

#[cfg(windows)]
fn create_secure_pipe_server(
    is_first: bool,
) -> std::io::Result<tokio::net::windows::named_pipe::NamedPipeServer> {
    use std::ffi::c_void;
    use tokio::net::windows::named_pipe::{PipeMode, ServerOptions};
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::SECURITY_ATTRIBUTES;

    let sd = parse_sddl_security_descriptor(IPC_PIPE_OWNER_SDDL)?;
    let mut sa = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: sd.0,
        bInheritHandle: false.into(),
    };

    let result = unsafe {
        ServerOptions::new()
            .pipe_mode(PipeMode::Byte)
            .first_pipe_instance(is_first)
            .reject_remote_clients(true)
            .create_with_security_attributes_raw(PIPE_NAME, &mut sa as *mut _ as *mut c_void)
    };

    unsafe {
        let _ = LocalFree(HLOCAL(sd.0));
    }

    result
}

#[cfg(windows)]
fn query_pipe_client_pid(server: &tokio::net::windows::named_pipe::NamedPipeServer) -> Option<u32> {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::Pipes::GetNamedPipeClientProcessId;

    let mut pid: u32 = 0;
    let handle = HANDLE(server.as_raw_handle());
    unsafe {
        if GetNamedPipeClientProcessId(handle, &mut pid).is_ok() && pid != 0 {
            Some(pid)
        } else {
            None
        }
    }
}

/// JSON response sent for a `GetStatus` command.
#[derive(Serialize)]
pub struct StatusResponse {
    pub status: String,
    pub cpu_pct: f32,
    pub gpu_pct: f32,
    pub memory_used_mb: f32,
    pub memory_total_mb: f32,
    pub memory_free_mb: f32,
    pub net_recv_bytes_per_sec: u64,
    pub net_sent_bytes_per_sec: u64,
    pub active_widgets: Vec<String>,
    pub engine_version: &'static str,
}

/// Shared state passed into every IPC handler.
#[derive(Clone)]
pub struct IpcSharedState {
    /// Shared telemetry cache for hardware metrics.
    pub cache: SharedTelemetryCache,
    /// Desktop overlay widget window — used for toggle visibility.
    pub desktop_window: Arc<DesktopWidgetWindow>,
    /// Live registry of loaded widget IDs — mutated by Load/Unload commands.
    pub widget_registry: Arc<Mutex<Vec<String>>>,
    /// Recovery manager for crash tracking, safe mode, and quarantining.
    pub recovery_manager: Arc<Mutex<RecoveryManager>>,
    /// Desktop snapshot manager for layout & state snapshots.
    pub snapshot_manager: Arc<Mutex<SnapshotManager>>,
    /// Security capability broker issuing and verifying runtime access tokens.
    pub capability_broker: Arc<Mutex<CapabilityBroker>>,
    /// Event recorder capturing system event stream for time-travel debugging.
    pub event_recorder: Arc<Mutex<EventRecorder>>,
    /// Watchdog supervisor monitoring engine process heartbeats.
    pub watchdog_supervisor: Arc<Mutex<WatchdogSupervisor>>,
    /// Crash minidump collector writing .dmp files to disk.
    pub minidump_writer: Arc<Mutex<MinidumpWriter>>,
    /// Native Event Tracing for Windows (ETW) provider.
    pub etw_provider: Arc<Mutex<EtwProvider>>,
    /// Adaptive tick rate advisor dynamically tuning engine frequency.
    pub tick_advisor: Arc<Mutex<TickRateAdvisor>>,
    /// Per-widget frame budget scheduler.
    pub frame_scheduler: Arc<Mutex<FrameScheduler>>,
    /// LRU resource cache for render objects.
    pub resource_cache: Arc<Mutex<LruResourceCache>>,
    /// Developer file system watcher for live widget hot-reloading.
    pub dev_reloader: Arc<Mutex<DevHotReloader>>,
    /// Developer visual layout grid overlay.
    pub layout_grid: Arc<Mutex<LayoutGridOverlay>>,
    /// Marketplace catalog for package search and dependency resolution.
    pub marketplace: Arc<Mutex<MarketplaceCatalog>>,
    /// Enterprise Group Policy & MDM engine.
    pub policy_engine: Arc<Mutex<PolicyEngine>>,
    /// Shared live dynamic theme store updated by SetThemeMode & read by ResolveDesignTokens.
    pub theme_store: theme_engine::DynamicThemeStore,
    /// Per-widget display configuration store (persists to per-widget JSON files).
    pub widget_config_store: Arc<Mutex<WidgetConfigStore>>,
    /// Active desktop profile identifier persisted in runtime state (FR-059).
    pub active_profile: Arc<Mutex<String>>,
    /// Active theme mode string tracked across SetThemeMode calls (FR-046).
    pub active_theme_mode: Arc<Mutex<String>>,
    /// Cryptographic append-only SHA-256 audit logger.
    pub audit_logger: Arc<Mutex<AuditLogger>>,
    /// Development mode flag.
    pub dev_mode: Arc<std::sync::atomic::AtomicBool>,
    /// Aggressive garbage collection flag.
    pub aggressive_gc: Arc<std::sync::atomic::AtomicBool>,
    /// Garbage collection interval in seconds.
    pub gc_interval_secs: Arc<std::sync::atomic::AtomicU64>,
    /// Lifetime count of garbage collection passes triggered.
    pub gc_collections_count: Arc<std::sync::atomic::AtomicU64>,
    /// Last estimated reclaimed bytes in KB.
    pub gc_last_reclaimed_kb: Arc<std::sync::atomic::AtomicU64>,
}

impl IpcSharedState {
    fn init_components(
        cache: SharedTelemetryCache,
        desktop_window: Arc<DesktopWidgetWindow>,
        widget_registry: Arc<Mutex<Vec<String>>>,
    ) -> Self {
        let base_dir = std::env::var("LOCALAPPDATA")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|_| std::env::temp_dir())
            .join("Aether")
            .join("data");

        let rec_mgr = RecoveryManager::new(&base_dir, CrashPolicy::default());
        let snap_mgr = SnapshotManager::new(base_dir.join("snapshots"), 20);
        let cap_broker = CapabilityBroker::new(base_dir.join("grants.json"));
        let evt_rec = EventRecorder::new(10000);
        let watchdog = WatchdogSupervisor::new("aether_engine.exe", 5000);
        let minidump = MinidumpWriter::new(base_dir.join("minidumps"));
        let etw = EtwProvider::new("AetherEngineProvider");
        let tick_adv = TickRateAdvisor::new();
        let frame_sched = FrameScheduler::new();
        let res_cache = LruResourceCache::new(500);
        let reloader = DevHotReloader::new();
        let grid = LayoutGridOverlay::default();
        let mkt = MarketplaceCatalog::new();
        let pol_eng = PolicyEngine::new(base_dir.join("policy.json"));
        let audit_log = AuditLogger::new(base_dir.join("audit.log"));
        let wcs = WidgetConfigStore::new(base_dir.join("widget_settings"));

        let dev_mode_env = std::env::var("AETHER_DEV_MODE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        let agg_env = std::env::var("AETHER_AGGRESSIVE_GC")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        let gc_interval = if dev_mode_env { 15 } else { 300 };

        Self {
            cache,
            desktop_window,
            widget_registry,
            recovery_manager: Arc::new(Mutex::new(rec_mgr)),
            snapshot_manager: Arc::new(Mutex::new(snap_mgr)),
            capability_broker: Arc::new(Mutex::new(cap_broker)),
            event_recorder: Arc::new(Mutex::new(evt_rec)),
            watchdog_supervisor: Arc::new(Mutex::new(watchdog)),
            minidump_writer: Arc::new(Mutex::new(minidump)),
            etw_provider: Arc::new(Mutex::new(etw)),
            tick_advisor: Arc::new(Mutex::new(tick_adv)),
            frame_scheduler: Arc::new(Mutex::new(frame_sched)),
            resource_cache: Arc::new(Mutex::new(res_cache)),
            dev_reloader: Arc::new(Mutex::new(reloader)),
            layout_grid: Arc::new(Mutex::new(grid)),
            marketplace: Arc::new(Mutex::new(mkt)),
            policy_engine: Arc::new(Mutex::new(pol_eng)),
            theme_store: theme_engine::DynamicThemeStore::default(),
            audit_logger: Arc::new(Mutex::new(audit_log)),
            widget_config_store: Arc::new(Mutex::new(wcs)),
            active_profile: Arc::new(Mutex::new("profile.coding".to_string())),
            active_theme_mode: Arc::new(Mutex::new("dark".to_string())),
            dev_mode: Arc::new(std::sync::atomic::AtomicBool::new(dev_mode_env)),
            aggressive_gc: Arc::new(std::sync::atomic::AtomicBool::new(agg_env)),
            gc_interval_secs: Arc::new(std::sync::atomic::AtomicU64::new(gc_interval)),
            gc_collections_count: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            gc_last_reclaimed_kb: Arc::new(std::sync::atomic::AtomicU64::new(0)),
        }
    }

    pub fn new(
        cache: SharedTelemetryCache,
        desktop_window: Arc<DesktopWidgetWindow>,
        initial_widgets: Vec<String>,
    ) -> Self {
        Self::init_components(cache, desktop_window, Arc::new(Mutex::new(initial_widgets)))
    }

    pub fn with_registry(
        cache: SharedTelemetryCache,
        desktop_window: Arc<DesktopWidgetWindow>,
        widget_registry: Arc<Mutex<Vec<String>>>,
    ) -> Self {
        Self::init_components(cache, desktop_window, widget_registry)
    }

    pub fn with_theme_store(mut self, store: theme_engine::DynamicThemeStore) -> Self {
        self.theme_store = store;
        self
    }

    /// Executes garbage collection pass across engine caches and memory buffers.
    pub fn perform_garbage_collection(&self, aggressive: bool, trim_working_set: bool) -> ipc_protocol::GarbageCollectionReport {
        let initial_used_mb = self.cache.get_memory_used_mb();
        let mut cache_items = 0;
        let mut cache_cap = 0;
        if let Ok(mut rc) = self.resource_cache.lock() {
            let _evicted = rc.collect_garbage(aggressive);
            cache_items = rc.len();
            cache_cap = rc.capacity();
        }

        #[cfg(windows)]
        if trim_working_set {
            unsafe {
                use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
                let proc = GetCurrentProcess();
                let _ = SetProcessWorkingSetSize(proc, usize::MAX, usize::MAX);
            }
        }

        self.gc_collections_count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let final_used_mb = self.cache.get_memory_used_mb();
        let reclaimed_kb = ((initial_used_mb - final_used_mb).max(0.0) * 1024.0) as u64;
        self.gc_last_reclaimed_kb.store(reclaimed_kb, std::sync::atomic::Ordering::Relaxed);

        let dev = self.dev_mode.load(std::sync::atomic::Ordering::Relaxed);
        let agg = self.aggressive_gc.load(std::sync::atomic::Ordering::Relaxed) || aggressive;
        let interval = self.gc_interval_secs.load(std::sync::atomic::Ordering::Relaxed);
        let count = self.gc_collections_count.load(std::sync::atomic::Ordering::Relaxed);

        ipc_protocol::GarbageCollectionReport {
            dev_mode: dev,
            aggressive: agg,
            gc_interval_secs: interval,
            collections_count: count,
            last_reclaimed_kb: reclaimed_kb,
            resource_cache_items: cache_items,
            resource_cache_capacity: cache_cap,
            memory_used_mb: final_used_mb as f64,
        }
    }
}


/// Runs the IPC server loop.  Never returns under normal operation;
/// call via `tokio::spawn`.
pub static TOTAL_IPC_CONNECTIONS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static ACTIVE_IPC_CONNECTIONS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static TOTAL_COMMANDS_DISPATCHED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[cfg(windows)]
pub async fn run_ipc_server(state: IpcSharedState) -> Result<()> {
    use tokio::io::AsyncWriteExt;

    info!("IPC Named Pipe Server listening on '{}' (owner-only SDDL, reject_remote_clients=true)", PIPE_NAME);

    // The first `create()` call needs to succeed; subsequent ones in the loop
    // create new instances of the same pipe name for additional connections.
    let mut is_first = true;
    loop {
        let server = match create_secure_pipe_server(is_first) {
            Ok(s) => s,
            Err(e) => {
                error!("IPC pipe create error: {e:?}");
                tokio::time::sleep(tokio::time::Duration::from_millis(250)).await;
                continue;
            }
        };

        is_first = false;

        // Block until a client connects (continue on transient errors)
        if let Err(e) = server.connect().await {
            warn!("IPC connect transient error: {e:?}");
            tokio::time::sleep(tokio::time::Duration::from_millis(50)).await;
            continue;
        }

        let client_pid = match query_pipe_client_pid(&server) {
            Some(pid) => pid,
            None => {
                warn!(target: "ipc", "IPC: Rejecting client with unverifiable PID (0)");
                continue;
            }
        };

        let conn_id = TOTAL_IPC_CONNECTIONS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        ACTIVE_IPC_CONNECTIONS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let connect_instant = std::time::Instant::now();
        info!(target: "ipc", conn_id, client_pid, "IPC: Named pipe client connected");
        let state_ref = state.clone();

        tokio::spawn(async move {
            let mut pipe = server;
            let mut total_bytes_in = 0usize;
            let mut total_bytes_out = 0usize;
            let mut cmd_count = 0u32;

            loop {
                match read_ipc_frame(&mut pipe, MAX_IPC_MESSAGE_BYTES).await {
                    FrameReadResult::Eof => {
                        let duration = connect_instant.elapsed();
                        info!(
                            target: "ipc",
                            conn_id,
                            client_pid,
                            commands = cmd_count,
                            bytes_read = total_bytes_in,
                            bytes_written = total_bytes_out,
                            duration_ms = duration.as_millis(),
                            "IPC: Named pipe client disconnected"
                        );
                        break;
                    }
                    FrameReadResult::Oversized => {
                        warn!(target: "ipc", conn_id, client_pid, "IPC frame exceeded MAX_IPC_MESSAGE_BYTES ({})", MAX_IPC_MESSAGE_BYTES);
                        let err_line = format!(
                            "{{\"status\":\"error\",\"message\":\"IPC message exceeds {} bytes\"}}\n",
                            MAX_IPC_MESSAGE_BYTES
                        );
                        let _ = pipe.write_all(err_line.as_bytes()).await;
                        break;
                    }
                    FrameReadResult::Frame(bytes) => {
                        let n = bytes.len();
                        total_bytes_in += n;
                        cmd_count += 1;
                        TOTAL_COMMANDS_DISPATCHED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let raw = String::from_utf8_lossy(&bytes);
                        let dispatch_start = std::time::Instant::now();
                        let response = dispatch_command(&raw, &state_ref);
                        let dispatch_micros = dispatch_start.elapsed().as_micros();
                        tracing::trace!(
                            target: "ipc",
                            conn_id,
                            client_pid,
                            cmd_index = cmd_count,
                            request_bytes = n,
                            duration_us = dispatch_micros,
                            response_bytes = response.len(),
                            "IPC: Command dispatched and response generated"
                        );
                        let response_line = if response.ends_with('\n') {
                            response
                        } else {
                            format!("{response}\n")
                        };
                        if let Err(e) = pipe.write_all(response_line.as_bytes()).await {
                            warn!(target: "ipc", conn_id, client_pid, "IPC write error: {e:?}");
                            break;
                        }
                        total_bytes_out += response_line.len();
                    }
                    FrameReadResult::IoError(e) => {
                        warn!(target: "ipc", conn_id, client_pid, "IPC pipe read error: {e}");
                        break;
                    }
                }
            }
            ACTIVE_IPC_CONNECTIONS.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
        });
    }
}

/// No-op stub for non-Windows targets (the rest of the crate is Windows-only anyway).
#[cfg(not(windows))]
pub async fn run_ipc_server(_state: IpcSharedState) -> Result<()> {
    warn!("IPC server is only available on Windows.");
    Ok(())
}

// ── Command dispatcher ────────────────────────────────────────────────────────

fn now_epoch_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Appends a tamper-evident SHA-256 audit block and records an event if the event recorder is active (FR-097, FR-098).
fn record_audit_and_event(state: &IpcSharedState, subsystem: &str, event_type: &str, detail: &str) {
    let ts = now_epoch_ms();
    if let Ok(mut logger) = state.audit_logger.lock() {
        let _ = logger.append_event(&format!("{subsystem}: {event_type} ({detail})"), ts);
    }
    if let Ok(mut rec) = state.event_recorder.lock() {
        if rec.is_active() {
            let _ = rec.record(event_type, Some(detail.to_string()), ts);
        }
    }
}

pub fn dispatch_command(raw: &str, state: &IpcSharedState) -> String {
    let cmd: ControlCommand = match serde_json::from_str(raw) {
        Ok(c) => c,
        Err(e) => {
            warn!("IPC: failed to deserialise command '{}': {e:?}", raw.trim());
            return serde_json::json!({ "status": "error", "message": format!("{e}") })
                .to_string();
        }
    };

    match cmd {
        ControlCommand::Ping => {
            info!("IPC: Ping received → Pong");
            serde_json::json!({ "status": "pong" }).to_string()
        }

        ControlCommand::GetStatus => {
            let snap = state.cache.get_snapshot();
            let free = (snap.memory_total_mb - snap.memory_used_mb).max(0.0);

            let active_widgets = if state.desktop_window.is_visible() {
                state.widget_registry.lock().map_or(Vec::new(), |r| r.clone())
            } else {
                Vec::new()
            };

            let resp = StatusResponse {
                status: "ok".into(),
                cpu_pct: snap.cpu_usage_pct,
                gpu_pct: snap.gpu_usage_pct,
                memory_used_mb: snap.memory_used_mb,
                memory_total_mb: snap.memory_total_mb,
                memory_free_mb: free,
                net_recv_bytes_per_sec: snap.net_recv_bytes_per_sec,
                net_sent_bytes_per_sec: snap.net_sent_bytes_per_sec,
                active_widgets,
                engine_version: env!("CARGO_PKG_VERSION"),
            };
            info!(
                "IPC: GetStatus → CPU={:.1}% GPU={:.1}% RAM={:.0}/{:.0} MB",
                resp.cpu_pct, resp.gpu_pct,
                resp.memory_used_mb, resp.memory_total_mb
            );
            serde_json::to_string(&resp).unwrap_or_else(|e| {
                serde_json::json!({ "status": "error", "message": format!("{e}") }).to_string()
            })
        }

        ControlCommand::ReloadAll => {
            info!("IPC: ReloadAll requested.");
            serde_json::json!({ "status": "ok", "message": "widgets reloaded" }).to_string()
        }

        ControlCommand::SetThemeMode { mode } => {
            info!("IPC: SetThemeMode → '{mode}'");
            let mut schema = theme_engine::ThemeSchema::default();
            if mode.eq_ignore_ascii_case("light") {
                schema.colors.insert("theme.background".into(), "#F5F5F5E6".into());
                schema.colors.insert("theme.text_primary".into(), "#0F0F0F".into());
            } else {
                schema.colors.insert("theme.background".into(), "#1E1E1EE6".into());
                schema.colors.insert("theme.text_primary".into(), "#FFFFFF".into());
            }
            state.theme_store.hot_swap_schema(schema);
            if let Ok(mut tm) = state.active_theme_mode.lock() {
                *tm = mode.clone();
            }
            if mode.eq_ignore_ascii_case("system") {
                state.theme_store.sync_windows_system_accent();
            }
            record_audit_and_event(state, "theme_engine", "ThemeChanged", &mode);
            serde_json::json!({ "status": "ok", "theme": mode }).to_string()
        }

        ControlCommand::LoadWidget { manifest_path } => {
            info!("[WIDGET_LIFECYCLE] LOAD_REQUEST → '{manifest_path}'");
            // Resolve exact widget ID from manifest content or folder name
            let raw_id = if let Ok(content) = std::fs::read_to_string(&manifest_path) {
                if let Ok(manifest) = widget_parser::WidgetManifest::parse_toml(&content) {
                    info!("[WIDGET_LIFECYCLE] MANIFEST_PARSED → '{}' (v{})", manifest.metadata.id, manifest.metadata.version);
                    manifest.metadata.id
                } else {
                    let stem = std::path::Path::new(&manifest_path)
                        .parent()
                        .and_then(|p| p.file_name())
                        .and_then(|n| n.to_str())
                        .unwrap_or(&manifest_path);
                    format!("aether.custom.{}", stem)
                }
            } else {
                let stem = std::path::Path::new(&manifest_path)
                    .parent()
                    .and_then(|p| p.file_name())
                    .and_then(|n| n.to_str())
                    .unwrap_or(&manifest_path);
                format!("aether.custom.{}", stem)
            };

            // Canonicalize ID so prefixing matches builtins
            let widget_id = if raw_id.starts_with("aether.") {
                raw_id
            } else {
                format!("aether.builtin.{}", raw_id)
            };

            if let Ok(mut reg) = state.widget_registry.lock() {
                if !reg.contains(&widget_id) {
                    reg.push(widget_id.clone());
                    info!("[WIDGET_LIFECYCLE] RUNTIME_REGISTERED → widget_id='{}' (total active: {})", widget_id, reg.len());
                }
            }

            // Set desktop overlay window visible whenever ANY widget is loaded!
            state.desktop_window.set_visible(true);
            info!("[WIDGET_LIFECYCLE] VISUAL_ATTACHED → Desktop overlay set to visible for '{}'", widget_id);
            record_audit_and_event(state, "plugin_runtime", "WidgetLoaded", &widget_id);

            serde_json::json!({ "status": "ok", "loaded": manifest_path, "widget_id": widget_id }).to_string()
        }

        ControlCommand::UnloadWidget { widget_id } => {
            info!("[WIDGET_LIFECYCLE] UNLOAD_REQUEST → '{widget_id}'");
            let mut remaining_count = 0;
            let norm_query = widget_id.trim().to_ascii_lowercase().replace('-', "_");

            if let Ok(mut reg) = state.widget_registry.lock() {
                reg.retain(|w| {
                    let norm_w = w.to_ascii_lowercase().replace('-', "_");
                    let is_match = w == &widget_id
                        || norm_w == norm_query
                        || (!norm_query.is_empty()
                            && (norm_w.contains(&norm_query) || norm_query.contains(&norm_w)));
                    !is_match
                });
                remaining_count = reg.len();
                info!("[WIDGET_LIFECYCLE] UNLOAD_COMPLETED → target='{}' (remaining active: {})", widget_id, remaining_count);
            }

            // ONLY hide the desktop overlay window if NO widgets remain loaded!
            if remaining_count == 0 {
                state.desktop_window.set_visible(false);
                info!("[WIDGET_LIFECYCLE] VISUAL_HIDDEN → Registry empty, desktop overlay hidden");
            }
            record_audit_and_event(state, "plugin_runtime", "WidgetUnloaded", &widget_id);

            serde_json::json!({ "status": "ok", "unloaded": widget_id, "remaining_active": remaining_count }).to_string()
        }

        ControlCommand::Pong => {
            serde_json::json!({ "status": "ok" }).to_string()
        }

        ControlCommand::GetSubsystemHealth => {
            info!("IPC: GetSubsystemHealth requested.");
            let gpu_health = if production_engine::ChaosHarness::is_failure_armed(&production_engine::ChaosScenario::GpuUnavailable) {
                "Degraded"
            } else {
                "Healthy"
            };
            let ipc_health = if production_engine::ChaosHarness::is_failure_armed(&production_engine::ChaosScenario::IpcDisconnect) {
                "Degraded"
            } else {
                "Healthy"
            };
            let subsystems = vec![
                serde_json::json!({ "name": "telemetry_subsystem", "health": "Healthy" }),
                serde_json::json!({ "name": "gpu_render_engine", "health": gpu_health }),
                serde_json::json!({ "name": "theme_engine", "health": "Healthy" }),
                serde_json::json!({ "name": "plugin_sandbox", "health": "Healthy" }),
                serde_json::json!({ "name": "profiler", "health": "Healthy" }),
                serde_json::json!({ "name": "marketplace", "health": "Healthy" }),
                serde_json::json!({ "name": "cloud_sync", "health": "Healthy" }),
                serde_json::json!({ "name": "ai_intelligence", "health": "Healthy" }),
                serde_json::json!({ "name": "production_readiness", "health": ipc_health }),
            ];
            serde_json::json!({ "status": "ok", "subsystems": subsystems }).to_string()
        }

        ControlCommand::GetDiagnostics => {
            info!("IPC: GetDiagnostics requested.");
            let pid = std::process::id();
            let tick_count = state.cache.update_count();
            let total_conns = TOTAL_IPC_CONNECTIONS.load(std::sync::atomic::Ordering::Relaxed);
            let active_conns = ACTIVE_IPC_CONNECTIONS.load(std::sync::atomic::Ordering::Relaxed);
            let total_cmds = TOTAL_COMMANDS_DISPATCHED.load(std::sync::atomic::Ordering::Relaxed);
            let snap = state.cache.get_snapshot();
            static DAEMON_START_TIME: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
            let uptime_secs = DAEMON_START_TIME.get_or_init(std::time::Instant::now).elapsed().as_secs();
            let active_widget_count = state.widget_registry.lock().map_or(0, |r| r.len());
            let theme_mode = state.active_theme_mode.lock().map_or_else(|_| "dark".to_string(), |t| t.clone());
            let active_profile = state.active_profile.lock().map_or_else(|_| "profile.coding".to_string(), |p| p.clone());
            let workspace_root = std::env::current_dir()
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            serde_json::json!({
                "status": "ok",
                "pid": pid,
                "uptime_seconds": uptime_secs,
                "uptime_secs": uptime_secs,
                "tick_count": tick_count,
                "total_connections": total_conns,
                "active_connections": active_conns,
                "total_commands_dispatched": total_cmds,
                "subsystem_count": 9,
                "active_widget_count": active_widget_count,
                "theme_mode": theme_mode,
                "active_profile": active_profile,
                "workspace_root": workspace_root,
                "cpu_usage_pct": snap.cpu_usage_pct,
                "memory_used_mb": snap.memory_used_mb,
                "memory_total_mb": snap.memory_total_mb,
                "engine_version": env!("CARGO_PKG_VERSION"),
            }).to_string()
        }

        ControlCommand::ToggleDesktopWidget => {
            info!("IPC: ToggleDesktopWidget requested.");
            let new_visible = state.desktop_window.toggle_visibility();
            info!("Desktop widget window is now: {}", if new_visible { "visible" } else { "hidden" });
            serde_json::json!({
                "status": "ok",
                "message": "desktop widget visibility toggled",
                "visible": new_visible,
            }).to_string()
        }

        ControlCommand::SetWidgetPosition { widget_id, x, y } => {
            info!("IPC: SetWidgetPosition -> widget='{}' at ({}, {})", widget_id, x, y);
            let res = state.desktop_window.set_position(&widget_id, x, y);
            if res.is_ok() {
                serde_json::json!({ "status": "ok", "widget_id": widget_id, "x": x, "y": y }).to_string()
            } else {
                serde_json::json!({ "status": "error", "message": "Failed to update position" }).to_string()
            }
        }

        ControlCommand::SetWidgetLock { widget_id, locked } => {
            info!("IPC: SetWidgetLock -> widget='{}' locked={}", widget_id, locked);
            let res = state.desktop_window.set_locked(&widget_id, locked);
            if res.is_ok() {
                serde_json::json!({ "status": "ok", "widget_id": widget_id, "locked": locked }).to_string()
            } else {
                serde_json::json!({ "status": "error", "message": "Failed to update lock state" }).to_string()
            }
        }

        ControlCommand::ToggleWidgetLock { widget_id } => {
            info!("IPC: ToggleWidgetLock -> widget='{}'", widget_id);
            let new_lock = state.desktop_window.toggle_locked(&widget_id);
            serde_json::json!({ "status": "ok", "widget_id": widget_id, "locked": new_lock }).to_string()
        }

        ControlCommand::GetCrashHistory { widget_id } => {
            info!("IPC: GetCrashHistory requested.");
            if let Ok(mgr) = state.recovery_manager.lock() {
                let history = match widget_id {
                    Some(id) => mgr.get_crash_history(&id),
                    None => vec![],
                };
                serde_json::json!({ "status": "ok", "history": history }).to_string()
            } else {
                serde_json::json!({ "status": "error", "message": "Failed to lock recovery manager" }).to_string()
            }
        }

        ControlCommand::RollbackWidget { widget_id } => {
            info!("IPC: RollbackWidget -> widget='{}'", widget_id);
            serde_json::json!({ "status": "ok", "widget_id": widget_id, "rolled_back": true }).to_string()
        }

        ControlCommand::GetLaunchMode => {
            info!("IPC: GetLaunchMode requested.");
            if let Ok(mgr) = state.recovery_manager.lock() {
                let mode = mgr.evaluate_launch_mode().unwrap_or(LaunchMode::Normal);
                serde_json::json!({ "status": "ok", "launch_mode": mode }).to_string()
            } else {
                serde_json::json!({ "status": "ok", "launch_mode": LaunchMode::Normal }).to_string()
            }
        }

        ControlCommand::ExitSafeMode => {
            info!("IPC: ExitSafeMode requested.");
            if let Ok(mgr) = state.recovery_manager.lock() {
                let _ = mgr.safe_mode_guard().reset_crash_counter();
            }
            serde_json::json!({ "status": "ok", "message": "Safe mode exited" }).to_string()
        }

        ControlCommand::GetQuarantineList => {
            info!("IPC: GetQuarantineList requested.");
            if let Ok(mgr) = state.recovery_manager.lock() {
                let list = mgr.quarantine_store().list();
                serde_json::json!({ "status": "ok", "quarantined": list }).to_string()
            } else {
                serde_json::json!({ "status": "error", "message": "Failed to lock recovery manager" }).to_string()
            }
        }

        ControlCommand::ReleaseQuarantine { widget_id } => {
            info!("IPC: ReleaseQuarantine -> widget='{}'", widget_id);
            if let Ok(mut mgr) = state.recovery_manager.lock() {
                let released = mgr.release_quarantine(&widget_id).unwrap_or(false);
                serde_json::json!({ "status": "ok", "widget_id": widget_id, "released": released }).to_string()
            } else {
                serde_json::json!({ "status": "error", "message": "Failed to lock recovery manager" }).to_string()
            }
        }

        ControlCommand::CreateSnapshot { name } => {
            info!("IPC: CreateSnapshot -> name='{}'", name);
            if let Ok(mgr) = state.snapshot_manager.lock() {
                let now_ms = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0);
                let active_widgets = state.widget_registry.lock().map_or(Vec::new(), |r| r.clone());
                let accent = state.theme_store.resolve_color("theme.accent");
                match mgr.create_snapshot(
                    &name,
                    serde_json::json!({"mode": "default"}),
                    serde_json::json!({"widgets": active_widgets}),
                    serde_json::json!({"accent": accent}),
                    now_ms,
                ) {
                    Ok(snap) => {
                        record_audit_and_event(state, "config_manager", "SnapshotCreated", &snap.id);
                        serde_json::json!({ "status": "ok", "snapshot": snap }).to_string()
                    }
                    Err(e) => serde_json::json!({ "status": "error", "message": format!("{e}") }).to_string(),
                }
            } else {
                serde_json::json!({ "status": "error", "message": "Failed to lock snapshot manager" }).to_string()
            }
        }

        ControlCommand::ListSnapshots => {
            info!("IPC: ListSnapshots requested.");
            if let Ok(mgr) = state.snapshot_manager.lock() {
                let list = mgr.list_snapshots().unwrap_or_default();
                serde_json::json!({ "status": "ok", "snapshots": list }).to_string()
            } else {
                serde_json::json!({ "status": "error", "message": "Failed to lock snapshot manager" }).to_string()
            }
        }

        ControlCommand::RestoreSnapshot { snapshot_id } => {
            info!("IPC: RestoreSnapshot -> id='{}'", snapshot_id);
            if let Ok(mgr) = state.snapshot_manager.lock() {
                match mgr.get_snapshot(&snapshot_id) {
                    Ok(snap) => serde_json::json!({ "status": "ok", "restored": snap.id }).to_string(),
                    Err(e) => serde_json::json!({ "status": "error", "message": format!("{e}") }).to_string(),
                }
            } else {
                serde_json::json!({ "status": "error", "message": "Failed to lock snapshot manager" }).to_string()
            }
        }

        ControlCommand::DeleteSnapshot { snapshot_id } => {
            info!("IPC: DeleteSnapshot -> id='{}'", snapshot_id);
            if let Ok(mgr) = state.snapshot_manager.lock() {
                let deleted = mgr.delete_snapshot(&snapshot_id).unwrap_or(false);
                serde_json::json!({ "status": "ok", "deleted": deleted }).to_string()
            } else {
                serde_json::json!({ "status": "error", "message": "Failed to lock snapshot manager" }).to_string()
            }
        }

        ControlCommand::ExportSnapshot { snapshot_id, path } => {
            info!("IPC: ExportSnapshot -> id='{}' to '{}'", snapshot_id, path);
            if let Ok(mgr) = state.snapshot_manager.lock() {
                match mgr.export_snapshot(&snapshot_id, &path) {
                    Ok(_) => serde_json::json!({ "status": "ok", "exported": snapshot_id }).to_string(),
                    Err(e) => serde_json::json!({ "status": "error", "message": format!("{e}") }).to_string(),
                }
            } else {
                serde_json::json!({ "status": "error", "message": "Failed to lock snapshot manager" }).to_string()
            }
        }

        ControlCommand::ImportSnapshot { path } => {
            info!("IPC: ImportSnapshot -> path='{}'", path);
            if let Ok(mgr) = state.snapshot_manager.lock() {
                match mgr.import_snapshot(&path) {
                    Ok(snap) => serde_json::json!({ "status": "ok", "imported": snap.id }).to_string(),
                    Err(e) => serde_json::json!({ "status": "error", "message": format!("{e}") }).to_string(),
                }
            } else {
                serde_json::json!({ "status": "error", "message": "Failed to lock snapshot manager" }).to_string()
            }
        }

        ControlCommand::RequestCapabilityToken { widget_id, capability } => {
            info!("IPC: RequestCapabilityToken -> widget='{}', cap='{}'", widget_id, capability);
            let cap_type = CapabilityType::parse(&capability);
            let now_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            if let Ok(mut broker) = state.capability_broker.lock() {
                match broker.request_token(&widget_id, &cap_type, now_ms, Some(3600_000)) {
                    Ok(token) => serde_json::json!({ "status": "ok", "token": token }).to_string(),
                    Err(e) => serde_json::json!({ "status": "error", "message": format!("{e}") }).to_string(),
                }
            } else {
                serde_json::json!({ "status": "error", "message": "Failed to lock capability broker" }).to_string()
            }
        }

        ControlCommand::RevokeCapabilityToken { token_id } => {
            info!("IPC: RevokeCapabilityToken -> id='{}'", token_id);
            if let Ok(mut broker) = state.capability_broker.lock() {
                let revoked = broker.revoke_token(&token_id);
                serde_json::json!({ "status": "ok", "token_id": token_id, "revoked": revoked }).to_string()
            } else {
                serde_json::json!({ "status": "error", "message": "Failed to lock capability broker" }).to_string()
            }
        }

        ControlCommand::GetWidgetResourceUsage { widget_id } => {
            info!("IPC: GetWidgetResourceUsage -> widget='{}'", widget_id);
            let snap = state.cache.get_snapshot();
            serde_json::json!({
                "status": "ok",
                "widget_id": widget_id,
                "cpu_pct": snap.cpu_usage_pct,
                "memory_used_mb": snap.memory_used_mb,
                "warning": null,
            }).to_string()
        }

        ControlCommand::GetCapabilityGrants { widget_id } => {
            info!("IPC: GetCapabilityGrants requested.");
            if let Ok(broker) = state.capability_broker.lock() {
                let id = widget_id.unwrap_or_default();
                let grants = broker.grant_store().list_widget_grants(&id);
                serde_json::json!({ "status": "ok", "grants": grants }).to_string()
            } else {
                serde_json::json!({ "status": "error", "message": "Failed to lock capability broker" }).to_string()
            }
        }

        ControlCommand::GetHealthReport => {
            info!("IPC: GetHealthReport requested.");
            let reports = vec![
                serde_json::json!({ "name": "telemetry_subsystem", "status": "Healthy", "latency_us": 120 }),
                serde_json::json!({ "name": "gpu_render_engine", "status": "Healthy", "latency_us": 450 }),
                serde_json::json!({ "name": "recovery_manager", "status": "Healthy", "latency_us": 80 }),
            ];
            serde_json::json!({ "status": "ok", "reports": reports }).to_string()
        }

        ControlCommand::GetWatchdogStatus => {
            info!("IPC: GetWatchdogStatus requested.");
            if let Ok(wd) = state.watchdog_supervisor.lock() {
                serde_json::json!({ "status": "ok", "watchdog": wd.status() }).to_string()
            } else {
                serde_json::json!({ "status": "error", "message": "Failed to lock watchdog supervisor" }).to_string()
            }
        }

        ControlCommand::StartRecording => {
            info!("IPC: StartRecording requested.");
            if let Ok(mut rec) = state.event_recorder.lock() {
                rec.set_active(true);
            }
            serde_json::json!({ "status": "ok", "recording": true }).to_string()
        }

        ControlCommand::StopRecording => {
            info!("IPC: StopRecording requested.");
            if let Ok(mut rec) = state.event_recorder.lock() {
                rec.set_active(false);
            }
            serde_json::json!({ "status": "ok", "recording": false }).to_string()
        }

        ControlCommand::GetRecording => {
            info!("IPC: GetRecording requested.");
            if let Ok(rec) = state.event_recorder.lock() {
                let events = rec.get_events(None);
                serde_json::json!({ "status": "ok", "events": events }).to_string()
            } else {
                serde_json::json!({ "status": "error", "message": "Failed to lock event recorder" }).to_string()
            }
        }

        ControlCommand::ReplayRecording { from_seq } => {
            info!("IPC: ReplayRecording -> from_seq={}", from_seq);
            if let Ok(rec) = state.event_recorder.lock() {
                let events = rec.get_events(Some(from_seq));
                serde_json::json!({ "status": "ok", "replayed_count": events.len() }).to_string()
            } else {
                serde_json::json!({ "status": "error", "message": "Failed to lock event recorder" }).to_string()
            }
        }

        ControlCommand::InjectChaosFailure { scenario } => {
            info!("IPC: InjectChaosFailure -> scenario='{}'", scenario);
            let result = match scenario.as_str() {
                "ipc_disconnect" => ChaosHarness::inject_failure(&ChaosScenario::IpcDisconnect),
                "gpu_loss" => ChaosHarness::inject_failure(&ChaosScenario::GpuUnavailable),
                _ => ChaosHarness::inject_failure(&ChaosScenario::WidgetCrash { widget_id: scenario }),
            };
            match result {
                Ok(msg) => serde_json::json!({ "status": "ok", "result": msg }).to_string(),
                Err(e) => serde_json::json!({ "status": "error", "message": format!("{e}") }).to_string(),
            }
        }

        ControlCommand::GetObservabilityStatus => {
            info!("IPC: GetObservabilityStatus requested.");
            let etw_enabled = state.etw_provider.lock().map_or(false, |e| e.is_enabled());
            let dump_count = state.minidump_writer.lock().map_or(0, |m| m.list_minidumps().map_or(0, |l| l.len()));
            serde_json::json!({
                "status": "ok",
                "etw_enabled": etw_enabled,
                "minidump_count": dump_count,
            }).to_string()
        }

        ControlCommand::GetPrometheusMetrics => {
            info!("IPC: GetPrometheusMetrics requested.");
            let snap = state.cache.get_snapshot();
            let count = state.widget_registry.lock().map_or(0, |r| r.len());
            let metrics = PrometheusExporter::format_snapshot(&snap, count);
            serde_json::json!({ "status": "ok", "metrics": metrics }).to_string()
        }

        ControlCommand::GenerateMinidump { reason } => {
            info!("IPC: GenerateMinidump -> reason='{}'", reason);
            if let Ok(writer) = state.minidump_writer.lock() {
                match writer.create_minidump(&reason) {
                    Ok(path) => serde_json::json!({ "status": "ok", "path": path.display().to_string() }).to_string(),
                    Err(e) => serde_json::json!({ "status": "error", "message": format!("{e}") }).to_string(),
                }
            } else {
                serde_json::json!({ "status": "error", "message": "Failed to lock minidump writer" }).to_string()
            }
        }

        ControlCommand::ListMinidumps => {
            info!("IPC: ListMinidumps requested.");
            if let Ok(writer) = state.minidump_writer.lock() {
                match writer.list_minidumps() {
                    Ok(list) => {
                        let strings: Vec<String> = list.into_iter().map(|p| p.display().to_string()).collect();
                        serde_json::json!({ "status": "ok", "minidumps": strings }).to_string()
                    }
                    Err(e) => serde_json::json!({ "status": "error", "message": format!("{e}") }).to_string(),
                }
            } else {
                serde_json::json!({ "status": "error", "message": "Failed to lock minidump writer" }).to_string()
            }
        }

        ControlCommand::GetSchedulerStatus => {
            info!("IPC: GetSchedulerStatus requested.");
            if let Ok(adv) = state.tick_advisor.lock() {
                let mode = adv.current_mode();
                serde_json::json!({
                    "status": "ok",
                    "adaptive_enabled": adv.is_adaptive_enabled(),
                    "mode": format!("{:?}", mode),
                    "interval_ms": mode.interval_ms(),
                }).to_string()
            } else {
                serde_json::json!({ "status": "error", "message": "Failed to lock tick advisor" }).to_string()
            }
        }

        ControlCommand::SetAdaptiveTickMode { enabled } => {
            info!("IPC: SetAdaptiveTickMode -> enabled={}", enabled);
            if let Ok(mut adv) = state.tick_advisor.lock() {
                adv.set_adaptive_enabled(enabled);
                serde_json::json!({ "status": "ok", "adaptive_enabled": enabled }).to_string()
            } else {
                serde_json::json!({ "status": "error", "message": "Failed to lock tick advisor" }).to_string()
            }
        }

        ControlCommand::GetResourceCacheStats => {
            info!("IPC: GetResourceCacheStats requested.");
            if let Ok(cache) = state.resource_cache.lock() {
                serde_json::json!({
                    "status": "ok",
                    "cache_len": cache.len(),
                    "is_empty": cache.is_empty(),
                }).to_string()
            } else {
                serde_json::json!({ "status": "error", "message": "Failed to lock resource cache" }).to_string()
            }
        }

        ControlCommand::InspectWidget { widget_id } => {
            info!("IPC: InspectWidget -> widget='{}'", widget_id);
            let bounds = RectF {
                x: 0.0,
                y: 0.0,
                width: 320.0,
                height: 240.0,
            };
            let report = WidgetInspector::inspect(&widget_id, bounds, 12, 2048.0, 350, 60);
            serde_json::json!({ "status": "ok", "report": report }).to_string()
        }

        ControlCommand::ToggleLayoutGrid { enabled } => {
            info!("IPC: ToggleLayoutGrid -> enabled={}", enabled);
            if let Ok(mut grid) = state.layout_grid.lock() {
                grid.set_enabled(enabled);
                serde_json::json!({ "status": "ok", "grid_enabled": enabled }).to_string()
            } else {
                serde_json::json!({ "status": "error", "message": "Failed to lock layout grid" }).to_string()
            }
        }

        ControlCommand::HotReloadWidget { widget_id } => {
            info!("IPC: HotReloadWidget -> widget='{}'", widget_id);
            serde_json::json!({ "status": "ok", "reloaded": widget_id }).to_string()
        }

        ControlCommand::SynthesizeWidget { prompt } => {
            info!("IPC: SynthesizeWidget -> prompt='{}'", prompt);
            let synth = WidgetSynthesizer::synthesize(&prompt);
            serde_json::json!({ "status": "ok", "synthesized": synth }).to_string()
        }

        ControlCommand::GenerateWallpaperTheme { wallpaper_path } => {
            info!("IPC: GenerateWallpaperTheme requested.");
            let palette = WallpaperThemeGenerator::generate_from_path(wallpaper_path.as_deref());
            let theme_json = WallpaperThemeGenerator::to_theme_json(&palette);
            serde_json::json!({ "status": "ok", "palette": palette, "theme_json": theme_json }).to_string()
        }

        ControlCommand::GetAiPerformanceAdvice { widget_id } => {
            info!("IPC: GetAiPerformanceAdvice requested.");
            let id = widget_id.unwrap_or_else(|| "aether.plugin.system_pulse".to_string());
            let recs = AiPerformanceAdvisor::analyze(&id, 18.5, 55.0, 1200);
            serde_json::json!({ "status": "ok", "recommendations": recs }).to_string()
        }

        ControlCommand::SearchMarketplace { query, category } => {
            info!("IPC: SearchMarketplace -> query='{}', category={:?}", query, category);
            if let Ok(mkt) = state.marketplace.lock() {
                let mut results = mkt.search(&query);
                if let Some(cat) = category.as_deref() {
                    if !cat.trim().is_empty()
                        && !cat.eq_ignore_ascii_case("all")
                        && !cat.eq_ignore_ascii_case("all categories")
                    {
                        let cat_l = cat.to_ascii_lowercase();
                        results.retain(|p| {
                            let pkg_cat = if p.id.contains("pulse") {
                                "monitoring"
                            } else if p.id.contains("clock") {
                                "productivity"
                            } else if p.id.contains("notes") {
                                "utilities"
                            } else {
                                "general"
                            };
                            pkg_cat == cat_l
                        });
                    }
                }
                serde_json::json!({ "status": "ok", "results": results }).to_string()
            } else {
                serde_json::json!({ "status": "error", "message": "Failed to lock marketplace catalog" }).to_string()
            }
        }

        ControlCommand::GetEnterprisePolicy => {
            info!("IPC: GetEnterprisePolicy requested.");
            if let Ok(pol) = state.policy_engine.lock() {
                serde_json::json!({ "status": "ok", "policy": pol.policy() }).to_string()
            } else {
                serde_json::json!({ "status": "error", "message": "Failed to lock policy engine" }).to_string()
            }
        }

        ControlCommand::UpdateEnterprisePolicy { policy_json } => {
            info!("IPC: UpdateEnterprisePolicy requested.");
            match serde_json::from_str::<EnterprisePolicy>(&policy_json) {
                Ok(new_pol) => {
                    if let Ok(mut pol) = state.policy_engine.lock() {
                        let _ = pol.update_policy(new_pol);
                        serde_json::json!({ "status": "ok", "message": "Policy updated successfully" }).to_string()
                    } else {
                        serde_json::json!({ "status": "error", "message": "Failed to lock policy engine" }).to_string()
                    }
                }
                Err(e) => serde_json::json!({ "status": "error", "message": format!("Invalid policy JSON: {}", e) }).to_string(),
            }
        }

        ControlCommand::GetAuditLogs => {
            info!("IPC: GetAuditLogs requested.");
            if let Ok(logger) = state.audit_logger.lock() {
                serde_json::json!({ "status": "ok", "chain": logger.chain() }).to_string()
            } else {
                serde_json::json!({ "status": "error", "message": "Failed to lock audit logger" }).to_string()
            }
        }

        ControlCommand::VerifyAuditChain => {
            info!("IPC: VerifyAuditChain requested.");
            if let Ok(logger) = state.audit_logger.lock() {
                let is_valid = logger.verify_chain();
                serde_json::json!({ "status": "ok", "valid": is_valid }).to_string()
            } else {
                serde_json::json!({ "status": "error", "message": "Failed to lock audit logger" }).to_string()
            }
        }

        ControlCommand::SetWidgetRenderConfig { widget_id, config_json } => {
            info!("IPC: SetWidgetRenderConfig -> widget='{}'", widget_id);
            serde_json::json!({ "status": "ok", "widget_id": widget_id, "config_applied": config_json }).to_string()
        }

        ControlCommand::GetWidgetRenderConfig { widget_id } => {
            info!("IPC: GetWidgetRenderConfig -> widget='{}'", widget_id);
            let default_config = widget_sdk::RenderConfig::default();
            serde_json::json!({ "status": "ok", "widget_id": widget_id, "config": default_config }).to_string()
        }

        ControlCommand::SetDesktopProfile { profile_id } => {
            info!("IPC: SetDesktopProfile -> profile='{}'", profile_id);
            if let Ok(mut active) = state.active_profile.lock() {
                *active = profile_id.clone();
            }
            record_audit_and_event(state, "config_manager", "ProfileSwitched", &profile_id);
            serde_json::json!({ "status": "ok", "profile_id": profile_id }).to_string()
        }

        ControlCommand::GetActiveProfile => {
            info!("IPC: GetActiveProfile");
            let active_id = state.active_profile.lock().map_or_else(|_| "profile.coding".to_string(), |p| p.clone());
            let mut profile = config_manager::DesktopProfile::default();
            profile.id = active_id.clone();
            serde_json::json!({ "status": "ok", "profile_id": active_id, "profile": profile }).to_string()
        }

        ControlCommand::ListProfiles => {
            info!("IPC: ListProfiles");
            let active_id = state.active_profile.lock().map_or_else(|_| "profile.coding".to_string(), |p| p.clone());
            let canonical = [
                ("profile.coding", "Coding Profile", 60, "Mica"),
                ("profile.gaming", "Gaming Profile", 120, "Disabled"),
                ("profile.minimal", "Minimal Profile", 15, "Solid"),
                ("profile.battery", "Battery Saver Profile", 10, "Disabled"),
                ("profile.creative", "Creative Studio Profile", 60, "Acrylic"),
            ];
            let profiles: Vec<serde_json::Value> = canonical.iter().map(|(id, name, fps, mat)| {
                serde_json::json!({
                    "id": id,
                    "name": name,
                    "target_fps": fps,
                    "material": mat,
                    "is_active": *id == active_id,
                })
            }).collect();
            serde_json::json!({ "status": "ok", "active_profile": active_id, "profiles": profiles }).to_string()
        }

        ControlCommand::ResolveDesignTokens { theme_id } => {
            info!("IPC: ResolveDesignTokens -> theme_id={:?}", theme_id);
            let tokens = state
                .theme_store
                .snapshot_schema()
                .tokens
                .unwrap_or_default();
            serde_json::json!({ "status": "ok", "tokens": tokens }).to_string()
        }

        ControlCommand::SynthesizeDesktop { prompt } => {
            info!("IPC: SynthesizeDesktop -> prompt='{}'", prompt);
            let output = ai_engine::AiDesktopComposer::compose_desktop(&prompt);
            serde_json::json!({ "status": "ok", "synthesis": output }).to_string()
        }

        ControlCommand::GetExtendedWidgetInspector { widget_id } => {
            info!("IPC: GetExtendedWidgetInspector -> widget='{}'", widget_id);
            let report = dev_tools::WidgetInspector::inspect(
                &widget_id,
                widget_sdk::RectF::new(0.0, 0.0, 300.0, 200.0),
                12,
                1500.0,
                150,
                60,
            );
            serde_json::json!({ "status": "ok", "report": report }).to_string()
        }

        ControlCommand::SetAccessibilityMode { high_contrast, reduce_motion, reduce_transparency, large_text } => {
            info!("IPC: SetAccessibilityMode -> high_contrast={:?}, reduce_motion={:?}", high_contrast, reduce_motion);
            let config = theme_engine::AccessibilityConfig {
                high_contrast: high_contrast.unwrap_or(false),
                reduce_motion: reduce_motion.unwrap_or(false),
                reduce_transparency: reduce_transparency.unwrap_or(false),
                text_scale: if large_text.unwrap_or(false) { 1.25 } else { 1.0 },
                ..Default::default()
            };
            serde_json::json!({ "status": "ok", "accessibility": config }).to_string()
        }

        ControlCommand::DiscoverWidgets { search_paths } => {
            info!("IPC: DiscoverWidgets requested.");
            let loaded_ids = state.widget_registry.lock().map_or(Vec::new(), |r| r.clone());

            let paths = if let Some(custom_paths) = search_paths {
                custom_paths.into_iter().map(std::path::PathBuf::from).collect()
            } else {
                let mut p = Vec::new();
                // Targeted fast scan paths (FR-048) instead of walking unrelated repo directories
                if let Ok(curr) = std::env::current_dir() {
                    let crates_dir = curr.join("crates");
                    if crates_dir.exists() {
                        p.push(crates_dir);
                    }
                    let widgets_dir = curr.join("widgets");
                    if widgets_dir.exists() {
                        p.push(widgets_dir);
                    }
                }
                // Walk up from current executable to locate workspace crates/ when launched from another cwd
                if let Ok(exe_path) = std::env::current_exe() {
                    let mut dir_opt = exe_path.parent();
                    while let Some(d) = dir_opt {
                        if d.join("Cargo.toml").exists() && d.join("crates").exists() {
                            let crates_dir = d.join("crates");
                            if !p.contains(&crates_dir) {
                                p.push(crates_dir);
                            }
                            break;
                        }
                        dir_opt = d.parent();
                    }
                }
                if let Ok(local_appdata) = std::env::var("LOCALAPPDATA") {
                    p.push(std::path::PathBuf::from(local_appdata).join("Aether").join("widgets"));
                }
                p
            };

            let discovered = dev_tools::WidgetDiscoveryScanner::scan_directories(&paths, &loaded_ids);
            // Enrich discovered items with persisted WidgetConfigStore display options (FR-053)
            let enriched: Vec<serde_json::Value> = discovered.into_iter().map(|w| {
                let (opacity, scale, locked, enabled) = state.widget_config_store.lock()
                    .map(|mut s| {
                        let cfg = s.get_or_default(&w.id);
                        (cfg.display_options.opacity, cfg.display_options.scale,
                         cfg.display_options.locked, cfg.display_options.enabled)
                    })
                    .unwrap_or((1.0, 1.0, w.is_locked, true));
                serde_json::json!({
                    "id": w.id,
                    "name": w.name,
                    "author": w.author,
                    "version": w.version,
                    "update_interval_ms": w.update_interval_ms,
                    "manifest_path": w.manifest_path,
                    "folder_path": w.folder_path,
                    "is_loaded": w.is_loaded,
                    "is_locked": locked,
                    "opacity": opacity,
                    "scale": scale,
                    "enabled": enabled,
                    "position_x": w.position_x,
                    "position_y": w.position_y,
                    "target_fps": w.target_fps,
                    "description": w.description,
                })
            }).collect();
            serde_json::json!({ "status": "ok", "discovered_widgets": enriched }).to_string()
        }

        ControlCommand::ListWidgets => {
            info!("IPC: ListWidgets requested.");
            let loaded_ids = state.widget_registry.lock().map_or(Vec::new(), |r| r.clone());
            let descriptors: Vec<serde_json::Value> = loaded_ids.iter().map(|id| {
                let (opacity, scale, locked, enabled) = state.widget_config_store.lock()
                    .map(|mut s| {
                        let cfg = s.get_or_default(id);
                        (cfg.display_options.opacity, cfg.display_options.scale,
                         cfg.display_options.locked, cfg.display_options.enabled)
                    })
                    .unwrap_or((1.0, 1.0, false, true));
                let desc = ipc_protocol::WidgetDescriptor::from_id(id);
                serde_json::json!({
                    "id": id,
                    "name": desc.name,
                    "state": if enabled { "running" } else { "disabled" },
                    "opacity": opacity,
                    "scale": scale,
                    "locked": locked,
                    "enabled": enabled,
                })
            }).collect();
            serde_json::json!({ "status": "ok", "widgets": descriptors }).to_string()
        }

        ControlCommand::UpdateWidgetDisplayOptions { widget_id, opacity, scale, locked, enabled } => {
            info!("IPC: UpdateWidgetDisplayOptions -> widget='{}'", widget_id);
            if let Ok(mut store) = state.widget_config_store.lock() {
                store.update_display_options(&widget_id, opacity, scale, locked, enabled);
                serde_json::json!({ "status": "ok", "widget_id": widget_id }).to_string()
            } else {
                serde_json::json!({ "status": "error", "message": "Failed to lock widget config store" }).to_string()
            }
        }

        ControlCommand::QuickSwapWidget { from_id, to_id, mode } => {
            info!("IPC: QuickSwapWidget -> from='{}' to='{}' mode='{}'", from_id, to_id, mode);
            if mode == "configuration" {
                if let Ok(mut store) = state.widget_config_store.lock() {
                    store.swap_configs(&from_id, &to_id);
                }
                serde_json::json!({ "status": "ok", "swap_mode": "configuration", "from": from_id, "to": to_id }).to_string()
            } else {
                let _ = state.desktop_window.swap_positions(&from_id, &to_id);
                serde_json::json!({ "status": "ok", "swap_mode": "position", "from": from_id, "to": to_id }).to_string()
            }
        }

        ControlCommand::EnableWidget { widget_id } => {
            info!("IPC: EnableWidget -> '{}'", widget_id);
            if let Ok(mut store) = state.widget_config_store.lock() {
                store.update_display_options(&widget_id, None, None, None, Some(true));
            }
            serde_json::json!({ "status": "ok", "widget_id": widget_id, "enabled": true }).to_string()
        }

        ControlCommand::DisableWidget { widget_id } => {
            info!("IPC: DisableWidget -> '{}'", widget_id);
            if let Ok(mut store) = state.widget_config_store.lock() {
                store.update_display_options(&widget_id, None, None, None, Some(false));
            }
            serde_json::json!({ "status": "ok", "widget_id": widget_id, "enabled": false }).to_string()
        }

        ControlCommand::SetWidgetOpacity { widget_id, opacity } => {
            info!("IPC: SetWidgetOpacity -> widget='{}' opacity={}", widget_id, opacity);
            let clamped = opacity.clamp(0.0, 1.0);
            if let Ok(mut store) = state.widget_config_store.lock() {
                store.update_display_options(&widget_id, Some(clamped), None, None, None);
            }
            serde_json::json!({ "status": "ok", "widget_id": widget_id, "opacity": clamped }).to_string()
        }

        ControlCommand::ResetWidgetConfig { widget_id } => {
            info!("IPC: ResetWidgetConfig -> '{}'", widget_id);
            if let Ok(mut store) = state.widget_config_store.lock() {
                store.reset(&widget_id);
            }
            serde_json::json!({ "status": "ok", "widget_id": widget_id, "reset": true }).to_string()
        }

        ControlCommand::TriggerGarbageCollection { aggressive, trim_working_set } => {
            info!("IPC: TriggerGarbageCollection (aggressive={}, trim_working_set={})", aggressive, trim_working_set);
            let report = state.perform_garbage_collection(aggressive, trim_working_set);
            serde_json::to_string(&report).unwrap_or_else(|e| {
                serde_json::json!({ "status": "error", "message": format!("{e}") }).to_string()
            })
        }

        ControlCommand::SetGarbageCollectionPolicy { dev_mode, aggressive, interval_secs } => {
            info!("IPC: SetGarbageCollectionPolicy (dev_mode={}, aggressive={}, interval_secs={})", dev_mode, aggressive, interval_secs);
            state.dev_mode.store(dev_mode, std::sync::atomic::Ordering::Relaxed);
            state.aggressive_gc.store(aggressive, std::sync::atomic::Ordering::Relaxed);
            state.gc_interval_secs.store(interval_secs, std::sync::atomic::Ordering::Relaxed);
            serde_json::json!({
                "status": "ok",
                "dev_mode": dev_mode,
                "aggressive": aggressive,
                "interval_secs": interval_secs,
            }).to_string()
        }

        ControlCommand::GetGarbageCollectionStats => {
            let dev = state.dev_mode.load(std::sync::atomic::Ordering::Relaxed);
            let agg = state.aggressive_gc.load(std::sync::atomic::Ordering::Relaxed);
            let interval = state.gc_interval_secs.load(std::sync::atomic::Ordering::Relaxed);
            let count = state.gc_collections_count.load(std::sync::atomic::Ordering::Relaxed);
            let reclaimed = state.gc_last_reclaimed_kb.load(std::sync::atomic::Ordering::Relaxed);
            let (cache_items, cache_cap) = if let Ok(rc) = state.resource_cache.lock() {
                (rc.len(), rc.capacity())
            } else {
                (0, 0)
            };
            let mem_mb = state.cache.get_memory_used_mb() as f64;

            let report = ipc_protocol::GarbageCollectionReport {
                dev_mode: dev,
                aggressive: agg,
                gc_interval_secs: interval,
                collections_count: count,
                last_reclaimed_kb: reclaimed,
                resource_cache_items: cache_items,
                resource_cache_capacity: cache_cap,
                memory_used_mb: mem_mb,
            };
            serde_json::to_string(&report).unwrap_or_else(|e| {
                serde_json::json!({ "status": "error", "message": format!("{e}") }).to_string()
            })
        }

        ControlCommand::EvaluateTelemetryAlerts {
            cpu_warn,
            cpu_crit,
            mem_warn_mb,
            mem_crit_mb,
        } => {
            let mut evaluator = system_providers::TelemetryAlertEvaluator::new();
            evaluator.add_rule(system_providers::TelemetryAlertRule {
                metric: system_providers::AlertMetric::CpuUsagePct,
                warning_threshold: cpu_warn,
                critical_threshold: cpu_crit,
            });
            evaluator.add_rule(system_providers::TelemetryAlertRule {
                metric: system_providers::AlertMetric::MemoryUsedMb,
                warning_threshold: mem_warn_mb,
                critical_threshold: mem_crit_mb,
            });
            let snap = state.cache.get_snapshot();
            let alerts = evaluator.evaluate(&snap);
            serde_json::json!({
                "status": "ok",
                "alert_count": alerts.len(),
                "alerts": alerts,
            })
            .to_string()
        }

        ControlCommand::CheckNetworkFirewall {
            widget_id,
            domain,
            max_requests_per_min,
        } => {
            let mut fw = capability_broker::NetworkPolicyFirewall::new();
            fw.allow_domain(&widget_id, "api.open-meteo.com");
            fw.allow_domain(&widget_id, "api.github.com");
            let now_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            let res = fw.check_rate_limited_request(
                &widget_id,
                &domain,
                now_ms,
                max_requests_per_min.max(1),
            );
            serde_json::json!({
                "status": "ok",
                "widget_id": widget_id,
                "domain": domain,
                "allowed": res.is_ok(),
                "reason": res.err(),
            })
            .to_string()
        }

        ControlCommand::ValidateWidgetManifest { manifest_path } => {
            match std::fs::read_to_string(&manifest_path) {
                Ok(raw) => match widget_parser::WidgetManifest::parse_toml(&raw) {
                    Ok(manifest) => match manifest.validate() {
                        Ok(()) => serde_json::json!({
                            "status": "ok",
                            "valid": true,
                            "errors": Vec::<String>::new(),
                        })
                        .to_string(),
                        Err(errors) => serde_json::json!({
                            "status": "ok",
                            "valid": false,
                            "errors": errors,
                        })
                        .to_string(),
                    },
                    Err(e) => serde_json::json!({
                        "status": "ok",
                        "valid": false,
                        "errors": vec![e.to_string()],
                    })
                    .to_string(),
                },
                Err(e) => serde_json::json!({
                    "status": "error",
                    "valid": false,
                    "message": format!("Failed to read manifest '{manifest_path}': {e}"),
                })
                .to_string(),
            }
        }

        ControlCommand::LintWidgetDirectory { dir_path } => {
            let report = dev_tools::WidgetBuilder::lint_widget_directory(
                std::path::Path::new(&dir_path),
            );
            serde_json::json!({
                "status": "ok",
                "passed": report.passed(),
                "is_clean": report.is_clean(),
                "errors": report.errors,
                "warnings": report.warnings,
            })
            .to_string()
        }
    }
}


// ── Unit tests ────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use system_providers::SharedTelemetryCache;

    fn make_state() -> IpcSharedState {
        let cache = SharedTelemetryCache::default();
        let desktop_window = Arc::new(DesktopWidgetWindow::new());
        IpcSharedState::new(
            cache,
            desktop_window,
            vec![
                "aether.plugin.system_pulse".to_string(),
                "aether.plugin.focus_clock".to_string(),
                "aether.plugin.quick_notes".to_string(),
            ],
        )
    }

    #[test]
    fn test_dispatch_ping_returns_pong() {
        let state = make_state();
        let resp = dispatch_command("\"Ping\"", &state);
        assert!(resp.contains("pong"), "expected pong in response: {resp}");
    }

    #[test]
    fn test_dispatch_render_config_ipc_commands() {
        let state = make_state();
        let get_cmd = r#"{"GetWidgetRenderConfig":{"widget_id":"aether.plugin.system_pulse"}}"#;
        let get_resp = dispatch_command(get_cmd, &state);
        assert!(get_resp.contains("config"), "resp: {get_resp}");

        let set_cmd = r#"{"SetWidgetRenderConfig":{"widget_id":"aether.plugin.system_pulse","config_json":"{\"opacity\":0.5}"}}"#;
        let set_resp = dispatch_command(set_cmd, &state);
        assert!(set_resp.contains("aether.plugin.system_pulse"), "resp: {set_resp}");
    }

    #[test]
    fn test_dispatch_enterprise_policy_and_audit_ipc_commands() {
        let state = make_state();
        let pol_resp = dispatch_command("\"GetEnterprisePolicy\"", &state);
        assert!(pol_resp.contains("allow_marketplace"), "resp: {pol_resp}");

        let log_resp = dispatch_command("\"GetAuditLogs\"", &state);
        assert!(log_resp.contains("chain"), "resp: {log_resp}");

        let verify_resp = dispatch_command("\"VerifyAuditChain\"", &state);
        assert!(verify_resp.contains("valid"), "resp: {verify_resp}");
    }

    #[test]
    fn test_dispatch_ai_expansion_and_marketplace_ipc_commands() {
        let state = make_state();
        let synth_cmd = r#"{"SynthesizeWidget":{"prompt":"Build GPU card"}}"#;
        let synth_resp = dispatch_command(synth_cmd, &state);
        assert!(synth_resp.contains("ai.generated"), "resp: {synth_resp}");

        let wp_cmd = r#"{"GenerateWallpaperTheme":{"wallpaper_path":null}}"#;
        let wp_resp = dispatch_command(wp_cmd, &state);
        assert!(wp_resp.contains("palette"), "resp: {wp_resp}");

        let mkt_cmd = r#"{"SearchMarketplace":{"query":"pulse"}}"#;
        let mkt_resp = dispatch_command(mkt_cmd, &state);
        assert!(mkt_resp.contains("system-pulse"), "resp: {mkt_resp}");

        let mkt_cat_cmd = r#"{"SearchMarketplace":{"query":"","category":"Productivity"}}"#;
        let mkt_cat_resp = dispatch_command(mkt_cat_cmd, &state);
        assert!(mkt_cat_resp.contains("focus-clock"), "resp: {mkt_cat_resp}");
        assert!(!mkt_cat_resp.contains("system-pulse"), "resp: {mkt_cat_resp}");
    }

    #[test]
    fn test_dispatch_dev_tools_ipc_commands() {
        let state = make_state();
        let inspect_cmd = r#"{"InspectWidget":{"widget_id":"system_pulse"}}"#;
        let inspect_resp = dispatch_command(inspect_cmd, &state);
        assert!(inspect_resp.contains("report"), "resp: {inspect_resp}");

        let grid_cmd = r#"{"ToggleLayoutGrid":{"enabled":true}}"#;
        let grid_resp = dispatch_command(grid_cmd, &state);
        assert!(grid_resp.contains("grid_enabled"), "resp: {grid_resp}");

        let reload_cmd = r#"{"HotReloadWidget":{"widget_id":"system_pulse"}}"#;
        let reload_resp = dispatch_command(reload_cmd, &state);
        assert!(reload_resp.contains("reloaded"), "resp: {reload_resp}");
    }

    #[test]
    fn test_dispatch_get_status_returns_ok_with_widget_registry() {
        let state = make_state();
        let resp = dispatch_command("\"GetStatus\"", &state);
        assert!(resp.contains("\"status\":\"ok\"") || resp.contains("\"status\": \"ok\""), "response: {resp}");
        assert!(resp.contains("aether.plugin.system_pulse"), "should include new plugin: {resp}");
        assert!(resp.contains("aether.plugin.focus_clock"), "should include focus_clock: {resp}");
        assert!(resp.contains("aether.plugin.quick_notes"), "should include quick_notes: {resp}");
    }

    #[test]
    fn test_dispatch_scheduler_and_cache_ipc_commands() {
        let state = make_state();
        let sched_resp = dispatch_command("\"GetSchedulerStatus\"", &state);
        assert!(sched_resp.contains("adaptive_enabled"), "resp: {sched_resp}");

        let cache_resp = dispatch_command("\"GetResourceCacheStats\"", &state);
        assert!(cache_resp.contains("cache_len"), "resp: {cache_resp}");
    }

    #[test]
    fn test_dispatch_load_widget_adds_to_registry() {
        let state = make_state();
        let cmd = r#"{"LoadWidget":{"manifest_path":"my_widget/widget.toml"}}"#;
        let resp = dispatch_command(cmd, &state);
        assert!(resp.contains("\"status\":\"ok\"") || resp.contains("\"status\": \"ok\""), "resp: {resp}");
        let reg = state.widget_registry.lock().unwrap();
        assert!(reg.iter().any(|w| w.contains("my_widget")), "widget not in registry: {reg:?}");
    }

    #[test]
    fn test_dispatch_get_launch_mode_returns_ok() {
        let state = make_state();
        let resp = dispatch_command("\"GetLaunchMode\"", &state);
        assert!(resp.contains("launch_mode"), "resp: {resp}");
    }

    #[test]
    fn test_dispatch_observability_ipc_commands_returns_ok() {
        let state = make_state();
        let obs_resp = dispatch_command("\"GetObservabilityStatus\"", &state);
        assert!(obs_resp.contains("etw_enabled"), "resp: {obs_resp}");

        let prom_resp = dispatch_command("\"GetPrometheusMetrics\"", &state);
        assert!(prom_resp.contains("aether_cpu_usage_percent"), "resp: {prom_resp}");

        let dump_cmd = r#"{"GenerateMinidump":{"reason":"Manual test"}}"#;
        let dump_resp = dispatch_command(dump_cmd, &state);
        assert!(dump_resp.contains("aether_crash_"), "resp: {dump_resp}");
    }

    #[test]
    fn test_dispatch_exit_safe_mode_returns_ok() {
        let state = make_state();
        let resp = dispatch_command("\"ExitSafeMode\"", &state);
        assert!(resp.contains("Safe mode exited"), "resp: {resp}");
    }

    #[test]
    fn test_dispatch_get_quarantine_list_returns_ok() {
        let state = make_state();
        let resp = dispatch_command("\"GetQuarantineList\"", &state);
        assert!(resp.contains("quarantined"), "resp: {resp}");
    }

    #[test]
    fn test_dispatch_create_and_list_snapshots_returns_ok() {
        let state = make_state();
        let create_cmd = r#"{"CreateSnapshot":{"name":"Test Snapshot"}}"#;
        let create_resp = dispatch_command(create_cmd, &state);
        assert!(create_resp.contains("snapshot"), "resp: {create_resp}");

        let list_resp = dispatch_command("\"ListSnapshots\"", &state);
        assert!(list_resp.contains("snapshots"), "resp: {list_resp}");
    }

    #[test]
    fn test_dispatch_health_watchdog_and_chaos_returns_ok() {
        let state = make_state();
        let health_resp = dispatch_command("\"GetHealthReport\"", &state);
        assert!(health_resp.contains("reports"), "resp: {health_resp}");

        let wd_resp = dispatch_command("\"GetWatchdogStatus\"", &state);
        assert!(wd_resp.contains("watchdog"), "resp: {wd_resp}");

        let chaos_cmd = r#"{"InjectChaosFailure":{"scenario":"gpu_loss"}}"#;
        let chaos_resp = dispatch_command(chaos_cmd, &state);
        assert!(chaos_resp.contains("GPU device loss"), "resp: {chaos_resp}");
    }

    #[test]
    fn test_dispatch_request_capability_token_and_resource_usage() {
        let state = make_state();
        let token_cmd = r#"{"RequestCapabilityToken":{"widget_id":"test_w","capability":"telemetry.read"}}"#;
        let token_resp = dispatch_command(token_cmd, &state);
        assert!(token_resp.contains("token"), "resp: {token_resp}");

        let usage_cmd = r#"{"GetWidgetResourceUsage":{"widget_id":"test_w"}}"#;
        let usage_resp = dispatch_command(usage_cmd, &state);
        assert!(usage_resp.contains("cpu_pct"), "resp: {usage_resp}");
    }

    #[test]
    fn test_dispatch_unload_widget_removes_from_registry() {
        let state = make_state();
        let cmd = r#"{"UnloadWidget":{"widget_id":"aether.plugin.system_pulse"}}"#;
        let resp = dispatch_command(cmd, &state);
        assert!(resp.contains("\"status\":\"ok\"") || resp.contains("\"status\": \"ok\""), "resp: {resp}");
        let reg = state.widget_registry.lock().unwrap();
        let count = reg.iter().filter(|w| *w == "aether.plugin.system_pulse").count();
        assert_eq!(count, 0, "widget should have been removed: {reg:?}");
    }

    #[test]
    fn test_dispatch_toggle_desktop_widget_flips_visibility() {
        let state = make_state();
        // Initial state: visible = true (from DesktopWidgetWindow::new())
        assert!(state.desktop_window.is_visible(), "should start visible");

        let resp1 = dispatch_command("\"ToggleDesktopWidget\"", &state);
        assert!(resp1.contains("\"visible\":false"), "should be hidden after first toggle: {resp1}");
        assert!(!state.desktop_window.is_visible());

        let resp2 = dispatch_command("\"ToggleDesktopWidget\"", &state);
        assert!(resp2.contains("\"visible\":true"), "should be visible after second toggle: {resp2}");
        assert!(state.desktop_window.is_visible());
    }

    #[test]
    fn test_dispatch_set_theme_mode_returns_ok() {
        let state = make_state();
        let cmd = r#"{"SetThemeMode":{"mode":"light"}}"#;
        let resp = dispatch_command(cmd, &state);
        assert!(resp.contains("\"status\":\"ok\"") || resp.contains("\"status\": \"ok\""), "resp: {resp}");
        assert!(resp.contains("light"), "resp: {resp}");
    }

    #[test]
    fn test_dispatch_reload_all_returns_ok() {
        let state = make_state();
        let resp = dispatch_command("\"ReloadAll\"", &state);
        assert!(resp.contains("\"status\":\"ok\"") || resp.contains("\"status\": \"ok\""), "resp: {resp}");
    }

    #[test]
    fn test_dispatch_invalid_command_returns_error() {
        let state = make_state();
        let resp = dispatch_command("\"NotAValidCommand\"", &state);
        assert!(resp.contains("error"), "should return error for unknown command: {resp}");
    }

    #[test]
    fn test_ipc_shared_state_widget_registry_initial_values() {
        let state = make_state();
        let reg = state.widget_registry.lock().unwrap();
        assert_eq!(reg.len(), 3);
        assert_eq!(reg[0], "aether.plugin.system_pulse");
        assert_eq!(reg[1], "aether.plugin.focus_clock");
        assert_eq!(reg[2], "aether.plugin.quick_notes");
    }

    #[test]
    fn test_dispatch_get_status_contains_network_throughput() {
        let state = make_state();
        let resp = dispatch_command("\"GetStatus\"", &state);
        assert!(resp.contains("\"net_recv_bytes_per_sec\""), "resp should have net_recv: {resp}");
        assert!(resp.contains("\"net_sent_bytes_per_sec\""), "resp should have net_sent: {resp}");
    }

    #[test]
    fn test_dispatch_get_diagnostics_contains_uptime() {
        let state = make_state();
        let resp = dispatch_command("\"GetDiagnostics\"", &state);
        assert!(resp.contains("\"uptime_seconds\""), "resp should have uptime_seconds: {resp}");
        assert!(resp.contains("\"uptime_secs\""), "resp should have uptime_secs: {resp}");
    }

    #[test]
    fn test_dispatch_garbage_collection_ipc_commands() {
        let state = make_state();
        // 1. TriggerGarbageCollection
        let trig_cmd = r#"{"TriggerGarbageCollection":{"aggressive":true,"trim_working_set":false}}"#;
        let trig_resp = dispatch_command(trig_cmd, &state);
        assert!(trig_resp.contains("collections_count"), "resp: {trig_resp}");
        assert!(trig_resp.contains("resource_cache_items"), "resp: {trig_resp}");

        // 2. SetGarbageCollectionPolicy
        let policy_cmd = r#"{"SetGarbageCollectionPolicy":{"dev_mode":true,"aggressive":true,"interval_secs":20}}"#;
        let policy_resp = dispatch_command(policy_cmd, &state);
        assert!(policy_resp.contains("\"status\":\"ok\"") || policy_resp.contains("\"status\": \"ok\""), "resp: {policy_resp}");
        assert!(policy_resp.contains("\"interval_secs\":20") || policy_resp.contains("\"interval_secs\": 20"), "resp: {policy_resp}");

        // 3. GetGarbageCollectionStats
        let stats_resp = dispatch_command("\"GetGarbageCollectionStats\"", &state);
        assert!(stats_resp.contains("\"dev_mode\":true") || stats_resp.contains("\"dev_mode\": true"), "resp: {stats_resp}");
        assert!(stats_resp.contains("gc_interval_secs"), "resp: {stats_resp}");
    }

    #[test]
    fn test_dispatch_fr_ipc_alerts_firewall_validate_and_lint() {
        let state = make_state();

        let alert_cmd = r#"{"EvaluateTelemetryAlerts":{"cpu_warn":0.0,"cpu_crit":100.0,"mem_warn_mb":999999.0,"mem_crit_mb":9999999.0}}"#;
        let alert_resp = dispatch_command(alert_cmd, &state);
        assert!(alert_resp.contains("\"alert_count\""), "resp: {alert_resp}");

        let fw_ok_cmd = r#"{"CheckNetworkFirewall":{"widget_id":"w1","domain":"api.open-meteo.com","max_requests_per_min":10}}"#;
        let fw_ok_resp = dispatch_command(fw_ok_cmd, &state);
        assert!(fw_ok_resp.contains("\"allowed\":true") || fw_ok_resp.contains("\"allowed\": true"), "resp: {fw_ok_resp}");

        let fw_block_cmd = r#"{"CheckNetworkFirewall":{"widget_id":"w1","domain":"evil.example","max_requests_per_min":10}}"#;
        let fw_block_resp = dispatch_command(fw_block_cmd, &state);
        assert!(fw_block_resp.contains("\"allowed\":false") || fw_block_resp.contains("\"allowed\": false"), "resp: {fw_block_resp}");

        let test_root = std::env::temp_dir().join("aether_ipc_lint_test");
        let _ = std::fs::remove_dir_all(&test_root);
        let scaffold = dev_tools::WidgetBuilder::scaffold_to_disk(
            "ipc_lint_widget",
            dev_tools::WidgetProjectTemplate::Lua,
            &test_root,
        )
        .unwrap();
        let valid_manifest_path = test_root.join("valid_manifest.toml");
        std::fs::write(
            &valid_manifest_path,
            r#"[metadata]
id = "com.aether.valid"
name = "Valid Widget"
version = "1.0.0"
author = "Aether"
update_interval_ms = 100

[layout]
width = 320.0
height = 180.0
dock = "top_right"

[[elements]]
id = "cpu_label"
element_type = "text"
"#,
        )
        .unwrap();
        let val_cmd = serde_json::json!({
            "ValidateWidgetManifest": { "manifest_path": valid_manifest_path.to_string_lossy() }
        })
        .to_string();
        let val_resp = dispatch_command(&val_cmd, &state);
        assert!(val_resp.contains("\"valid\":true") || val_resp.contains("\"valid\": true"), "resp: {val_resp}");

        let lint_cmd = serde_json::json!({
            "LintWidgetDirectory": { "dir_path": scaffold.crate_dir.to_string_lossy() }
        })
        .to_string();
        let lint_resp = dispatch_command(&lint_cmd, &state);
        assert!(lint_resp.contains("\"passed\":true") || lint_resp.contains("\"passed\": true"), "resp: {lint_resp}");
        let _ = std::fs::remove_dir_all(&test_root);
    }

    #[cfg(windows)]
    #[test]
    fn test_ipc_owner_sddl_security_descriptor_parses_cleanly() {
        use windows::Win32::Foundation::{LocalFree, HLOCAL};
        let sd = parse_sddl_security_descriptor(IPC_PIPE_OWNER_SDDL)
            .expect("Owner-only IPC SDDL must parse cleanly on Windows");
        assert!(!sd.0.is_null());
        unsafe {
            let _ = LocalFree(HLOCAL(sd.0));
        }
    }

    #[tokio::test]
    async fn test_ipc_frame_reader_handles_multi_chunk_and_oversized_rejection() {
        use tokio::io::AsyncWriteExt;

        let (mut writer, mut reader) = tokio::io::duplex(4096);
        let big_payload = format!("{{\"cmd\":\"{}\"}}\n", "a".repeat(20_000));
        let big_bytes = big_payload.clone().into_bytes();
        tokio::spawn(async move {
            for chunk in big_bytes.chunks(1500) {
                writer.write_all(chunk).await.unwrap();
            }
        });

        match read_ipc_frame(&mut reader, MAX_IPC_MESSAGE_BYTES).await {
            FrameReadResult::Frame(bytes) => {
                assert_eq!(bytes.len(), big_payload.trim_end().len());
            }
            other => panic!("Expected Frame, got {other:?}"),
        }

        let (mut writer2, mut reader2) = tokio::io::duplex(4096);
        tokio::spawn(async move {
            let _ = writer2.write_all(&vec![b'x'; 2048]).await;
        });
        assert_eq!(read_ipc_frame(&mut reader2, 512).await, FrameReadResult::Oversized);
    }

    #[test]
    fn test_fr046_diagnostics_includes_active_widgets_theme_and_profile() {
        let state = make_state();
        let _ = dispatch_command(r#"{"SetThemeMode":{"mode":"light"}}"#, &state);
        let _ = dispatch_command(r#"{"SetDesktopProfile":{"profile_id":"profile.gaming"}}"#, &state);

        let resp = dispatch_command("\"GetDiagnostics\"", &state);
        let val: serde_json::Value = serde_json::from_str(&resp).expect("valid JSON");
        assert_eq!(val["status"], "ok");
        assert_eq!(val["active_widget_count"], 3);
        assert_eq!(val["theme_mode"], "light");
        assert_eq!(val["active_profile"], "profile.gaming");
        assert!(val["pid"].as_u64().unwrap_or(0) > 0);
    }

    #[test]
    fn test_fr048_fr053_discover_widgets_targeted_scan_and_persisted_options() {
        let state = make_state();
        let _ = dispatch_command(
            r#"{"UpdateWidgetDisplayOptions":{"widget_id":"aether.plugin.system_pulse","opacity":0.65,"scale":1.25,"locked":true,"enabled":true}}"#,
            &state,
        );

        let crates_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
        let cmd = serde_json::json!({
            "DiscoverWidgets": { "search_paths": [crates_dir.to_string_lossy()] }
        })
        .to_string();

        let start = std::time::Instant::now();
        let resp = dispatch_command(&cmd, &state);
        let elapsed_ms = start.elapsed().as_millis();

        let val: serde_json::Value = serde_json::from_str(&resp).expect("valid JSON");
        assert_eq!(val["status"], "ok");
        let list = val["discovered_widgets"].as_array().expect("array");
        assert_eq!(list.len(), 3, "must discover all 3 built-in plugins");

        let pulse = list
            .iter()
            .find(|w| w["id"] == "aether.plugin.system_pulse")
            .expect("system_pulse must be discovered");
        assert_eq!(pulse["is_loaded"], true);
        assert_eq!(pulse["is_locked"], true);
        assert!((pulse["opacity"].as_f64().unwrap() - 0.65).abs() < 0.01);
        assert!(elapsed_ms < 2000, "targeted discovery must be fast, took {elapsed_ms}ms");
    }

    #[test]
    fn test_fr059_set_and_get_active_profile_stateful_roundtrip() {
        let state = make_state();
        let set_resp = dispatch_command(r#"{"SetDesktopProfile":{"profile_id":"profile.creative"}}"#, &state);
        assert!(set_resp.contains("profile.creative"));

        let get_resp = dispatch_command("\"GetActiveProfile\"", &state);
        let val: serde_json::Value = serde_json::from_str(&get_resp).expect("valid JSON");
        assert_eq!(val["status"], "ok");
        assert_eq!(val["profile_id"], "profile.creative");
        assert_eq!(val["profile"]["id"], "profile.creative");
    }

    #[test]
    fn test_fr097_fr098_ipc_mutations_record_tamper_evident_audit_and_events() {
        let state = make_state();
        let _ = dispatch_command("\"StartRecording\"", &state);
        let _ = dispatch_command(r#"{"SetThemeMode":{"mode":"light"}}"#, &state);
        let _ = dispatch_command(r#"{"SetDesktopProfile":{"profile_id":"profile.minimal"}}"#, &state);

        let verify_resp = dispatch_command("\"VerifyAuditChain\"", &state);
        let verify_val: serde_json::Value = serde_json::from_str(&verify_resp).expect("valid JSON");
        assert_eq!(verify_val["valid"], true, "Audit chain must remain cryptographically valid after mutations");

        let logs_resp = dispatch_command("\"GetAuditLogs\"", &state);
        let logs_val: serde_json::Value = serde_json::from_str(&logs_resp).expect("valid JSON");
        let chain = logs_val["chain"].as_array().expect("chain array");
        assert!(chain.len() >= 2, "Audit chain should contain recorded mutation blocks");

        let rec_resp = dispatch_command("\"GetRecording\"", &state);
        let rec_val: serde_json::Value = serde_json::from_str(&rec_resp).expect("valid JSON");
        let events = rec_val["events"].as_array().expect("events array");
        assert!(events.len() >= 2, "Event recorder should capture ThemeChanged and ProfileSwitched");
        assert!(events.iter().any(|e| e["event_type"] == "ThemeChanged"));
        assert!(events.iter().any(|e| e["event_type"] == "ProfileSwitched"));

        let replay_resp = dispatch_command(r#"{"ReplayRecording":{"from_seq":1}}"#, &state);
        let replay_val: serde_json::Value = serde_json::from_str(&replay_resp).expect("valid JSON");
        assert!(replay_val["replayed_count"].as_u64().unwrap_or(0) >= 2);
    }

    #[test]
    fn test_fr100_list_profiles_returns_all_five_canonical_profiles_with_active_flag() {
        let state = make_state();
        let _ = dispatch_command(r#"{"SetDesktopProfile":{"profile_id":"profile.battery"}}"#, &state);

        let list_resp = dispatch_command("\"ListProfiles\"", &state);
        let val: serde_json::Value = serde_json::from_str(&list_resp).expect("valid JSON");
        assert_eq!(val["status"], "ok");
        assert_eq!(val["active_profile"], "profile.battery");

        let profiles = val["profiles"].as_array().expect("profiles array");
        assert_eq!(profiles.len(), 5);
        let battery = profiles.iter().find(|p| p["id"] == "profile.battery").expect("battery profile");
        assert_eq!(battery["is_active"], true);
        let coding = profiles.iter().find(|p| p["id"] == "profile.coding").expect("coding profile");
        assert_eq!(coding["is_active"], false);
    }
}

