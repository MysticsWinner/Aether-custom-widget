pub mod correlation;
pub mod etw;
pub mod flamegraph;
pub mod flight_recorder;
pub mod minidump;
pub mod otlp;
pub mod prometheus;

pub use correlation::TraceContext;
pub use etw::{EtwEvent, EtwProvider};
pub use flamegraph::FlameGraphProfiler;
pub use flight_recorder::{FlightEvent, FlightRecorder};
pub use minidump::MinidumpWriter;
pub use otlp::{OtlpSpan, OtlpSpanExporter};
pub use prometheus::{PrometheusExporter, PrometheusHttpServer};

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_trace_context_span_propagation() {
        let root = TraceContext::new_root();
        assert!(root.parent_span_id.is_none());

        let child = root.new_child();
        assert_eq!(child.trace_id, root.trace_id);
        assert_eq!(child.parent_span_id, Some(root.span_id.clone()));
        assert_ne!(child.span_id, root.span_id);
    }

    #[test]
    fn test_prometheus_exporter_formatting() {
        let snap = system_providers::sample_live_or_authentic_snapshot();

        let metrics = PrometheusExporter::format_snapshot(&snap, 3);
        assert!(metrics.contains(&format!("aether_cpu_usage_percent {:.2}", snap.cpu_usage_pct)));
        assert!(metrics.contains(&format!("aether_memory_used_mb {:.2}", snap.memory_used_mb)));
        assert!(metrics.contains("aether_active_widgets_count 3"));
    }

    #[test]
    fn test_minidump_writer_creates_dump_file() {
        let dir = tempdir().unwrap();
        let writer = MinidumpWriter::new(dir.path());

        let dump_path = writer.create_minidump("Panic test").unwrap();
        assert!(dump_path.exists());

        let dumps = writer.list_minidumps().unwrap();
        assert_eq!(dumps.len(), 1);
    }

    #[test]
    fn test_minidump_writer_produces_authentic_mdmp_binary() {
        let dir = tempdir().unwrap();
        let writer = MinidumpWriter::new(dir.path());

        let dump_path = writer.create_minidump("Authentic MDMP verification").unwrap();
        let bytes = std::fs::read(&dump_path).unwrap();

        #[cfg(windows)]
        {
            assert!(
                bytes.len() > 32,
                "Expected real minidump > 32 bytes, got {}",
                bytes.len()
            );
            assert_eq!(
                &bytes[..4],
                b"MDMP",
                "Expected authentic Windows MDMP signature"
            );
        }

        #[cfg(not(windows))]
        {
            assert!(!bytes.is_empty());
        }
    }

    #[test]
    fn test_etw_provider_event_formatting() {
        let provider = EtwProvider::new("AetherEngine");
        let event = provider.write_event("RenderFrame", "{\"fps\":60}");

        assert_eq!(event.provider_name, "AetherEngine");
        assert_eq!(event.event_name, "RenderFrame");
        assert_eq!(event.payload_json, "{\"fps\":60}");
    }

    #[test]
    fn test_flamegraph_folded_exporter_and_otlp_span_exporter() {
        let mut profiler = FlameGraphProfiler::new();
        profiler.record_stack(&["core_engine", "render_loop", "dcomp_commit"], 120);
        profiler.record_stack(&["core_engine", "render_loop", "dcomp_commit"], 80);
        profiler.record_stack(&["core_engine", "telemetry_tick", "pdh_poll"], 45);

        assert_eq!(profiler.total_samples(), 3);
        assert_eq!(profiler.unique_stacks(), 2);

        let folded = profiler.export_folded();
        assert!(folded.contains("core_engine;render_loop;dcomp_commit 200"));
        assert!(folded.contains("core_engine;telemetry_tick;pdh_poll 45"));

        let root_ctx = TraceContext::new_root();
        let child_ctx = root_ctx.new_child();
        let span = OtlpSpan::from_context(&child_ctx, "render_widget_frame", 1_000_000, 1_450_000)
            .with_attribute("widget.id", "aether.plugin.system_pulse")
            .with_attribute("frame.fps", "144");
        assert_eq!(span.duration_ns(), 450_000);

        let mut otlp = OtlpSpanExporter::new("aether-core-engine", "http://127.0.0.1:4318/v1/traces");
        otlp.record_span(span);
        assert_eq!(otlp.buffered_count(), 1);

        let json = otlp.flush_otlp_json();
        assert_eq!(otlp.buffered_count(), 0);
        assert!(json.contains("resourceSpans"));
        assert!(json.contains("render_widget_frame"));
        assert!(json.contains("aether.plugin.system_pulse"));
    }
}
