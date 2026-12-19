//! End-to-End Platform Workflow Verification Suite
//!
//! Exercises full cross-crate production workflows across widget packaging/verification,
//! encrypted WAL & TCP CRDT relay, enterprise governance/AppContainer/Wasm VM execution,
//! Direct2D/DirectWrite/SwapChain rendering + minidumps + OTLP + SCM, and the IPC control plane.

use cloud_sync::{
    CloudSyncManager, CollaborativeRelayHub, CollaborativeSession, CollaborativeWsFrame,
    LayoutEntity, SyncEntity,
};
use core_engine::ipc_server::{dispatch_command, IpcSharedState};
use core_engine::rendering::d2d_renderer::Direct2DRenderer;
use core_engine::rendering::GpuRenderer;
use core_engine::DesktopWidgetWindow;
use dev_tools::aether_cli::{WidgetBuilder, WidgetProjectTemplate};
use enterprise::{AuditLogger, AuthGate, AuthResult, EnterprisePolicy, PolicyEngine, WamSsoToken};
use observability::{MinidumpWriter, OtlpSpan, OtlpSpanExporter, TraceContext};
use package_manager::{Ed25519Verifier, IpfsContentStore, PackageManager, WidgetPackage};
use plugin_runtime::{PluginSupervisor, WasmPluginEngine};
use std::sync::Arc;
use system_providers::SharedTelemetryCache;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use watchdog::WindowsServiceConfig;
use widget_sdk::{Color, DrawCommand, RectF};

