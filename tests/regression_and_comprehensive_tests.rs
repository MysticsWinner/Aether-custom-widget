//! Comprehensive Regression, Security/Adversarial, Boundary/Edge-Case,
//! Concurrency/Stress, and Resilience Test Suite for Aether.
//!
//! Covers regressions fixed in FR-021..FR-027, BUG-003/006, clean-slate 3-plugin
//! guarantees, adversarial input handling, concurrency safety, and recovery paths.

use ai_engine::{AiSecurityError, AiSecurityGate, UntrustedAiProposal};
use animation_engine::{CubicBezier, SpringPhysics};
use capability_broker::NetworkPolicyFirewall;
use config_manager::SnapshotManager;
use core_engine::ipc_server::{
    dispatch_command, IpcSharedState, IPC_PIPE_OWNER_SDDL, MAX_IPC_MESSAGE_BYTES,
};
use core_engine::DesktopWidgetWindow;
use enterprise::AuditLogger;
use event_recorder::EventRecorder;
use focus_clock_widget::{FocusClockWidget, PomodoroPhase};
use layout_engine::{ComputedBounds, GridSnapAligner};
use lua_runtime::EmbeddedLuaPluginHost;
use package_manager::{Ed25519Verifier, IpfsContentStore, MarketplaceCatalog, PackageManager, WidgetPackage};
use production_engine::{AutoUpdater, UpdateInfo};
use quick_notes_widget::QuickNotesWidget;
use recovery_manager::{CrashPolicy, RecoveryManager};
use std::sync::Arc;
use system_providers::{
    CpuTopologyProvider, CryptoFinancialProvider, SharedTelemetryCache, TelemetrySnapshot,
    WasapiAudioProvider,
};
use theme_engine::ThemeMetadata;
use widget_parser::WidgetManifest;

fn unique_temp_dir(label: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "aether_comp_{}_{}_{}",
        label,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn make_ipc_state() -> IpcSharedState {
    let cache = SharedTelemetryCache::new();
    let win = Arc::new(DesktopWidgetWindow::new());
    IpcSharedState::new(
        cache,
        win,
        vec![
            "aether.plugin.system_pulse".to_string(),
            "aether.plugin.focus_clock".to_string(),
            "aether.plugin.quick_notes".to_string(),
        ],
    )
}

// ── 1. Regression Tests ───────────────────────────────────────────────────────

#[test]
fn test_reg_01_lua_sandbox_escape_and_oom_blocked() {
    let host = EmbeddedLuaPluginHost::new().unwrap();
    let check_nil = r#"
        local banned = {"io", "os", "package", "debug", "dofile", "loadfile", "require", "collectgarbage"}
        for _, name in ipairs(banned) do
            assert(_G[name] == nil, name .. " must be nil in sandbox")
        end
        return "ok"
    "#;
    assert_eq!(host.eval_script(check_nil).unwrap(), "ok");
    assert!(host.execute_script("return os.getenv('PATH')").is_err());
    assert!(host.execute_script("return io.popen('whoami')").is_err());

    let loop_err = host
        .execute_with_instruction_limit("while true do end return 'never'", 250)
        .unwrap_err();
    assert!(loop_err.to_string().contains("instruction limit"));

    let _prev = host.set_memory_limit_bytes(256 * 1024).unwrap();
    let oom = "local t = {} for i = 1, 50000 do t[i] = string.rep('a', 128) end return 'fail'";
    assert!(host.eval_script(oom).is_err());
}

#[test]
fn test_reg_02_ipc_security_sddl_and_dispatch_regressions() {
    assert!(IPC_PIPE_OWNER_SDDL.contains("OW"));
    assert!(IPC_PIPE_OWNER_SDDL.contains("BA"));
    assert!(IPC_PIPE_OWNER_SDDL.contains("SY"));
    assert!(MAX_IPC_MESSAGE_BYTES >= 64 * 1024);

    let state = make_ipc_state();
    let status_raw = dispatch_command("\"GetStatus\"", &state);
    let status: serde_json::Value = serde_json::from_str(&status_raw).unwrap();
    assert!(status.get("net_recv_bytes_per_sec").is_some());
    assert!(status.get("net_sent_bytes_per_sec").is_some());

    let alert_raw = dispatch_command(
        r#"{"EvaluateTelemetryAlerts":{"cpu_warn":0.0,"cpu_crit":100.0,"mem_warn_mb":999999.0,"mem_crit_mb":9999999.0}}"#,
        &state,
    );
    assert!(serde_json::from_str::<serde_json::Value>(&alert_raw)
        .unwrap()
        .get("alert_count")
        .is_some());

    let fw_raw = dispatch_command(
        r#"{"CheckNetworkFirewall":{"widget_id":"w_reg","domain":"blocked.invalid","max_requests_per_min":5}}"#,
        &state,
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&fw_raw)
            .unwrap()
            .get("allowed")
            .and_then(|v| v.as_bool()),
        Some(false)
    );

    let bad_raw = dispatch_command("{not valid json", &state);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&bad_raw)
            .unwrap()
            .get("status")
            .and_then(|v| v.as_str()),
        Some("error")
    );
}

