use system_providers::{AlertSeverity, TelemetryAlert, TelemetrySnapshot};
use widget_sdk::{BatchRenderCanvas, Color, ContrastGuard, RectF, RenderCanvas, RenderConfig, RenderEffect};

/// Renders the System Pulse telemetry card with default configuration.
pub fn render_system_pulse_card(
    snapshot: &TelemetrySnapshot,
    alerts: &[TelemetryAlert],
    frame_idx: u64,
) -> BatchRenderCanvas {
    render_system_pulse_card_with_config(snapshot, alerts, frame_idx, &RenderConfig::default())
}

/// Renders a hardware telemetry card with CPU, GPU, RAM, Network, and alert badges.
pub fn render_system_pulse_card_with_config(
    snapshot: &TelemetrySnapshot,
    alerts: &[TelemetryAlert],
    frame_idx: u64,
    config: &RenderConfig,
) -> BatchRenderCanvas {
    let mut canvas = BatchRenderCanvas::new();
    let bounds = RectF::new(0.0, 0.0, 360.0, 240.0);

    let bg = config
        .custom_bg
        .unwrap_or(Color::rgba(0.09, 0.10, 0.14, config.opacity.clamp(0.1, 1.0)));
    let accent = config
        .custom_accent
        .unwrap_or(Color::rgba(0.0, 0.71, 1.0, 1.0));
    let fg = ContrastGuard::ensure_legible_fg(&Color::rgba(0.94, 0.96, 0.99, 1.0), &bg);

    canvas.draw_effect(RenderEffect::GaussianBlur { radius: 22.0 }, bounds);
    canvas.draw_rect(bounds, bg, 14.0);
    canvas.draw_rect(RectF::new(14.0, 40.0, 332.0, 1.0), accent, 0.0);

    canvas.draw_text(
        "SYSTEM PULSE TELEMETRY",
        "Segoe UI Variable",
        14.0,
        RectF::new(16.0, 12.0, 240.0, 22.0),
        fg,
    );

    let has_critical = alerts.iter().any(|a| a.severity == AlertSeverity::Critical);
    let status_text = if has_critical {
        "ALERT: CRITICAL"
    } else if !alerts.is_empty() {
        "ALERT: WARNING"
    } else {
        "NOMINAL"
    };
    let status_color = if has_critical {
        Color::rgba(1.0, 0.30, 0.30, 1.0)
    } else if !alerts.is_empty() {
        Color::rgba(1.0, 0.76, 0.18, 1.0)
    } else {
        Color::rgba(0.25, 0.88, 0.56, 1.0)
    };
    canvas.draw_text(
        status_text,
        "Segoe UI Variable",
        11.0,
        RectF::new(240.0, 14.0, 104.0, 18.0),
        status_color,
    );

    let ram_pct = if snapshot.memory_total_mb > 0.0 {
        ((snapshot.memory_used_mb / snapshot.memory_total_mb) * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };

    let rows = [
        ("CPU", snapshot.cpu_usage_pct.clamp(0.0, 100.0)),
        ("GPU", snapshot.gpu_usage_pct.clamp(0.0, 100.0)),
        ("RAM", ram_pct),
    ];

    for (idx, (label, pct)) in rows.iter().enumerate() {
        let y = 56.0 + (idx as f32) * 44.0;
        let line = format!("{label}: {pct:.1}%");
        canvas.draw_text(
            &line,
            "Cascadia Code",
            12.0,
            RectF::new(16.0, y, 160.0, 18.0),
            fg,
        );
        canvas.draw_rect(
            RectF::new(16.0, y + 20.0, 328.0, 8.0),
            Color::rgba(1.0, 1.0, 1.0, 0.12),
            4.0,
        );
        let fill_w = (328.0 * (pct / 100.0)).clamp(0.0, 328.0);
        canvas.draw_rect(RectF::new(16.0, y + 20.0, fill_w, 8.0), accent, 4.0);
    }

    let net_kb = (snapshot.net_recv_bytes_per_sec + snapshot.net_sent_bytes_per_sec) / 1024;
    let footer = format!("NET: {} KB/s  |  Frame #{}", net_kb, frame_idx);
    canvas.draw_text(
        &footer,
        "Cascadia Code",
        11.0,
        RectF::new(16.0, 198.0, 328.0, 20.0),
        fg,
    );

    canvas
}