#[test]
fn test_workflow_01_widget_dev_scaffold_pack_sign_install_unpack_ipfs() {
    let root = std::env::temp_dir().join("aether_wf01_widget_lifecycle");
    let _ = std::fs::remove_dir_all(&root);
    let src_root = root.join("src_projects");
    let dist_dir = root.join("dist");
    let store_dir = root.join("installed_store");
    let unpack_dir = root.join("unpacked");

    // 1. Scaffold widget project to disk
    let scaffolded =
        WidgetBuilder::scaffold_to_disk("pulse_clock", WidgetProjectTemplate::Lua, &src_root)
            .expect("Scaffold widget to disk");
    assert_eq!(scaffolded.files_created.len(), 3);

    // 2. Pack real files into AETHCWP1 binary .cwp archive
    let receipt =
        WidgetBuilder::package_cwp_to_disk("pulse_clock", &scaffolded.files_created, &dist_dir)
            .expect("Package .cwp to disk");
    assert!(receipt.archive_path.exists());
    let archive_bytes = std::fs::read(&receipt.archive_path).unwrap();

    // 3. Sign archive with Ed25519 and install via PackageManager into atomic disk store
    let (sk, pk) = Ed25519Verifier::generate_keypair();
    let signature = Ed25519Verifier::sign_payload(&archive_bytes, &sk);
    let mut pm = PackageManager::new()
        .with_storage_dir(store_dir)
        .with_trusted_public_key(pk);

    let pkg = WidgetPackage::new("pulse_clock", "Pulse Clock", "1.0.0", "AetherQA");
    let installed_path = pm
        .install_verified_archive(pkg, &archive_bytes, &signature)
        .expect("Verified archive installation must succeed");
    assert!(installed_path.join("payload.cwp").exists());
    assert!(installed_path.join("package.json").exists());

    // 4. Unpack installed payload.cwp and verify embedded per-file SHA-256 checksums
    let extracted =
        WidgetBuilder::unpack_and_verify_cwp(&installed_path.join("payload.cwp"), &unpack_dir)
            .expect("Unpack and verify CWP must succeed");
    assert_eq!(extracted.files_extracted.len(), 3);
    assert_eq!(extracted.verified_sha256, receipt.sha256_hex);

    // 5. Compute and verify standard IPFS CIDv1 (raw + sha2-256 -> bafkrei...)
    let cid = IpfsContentStore::compute_cid_v1(&archive_bytes);
    assert!(cid.starts_with("bafkrei"), "Expected standard CIDv1 prefix, got {cid}");
    assert!(IpfsContentStore::verify_cid_v1(&archive_bytes, &cid));

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn test_workflow_02_cloud_sync_encrypted_wal_and_live_tcp_crdt_relay() {
    let wal_path = std::env::temp_dir().join("aether_wf02_cloud_wal.bin");
    let _ = std::fs::remove_file(&wal_path);
    let key = [0x5Cu8; 32];

    // 1. Save offline + online updates to CNG AES-256-GCM encrypted WAL
    {
        let mut mgr = CloudSyncManager::with_encrypted_wal("ws_alpha", wal_path.clone(), key)
            .expect("Open WAL");
        mgr.sync_entity(
            "widget_hud",
            SyncEntity::Layout(LayoutEntity {
                layout_id: "widget_hud".to_string(),
                display_id: "PRIMARY".to_string(),
                bounds_x: 64.0,
                bounds_y: 96.0,
                width: 320.0,
                height: 200.0,
            }),
        );
    }

    // 2. Reload from disk and verify layout persisted cleanly
    let mgr_reloaded = CloudSyncManager::with_encrypted_wal("ws_alpha", wal_path.clone(), key)
        .expect("Reload WAL");
    let reloaded_layout = match mgr_reloaded.get_entity("widget_hud").unwrap() {
        SyncEntity::Layout(l) => l.clone(),
        _ => panic!("Expected Layout entity"),
    };
    assert_eq!(reloaded_layout.bounds_x, 64.0);
    assert_eq!(reloaded_layout.bounds_y, 96.0);

    // 3. Relay CRDT delta over live loopback TCP to second collaborative session
    let listener_in = CollaborativeRelayHub::bind_listener("127.0.0.1:0").await.unwrap();
    let listener_out = CollaborativeRelayHub::bind_listener("127.0.0.1:0").await.unwrap();
    let in_addr = listener_in.local_addr().unwrap();
    let out_addr = listener_out.local_addr().unwrap();

    let mut sender_peer = CollaborativeSession::new("wf-room", "ws_alpha");
    let mut recv_peer = CollaborativeSession::new("wf-room", "ws_beta");
    sender_peer.update_local_layout(reloaded_layout, 50_000);
    let delta = sender_peer.drain_outbound_deltas().pop().unwrap();
    let frame = CollaborativeWsFrame {
        session_id: "wf-room".to_string(),
        sender_peer_id: "ws_alpha".to_string(),
        sequence_no: 1,
        delta,
    };

    let relay = tokio::spawn(async move {
        let (mut s, _) = listener_in.accept().await.unwrap();
        let mut r = TcpStream::connect(out_addr).await.unwrap();
        CollaborativeRelayHub::relay_frame_over_tcp(&mut s, &mut r)
            .await
            .unwrap()
    });

    let mut alpha_sock = TcpStream::connect(in_addr).await.unwrap();
    CollaborativeRelayHub::send_frame_stream(&mut alpha_sock, &frame)
        .await
        .unwrap();

    let mut beta_sock = listener_out.accept().await.unwrap().0;

    let _ = relay.await.unwrap();
    let recv_frame = CollaborativeRelayHub::recv_frame_stream(&mut beta_sock)
        .await
        .unwrap();
    recv_peer.apply_remote_delta(recv_frame.delta);
    assert_eq!(recv_peer.get_layout("widget_hud"), sender_peer.get_layout("widget_hud"));

    let _ = std::fs::remove_file(&wal_path);
}

#[test]
fn test_workflow_03_enterprise_policy_audit_appcontainer_and_wasm_vm() {
    let root = std::env::temp_dir().join("aether_wf03_enterprise");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();

    // 1. Enterprise GPO & blocked widget policy
    let mut policy_engine = PolicyEngine::new(root.join("policy.json"));
    let mut pol = EnterprisePolicy::default();
    pol.blocked_widgets.insert("untrusted_miner".to_string());
    policy_engine.update_policy(pol).unwrap();
    assert!(!policy_engine.is_widget_allowed("untrusted_miner"));
    assert!(policy_engine.is_widget_allowed("aether.plugin.system_pulse"));

    // 2. Append-only SHA-256 hash-chained AuditLogger
    let mut logger = AuditLogger::new(root.join("audit.log"));
    logger.append_event("PolicyApplied", 1000).unwrap();
    logger.append_event("WasmPluginExecuted:safe_clock", 2000).unwrap();
    assert!(logger.verify_chain());

    // 3. WAM/Kerberos SSO verification
    let token = WamSsoToken {
        account_upn: "admin@contoso.com".to_string(),
        tenant_id: "tenant-01".to_string(),
        kerberos_ticket_sha256: "abcdef0123456789deadbeef".to_string(),
        expires_at_ms: 9_999_999_999_000,
    };
    assert_eq!(
        AuthGate::validate_wam_sso_token(&token, 1_700_000_000_000, "contoso.com").unwrap(),
        AuthResult::Success
    );

    // 4. AppContainer SID derivation + Wasm v1 stack machine execution
    let sid = PluginSupervisor::derive_appcontainer_sid("com.aether.safe_clock");
    assert!(sid.starts_with("S-1-15-2-"));

    // Compute (local[0] + 10) * 2 inside sandboxed Wasm VM and store at memory[4]
    let code = [
        0x41, 0x04,       // i32.const 4 (store addr)
        0x20, 0x00,       // local.get 0
        0x41, 0x0A,       // i32.const 10
        0x6A,             // i32.add
        0x41, 0x02,       // i32.const 2
        0x6C,             // i32.mul
        0x36, 0x02, 0x00, // i32.store offset=0
        0x41, 0x04,       // i32.const 4
        0x28, 0x02, 0x00, // i32.load offset=0
        0x0B,             // end
    ];
    let mut locals = [5];
    let mut mem = [0u8; 64];
    let (res, _) = WasmPluginEngine::execute_code_body(&code, &mut locals, &mut mem, 100).unwrap();
    assert_eq!(res, Some(30));

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn test_workflow_04_rendering_d2d_dwrite_dcomp_minidump_otlp_and_scm() {
    // 1. Live Direct2D / DirectWrite / D3D11 SwapChain rendering cycle
    let mut renderer = Direct2DRenderer::new();
    renderer.initialize().unwrap();
    let _live_dcomp = renderer.attach_swapchain_presenter(128, 128).unwrap();

    #[cfg(windows)]
    {
        let (w, h) = renderer
            .measure_text_layout("Aether Workflow OK", "Segoe UI", 14.0, 300.0, 64.0)
            .expect("DirectWrite text layout metrics must work on Windows");
        assert!(w > 10.0 && h > 5.0);
    }

    renderer.submit_draw_commands(&[
        DrawCommand::Clear {
            color: Color::from_u8(16, 24, 40, 255),
        },
        DrawCommand::DrawRect {
            rect: RectF::new(10.0, 10.0, 100.0, 100.0),
            color: Color::from_u8(14, 165, 233, 255),
            corner_radius: 8.0,
        },
    ]);
    assert!(renderer.begin_frame());
    renderer.draw_dirty_regions().unwrap();
    renderer.end_frame().unwrap();
    assert_eq!(renderer.swapchain_presented_frames(), 1);
    assert_ne!(renderer.surface_buffer()[50 * 128 + 50], 0);

    // 2. Real Win32 MDMP crash dump generation
    let dump_dir = std::env::temp_dir().join("aether_wf04_dumps");
    let _ = std::fs::remove_dir_all(&dump_dir);
    let dumper = MinidumpWriter::new(&dump_dir);
    let dump_file = dumper.create_minidump("Workflow04Verification").unwrap();
    let dump_bytes = std::fs::read(&dump_file).unwrap();
    #[cfg(windows)]
    assert_eq!(&dump_bytes[..4], b"MDMP");
    let _ = std::fs::remove_dir_all(&dump_dir);

    // 3. Live OTLP HTTP POST trace export
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let collector = tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        let mut buf = vec![0u8; 4096];
        let n = sock.read(&mut buf).await.unwrap();
        sock.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}")
            .await
            .unwrap();
        String::from_utf8_lossy(&buf[..n]).to_string()
    });

    let mut exporter = OtlpSpanExporter::new("aether-wf04", format!("http://{}/v1/traces", addr));
    exporter.record_span(OtlpSpan::from_context(
        &TraceContext::new_root(),
        "wf04_frame_render",
        1000,
        2000,
    ));
    assert_eq!(exporter.export_to_remote_endpoint().await.unwrap(), 1);
    let raw_http = collector.await.unwrap();
    assert!(raw_http.contains("wf04_frame_render"));

    // 4. Real Windows SCM query
    let scm = WindowsServiceConfig::new("EventLog", "");
    #[cfg(windows)]
    assert!(scm.query_scm_state().unwrap().is_some());
}