#[tokio::test]
async fn test_reg_03_auto_updater_async_safe_and_strict_sha256() {
    let updater = AutoUpdater::with_manifest_url("0.7.0", "http://127.0.0.1:9/manifest.json");
    assert_eq!(updater.check_for_updates_async().await, None);
    assert_eq!(updater.check_for_updates(), None);

    let dir = unique_temp_dir("reg03_sha");
    let pkg = dir.join("sample.bin");
    std::fs::write(&pkg, b"payload").unwrap();

    assert!(!AutoUpdater::verify_package_integrity(&pkg, ""));
    assert!(!AutoUpdater::verify_package_integrity(&pkg, "deadbeef"));
    assert!(!AutoUpdater::verify_package_integrity(
        &pkg,
        "0000000000000000000000000000000000000000000000000000000000000000"
    ));

    let bad_update = UpdateInfo {
        version: "0.8.0".to_string(),
        download_url: "http://127.0.0.1:9/aether.msix".to_string(),
        sha256_hash: "short".to_string(),
        release_notes: "test".to_string(),
    };
    assert!(updater.download_package_async(&bad_update).await.is_err());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_reg_04_truthful_telemetry_defaults_and_no_fabricated_media_or_crypto() {
    let snap = TelemetrySnapshot::default();
    assert_eq!(snap.cpu_usage_pct, 0.0);
    assert_eq!(snap.gpu_usage_pct, 0.0);
    assert_eq!(snap.memory_used_mb, 0.0);
    assert_eq!(snap.open_apps_count, 0);
    assert_eq!(snap.browser_tabs_count, 0);
    assert_eq!(snap.battery_charge_pct, 0.0);
    assert_eq!(snap.total_gpu_count, 0);

    let mut audio = WasapiAudioProvider::new();
    let _ = audio.sample_spectrum(true, 90.0);
    let media = audio.sample_media();
    assert_eq!(media.playback_status, "Stopped");
    assert!(!media.title.contains("Resonance"));

    let mut crypto = CryptoFinancialProvider::new();
    for asset in crypto.sample_all().unwrap() {
        assert!(!asset.is_live);
        assert_eq!(asset.price_usd, 0.0);
    }

    let mut topo = CpuTopologyProvider::new();
    let _ = topo.sample_topology(20.0).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(15));
    let second = topo.sample_topology(20.0).unwrap();
    for &core_pct in &second.per_core_usage_pct {
        assert!((0.0..=100.0).contains(&core_pct));
    }
}