#[test]
fn test_workflow_05_ipc_control_plane_end_to_end_dispatch() {
    let cache = SharedTelemetryCache::new();
    let win = Arc::new(DesktopWidgetWindow::new());
    let state = IpcSharedState::new(
        cache,
        win,
        vec![
            "aether.plugin.system_pulse".to_string(),
            "aether.plugin.focus_clock".to_string(),
            "aether.plugin.quick_notes".to_string(),
        ],
    );

    let commands = [
        r#""Ping""#,
        r#""GetStatus""#,
        r#""ListWidgets""#,
        r#"{"SearchMarketplace":{"query":"pulse"}}"#,
        r#"{"GenerateWallpaperTheme":{"wallpaper_path":null}}"#,
        r#"{"CreateSnapshot":{"name":"wf05_snapshot"}}"#,
        r#""GetEnterprisePolicy""#,
        r#""GetDiagnostics""#,
    ];

    for cmd in commands {
        let resp = dispatch_command(cmd, &state);
        assert!(
            !resp.trim().is_empty(),
            "IPC command {cmd} returned empty response"
        );
        let parsed: serde_json::Value =
            serde_json::from_str(&resp).expect("Every IPC response must be valid JSON");
        assert!(
            parsed.get("status").is_some() || parsed.get("Pong").is_some() || resp.contains("Pong"),
            "Unexpected IPC response for {cmd}: {resp}"
        );
    }
}

#[test]
fn test_all_three_new_plugins_available_everywhere() {
    use dev_tools::{WidgetBuilder, WidgetDiscoveryScanner};
    use focus_clock_widget::FocusClockWidget;
    use package_manager::{MarketplaceCatalog, PackageManager};
    use quick_notes_widget::QuickNotesWidget;
    use system_pulse_widget::SystemPulseWidget;
    use widget_parser::WidgetManifest;
    use widget_sdk::{RenderCanvas, TickContext, WidgetLifecycle, WidgetState};

    let workspace_crates = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("crates");
    let expected_ids = [
        "aether.plugin.system_pulse",
        "aether.plugin.focus_clock",
        "aether.plugin.quick_notes",
    ];
    let loaded_vec: Vec<String> = expected_ids.iter().map(|s| s.to_string()).collect();

    // 1. Filesystem Discovery must find ONLY the 3 new plugins and zero legacy widgets
    let discovered =
        WidgetDiscoveryScanner::scan_directories(&[workspace_crates.clone()], &loaded_vec);
    assert_eq!(discovered.len(), 3, "Expected exactly 3 plugins discovered");
    for id in &expected_ids {
        assert!(
            discovered.iter().any(|w| w.id == *id && w.is_loaded),
            "Plugin {id} missing from discovery"
        );
    }

    // 2. Strict manifest validation + security linter pass for all 3 directories
    let dirs = [
        workspace_crates.join("system_pulse_widget"),
        workspace_crates.join("focus_clock_widget"),
        workspace_crates.join("quick_notes_widget"),
    ];
    for d in &dirs {
        let manifest_path = d.join("widget.toml");
        let raw = std::fs::read_to_string(&manifest_path).unwrap();
        let manifest = WidgetManifest::parse_toml(&raw).unwrap();
        manifest.validate().expect("Manifest should satisfy strict validation");
        let lint = WidgetBuilder::lint_widget_directory(d);
        assert!(lint.passed(), "Lint errors in {:?}: {:?}", d, lint.errors);
    }

    // 3. Marketplace catalog and package manager expose all 3 plugins
    let mkt = MarketplaceCatalog::new();
    let mkt_all = mkt.search("");
    assert_eq!(mkt_all.len(), 3);
    let mut pm = PackageManager::new();
    for slug in ["system-pulse", "focus-clock", "quick-notes"] {
        assert!(mkt_all.iter().any(|p| p.id == slug), "Marketplace missing {slug}");
        assert!(pm.install(slug).is_ok(), "PackageManager failed to install {slug}");
    }

    // 4. IPC Control Plane exposes all 3 plugins (GetStatus, ListWidgets, DiscoverWidgets, SearchMarketplace, ValidateWidgetManifest, LintWidgetDirectory, Unload/Load)
    let cache = SharedTelemetryCache::new();
    let win = Arc::new(DesktopWidgetWindow::new());
    let state = IpcSharedState::new(cache.clone(), win, loaded_vec);

    let status_resp = dispatch_command("\"GetStatus\"", &state);
    let list_resp = dispatch_command("\"ListWidgets\"", &state);
    let disc_resp = dispatch_command(
        &serde_json::json!({
            "DiscoverWidgets": { "search_paths": [workspace_crates.to_string_lossy()] }
        })
        .to_string(),
        &state,
    );
    let mkt_resp = dispatch_command(r#"{"SearchMarketplace":{"query":"","category":"all"}}"#, &state);

    for id in &expected_ids {
        assert!(status_resp.contains(id), "GetStatus missing {id}");
        assert!(list_resp.contains(id), "ListWidgets missing {id}");
        assert!(disc_resp.contains(id), "DiscoverWidgets missing {id}");
    }
    for slug in ["system-pulse", "focus-clock", "quick-notes"] {
        assert!(mkt_resp.contains(slug), "SearchMarketplace missing {slug}");
    }

    for d in &dirs {
        let val_cmd = serde_json::json!({
            "ValidateWidgetManifest": { "manifest_path": d.join("widget.toml").to_string_lossy() }
        })
        .to_string();
        assert!(dispatch_command(&val_cmd, &state).contains("\"valid\":true"));
        let lint_cmd = serde_json::json!({
            "LintWidgetDirectory": { "dir_path": d.to_string_lossy() }
        })
        .to_string();
        assert!(dispatch_command(&lint_cmd, &state).contains("\"passed\":true"));
    }

    assert!(dispatch_command(r#"{"UnloadWidget":{"widget_id":"aether.plugin.quick_notes"}}"#, &state).contains("\"remaining_active\":2"));
    let reload_cmd = serde_json::json!({
        "LoadWidget": { "manifest_path": workspace_crates.join("quick_notes_widget").join("widget.toml").to_string_lossy() }
    })
    .to_string();
    assert!(dispatch_command(&reload_cmd, &state).contains("aether.plugin.quick_notes"));

    // 5. All 3 WidgetLifecycle implementations run cleanly and produce draw commands
    let ctx = TickContext {
        timestamp_ms: 1000,
        delta_time_ms: 16.0,
        frame_index: 1,
    };
    let mut pulse = SystemPulseWidget::new(cache);
    let mut clock = FocusClockWidget::new();
    let mut notes = QuickNotesWidget::new();

    for w in [&mut pulse as &mut dyn WidgetLifecycle, &mut clock, &mut notes] {
        w.on_load().unwrap();
        w.on_mount().unwrap();
        w.on_update(&ctx).unwrap();
        assert_eq!(w.state(), WidgetState::Mounted);
        w.on_unmount().unwrap();
        w.on_unload().unwrap();
        assert_eq!(w.state(), WidgetState::Unloaded);
    }

    assert!(!pulse.render_snapshot(&Default::default(), 1).commands().is_empty());
    assert!(!clock.render_canvas().commands().is_empty());
    assert!(!notes.render_canvas().commands().is_empty());
}