#[test]
fn test_reg_05_zero_legacy_plugins_and_neutral_default_theme() {
    let crates_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("crates");
    for legacy in [
        "perf_monitor_widget",
        "weather_widget",
        "network_monitor_widget",
        "ai_assistant_widget",
        "audio_visualizer_widget",
        "hardware_pro_widget",
        "dock_launcher_widget",
        "weather_particles_widget",
        "crypto_stocks_widget",
    ] {
        assert!(
            !crates_dir.join(legacy).exists(),
            "Legacy crate '{legacy}' must not exist"
        );
    }

    let catalog = MarketplaceCatalog::new();
    let ids: Vec<String> = catalog.search("").into_iter().map(|p| p.id).collect();
    assert_eq!(ids.len(), 3);
    for slug in ["system-pulse", "focus-clock", "quick-notes"] {
        assert!(ids.contains(&slug.to_string()), "Missing slug '{slug}'");
    }

    assert_eq!(ThemeMetadata::default().id, "theme.default");
}

// ── 2. Security & Adversarial Tests ───────────────────────────────────────────

#[test]
fn test_sec_01_ai_security_gate_blocks_evasion_vectors() {
    let gate = AiSecurityGate::new();

    for bad_path in [
        "../secret.toml",
        "crates/%2e%2e/secret.toml",
        "crates/system_pulse_widget/widget.toml\0.txt",
        r"\\server\share\widget.toml",
        r"C:\Windows\System32\evil.toml",
    ] {
        let res = gate.validate_and_authorize(
            &UntrustedAiProposal::LoadWidget {
                manifest_path: bad_path.to_string(),
            },
            true,
        );
        assert!(res.is_err(), "Expected evasion path to be blocked: {bad_path:?}");
    }

    let bad_theme = gate.validate_and_authorize(
        &UntrustedAiProposal::SetThemeMode {
            mode: "untrusted_mode".to_string(),
        },
        true,
    );
    assert!(bad_theme.is_err());

    let unapproved_cfg = gate.validate_and_authorize(
        &UntrustedAiProposal::ApplyConfig {
            config_key: "telemetry_interval_ms".to_string(),
            new_value: "100".to_string(),
        },
        false,
    );
    assert!(matches!(
        unapproved_cfg,
        Err(AiSecurityError::MissingCapability { .. } | AiSecurityError::HumanApprovalRequired { .. })
    ));
}

#[test]
fn test_sec_02_package_signature_tamper_and_cid_integrity_rejection() {
    let dir = unique_temp_dir("sec02_tamper");
    let (sk, pk) = Ed25519Verifier::generate_keypair();
    let payload = b"AETHCWP1_TRUSTED_ARCHIVE_CONTENT";
    let sig = Ed25519Verifier::sign_payload(payload, &sk);
    let cid = IpfsContentStore::compute_cid_v1(payload);
    assert!(IpfsContentStore::verify_cid_v1(payload, &cid));

    let mut tampered = payload.to_vec();
    tampered[0] ^= 0x01;
    assert!(!IpfsContentStore::verify_cid_v1(&tampered, &cid));

    let mut pm = PackageManager::new()
        .with_storage_dir(dir.clone())
        .with_trusted_public_key(pk);
    let pkg = WidgetPackage::new("system-pulse", "System Pulse", "1.0.0", "Aether");
    assert!(pm.install_verified_archive(pkg, &tampered, &sig).is_err());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_sec_03_enterprise_audit_chain_tamper_detection() {
    let dir = unique_temp_dir("sec03_audit");
    let log_path = dir.join("audit.log");
    let mut logger = AuditLogger::new(&log_path);
    logger.append_event("BootComplete", 100).unwrap();
    logger.append_event("WidgetLoaded:system_pulse", 200).unwrap();
    assert!(logger.verify_chain());

    // Tamper with log file on disk and verify reload rejects broken chain
    let raw = std::fs::read_to_string(&log_path).unwrap();
    let tampered = raw.replace("WidgetLoaded:system_pulse", "WidgetLoaded:evil_miner");
    std::fs::write(&log_path, tampered).unwrap();
    let reloaded = AuditLogger::new(&log_path);
    assert!(!reloaded.verify_chain());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_sec_04_network_policy_firewall_allowlist_and_rate_limit() {
    let mut fw = NetworkPolicyFirewall::new();
    fw.allow_domain("aether.plugin.system_pulse", "open-meteo.com");

    assert!(fw
        .check_rate_limited_request("aether.plugin.system_pulse", "open-meteo.com", 1_000, 2)
        .is_ok());
    assert!(fw
        .check_rate_limited_request("aether.plugin.system_pulse", "api.open-meteo.com", 2_000, 2)
        .is_ok());
    assert!(fw
        .check_rate_limited_request("aether.plugin.system_pulse", "api.open-meteo.com", 3_000, 2)
        .is_err());
    // After 60 seconds sliding window resets
    assert!(fw
        .check_rate_limited_request("aether.plugin.system_pulse", "open-meteo.com", 62_000, 2)
        .is_ok());
    // Non-allowlisted domain rejected
    assert!(fw
        .check_rate_limited_request("aether.plugin.system_pulse", "evil.example", 63_000, 10)
        .is_err());
}

// ── 3. Boundary & Edge-Case Tests ─────────────────────────────────────────────

#[test]
fn test_edge_01_widget_manifest_boundary_dimensions_and_semver() {
    let make_manifest = |version: &str, w: f32, interval: u64, dup_id: bool| {
        let second_el = if dup_id { "el_1" } else { "el_2" };
        format!(
            r#"[metadata]
id = "aether.edge.widget"
name = "Edge"
version = "{version}"
author = "QA"
update_interval_ms = {interval}

[layout]
width = {w}
height = 100.0
dock = "top_right"

[[elements]]
id = "el_1"
element_type = "text"

[[elements]]
id = "{second_el}"
element_type = "text"
"#
        )
    };

    assert!(WidgetManifest::parse_toml(&make_manifest("1.0.0", 16.0, 10, false))
        .unwrap()
        .validate()
        .is_ok());
    assert!(WidgetManifest::parse_toml(&make_manifest("1.0.0", 7680.0, 10, false))
        .unwrap()
        .validate()
        .is_ok());
    assert!(WidgetManifest::parse_toml(&make_manifest("1.0.0", 15.0, 10, false))
        .unwrap()
        .validate()
        .is_err());
    assert!(WidgetManifest::parse_toml(&make_manifest("1.0.0", 7681.0, 10, false))
        .unwrap()
        .validate()
        .is_err());
    assert!(WidgetManifest::parse_toml(&make_manifest("1.0.0", 200.0, 9, false))
        .unwrap()
        .validate()
        .is_err());
    assert!(WidgetManifest::parse_toml(&make_manifest("bad", 200.0, 100, false))
        .unwrap()
        .validate()
        .is_err());
    assert!(WidgetManifest::parse_toml(&make_manifest("1.0.0", 200.0, 100, true))
        .unwrap()
        .validate()
        .is_err());
}

#[test]
fn test_edge_02_layout_grid_snap_and_collision_resolution_20_widgets() {
    let mut placed: Vec<ComputedBounds> = Vec::new();
    for _ in 0..20 {
        let candidate = ComputedBounds {
            x: 7.0,
            y: 9.0,
            width: 200.0,
            height: 120.0,
        };
        let resolved = GridSnapAligner::resolve_overlap(candidate, &placed, 1920.0, 1080.0, 16.0);
        assert_eq!((resolved.x % 16.0).abs(), 0.0);
        assert_eq!((resolved.y % 16.0).abs(), 0.0);
        for other in &placed {
            let overlaps = resolved.x < other.x + other.width
                && resolved.x + resolved.width > other.x
                && resolved.y < other.y + other.height
                && resolved.y + resolved.height > other.y;
            assert!(!overlaps, "Collision detected between {resolved:?} and {other:?}");
        }
        placed.push(resolved);
    }
}

#[test]
fn test_edge_03_cubic_bezier_and_spring_bounds() {
    let bezier = CubicBezier::new(0.25, 0.1, 0.25, 1.0);
    assert!((bezier.evaluate(-0.5) - 0.0).abs() < 1e-4);
    assert!((bezier.evaluate(1.5) - 1.0).abs() < 1e-4);
    assert!(bezier.evaluate(0.25) <= bezier.evaluate(0.75));
    assert!((bezier.interpolate_f32(10.0, 110.0, 0.0) - 10.0).abs() < 1e-4);
    assert!((bezier.interpolate_f32(10.0, 110.0, 1.0) - 110.0).abs() < 1e-4);

    let mut spring = SpringPhysics::new(0.0, 220.0, 20.0);
    spring.set_target(100.0);
    for _ in 0..120 {
        spring.update(0.016);
    }
    assert!((spring.current_value - 100.0).abs() < 2.0);
}

#[test]
fn test_edge_04_quick_notes_and_focus_clock_edge_cases() {
    let dir = unique_temp_dir("edge04_plugins");
    let store_path = dir.join("notes.json");

    let mut notes = QuickNotesWidget::new();
    let n1 = notes.add_note("Unpinned task", false);
    let n2 = notes.add_note("Pinned urgent task", true);
    assert!(notes.toggle_done(n1));
    assert!(!notes.toggle_done(99999));
    let ordered = notes.ordered_notes();
    assert!(ordered[0].pinned);
    assert!(ordered.iter().any(|n| n.id == n2 && n.pinned));

    notes.save_to_store(&store_path).unwrap();
    let mut reloaded = QuickNotesWidget::new();
    assert_eq!(reloaded.load_from_store(&store_path).unwrap(), 3);
    assert!(reloaded.remove_note(n1));
    assert!(!reloaded.remove_note(n1));

    let mut clock = FocusClockWidget::new();
    assert_eq!(clock.phase(), PomodoroPhase::Idle);
    assert_eq!(clock.hit_test(20.0, 140.0), Some("btn_start_pause"));
    assert_eq!(clock.hit_test(160.0, 140.0), Some("btn_reset"));
    assert_eq!(clock.hit_test(0.0, 0.0), None);
    clock.start_focus();
    assert_eq!(clock.phase(), PomodoroPhase::Focus);
    clock.advance_seconds(25 * 60);
    assert_eq!(clock.phase(), PomodoroPhase::ShortBreak);
    assert_eq!(clock.completed_sessions(), 1);
    clock.reset();
    assert_eq!(clock.phase(), PomodoroPhase::Idle);

    let _ = std::fs::remove_dir_all(&dir);
}

// ── 4. Concurrency & Stress Tests ─────────────────────────────────────────────

#[test]
fn test_conc_01_shared_telemetry_cache_concurrent_readers_and_writer() {
    let cache = SharedTelemetryCache::new();
    let mut handles = Vec::new();

    let writer_cache = cache.clone();
    handles.push(std::thread::spawn(move || {
        for i in 0..500u32 {
            let mut snap = TelemetrySnapshot::default();
            snap.cpu_usage_pct = (i % 101) as f32;
            snap.memory_used_mb = 4096.0 + i as f32;
            snap.memory_total_mb = 16384.0;
            snap.timestamp_ms = i as u64;
            writer_cache.update_snapshot(snap);
        }
    }));

    for _ in 0..4 {
        let reader_cache = cache.clone();
        handles.push(std::thread::spawn(move || {
            for _ in 0..500 {
                let cpu = reader_cache.get_cpu_pct();
                assert!((0.0..=100.0).contains(&cpu));
                let snap = reader_cache.get_snapshot();
                assert!(snap.cpu_usage_pct >= 0.0);
            }
        }));
    }

    for h in handles {
        h.join().unwrap();
    }
    assert!(cache.update_count() >= 500);
}

#[tokio::test]
async fn test_conc_02_ipc_concurrent_command_dispatch_stress() {
    let state = make_ipc_state();
    let cmds = [
        r#""Ping""#,
        r#""GetStatus""#,
        r#""ListWidgets""#,
        r#"{"SearchMarketplace":{"query":"","category":"all"}}"#,
        r#"{invalid"#,
    ];

    let mut tasks = Vec::new();
    for t in 0..8usize {
        let st = state.clone();
        tasks.push(tokio::spawn(async move {
            for i in 0..25usize {
                let cmd = cmds[(t + i) % cmds.len()];
                let resp = dispatch_command(cmd, &st);
                let parsed: serde_json::Value = serde_json::from_str(&resp)
                    .expect("Every concurrent IPC response must be valid JSON");
                assert!(parsed.is_object() || parsed.is_string());
            }
        }));
    }

    for task in tasks {
        task.await.unwrap();
    }
}

// ── 5. Resilience & Recovery Tests ────────────────────────────────────────────

#[test]
fn test_resilience_01_quarantine_expiry_snapshot_diff_and_event_replay() {
    let dir = unique_temp_dir("resilience01");
    let rec_dir = dir.join("recovery");
    let snap_dir = dir.join("snapshots");

    let mut rec = RecoveryManager::new(
        &rec_dir,
        CrashPolicy {
            max_crashes: 3,
            ..Default::default()
        },
    );
    let _ = rec.handle_widget_crash("w_flaky", Some(-1), 1_000).unwrap();
    let _ = rec.handle_widget_crash("w_flaky", Some(-1), 2_000).unwrap();
    let _ = rec.handle_widget_crash("w_flaky", Some(-1), 3_000).unwrap();
    assert!(rec.is_quarantined("w_flaky"));
    assert_eq!(rec.crash_summary().active_quarantines, 1);

    let expired = rec.expire_old_quarantines(65_000, 60_000).unwrap();
    assert_eq!(expired, vec!["w_flaky".to_string()]);
    assert!(!rec.is_quarantined("w_flaky"));

    let mgr = SnapshotManager::new(&snap_dir, 5);
    let s1 = mgr
        .create_snapshot(
            "before",
            serde_json::json!({"mode": "dark"}),
            serde_json::json!({}),
            serde_json::json!({"id": "theme.default"}),
            100,
        )
        .unwrap();
    let s2 = mgr
        .create_snapshot(
            "after",
            serde_json::json!({"mode": "light"}),
            serde_json::json!({}),
            serde_json::json!({"id": "theme.default"}),
            200,
        )
        .unwrap();
    let diff = mgr.diff_snapshots(&s1.id, &s2.id).unwrap();
    assert!(diff.settings_changed);
    assert!(!diff.theme_changed);
    assert_eq!(
        SnapshotManager::compute_snapshot_checksum(&s1),
        SnapshotManager::compute_snapshot_checksum(&s1)
    );

    let mut recorder = EventRecorder::new(100);
    recorder.record("theme_changed", Some("{\"mode\":\"dark\"}".into()), 10);
    recorder.record("widget_loaded", Some("{\"id\":\"pulse\"}".into()), 20);
    recorder.record("theme_changed", Some("{\"mode\":\"light\"}".into()), 30);
    assert_eq!(
        recorder.query_by_type_and_window(Some("theme_changed"), 15, 35).len(),
        1
    );
    let jsonl = dir.join("events.jsonl");
    assert_eq!(recorder.export_jsonl(&jsonl).unwrap(), 3);
    assert_eq!(std::fs::read_to_string(&jsonl).unwrap().lines().count(), 3);

    let _ = std::fs::remove_dir_all(&dir);
}
