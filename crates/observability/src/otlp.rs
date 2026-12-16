//! OpenTelemetry (OTLP/JSON) Distributed Trace Span Exporter (Phase 21 / 25)
//!
//! Converts `TraceContext` spans and key-value telemetry attributes into W3C / OpenTelemetry
//! `ExportTraceServiceRequest` (`resourceSpans -> scopeSpans -> spans`) JSON payloads ready
//! for ingestion by Jaeger, Grafana Tempo, or an OTLP HTTP collector (`/v1/traces`).

use crate::correlation::TraceContext;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Represents a completed OpenTelemetry span.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OtlpSpan {
    pub trace_id: String,
    pub span_id: String,
    pub parent_span_id: Option<String>,
    pub name: String,
    pub start_time_unix_nano: u64,
    pub end_time_unix_nano: u64,
    pub attributes: BTreeMap<String, String>,
}

impl OtlpSpan {
    pub fn from_context(
        ctx: &TraceContext,
        name: impl Into<String>,
        start_time_unix_nano: u64,
        end_time_unix_nano: u64,
    ) -> Self {
        Self {
            trace_id: ctx.trace_id.clone(),
            span_id: ctx.span_id.clone(),
            parent_span_id: ctx.parent_span_id.clone(),
            name: name.into(),
            start_time_unix_nano,
            end_time_unix_nano: end_time_unix_nano.max(start_time_unix_nano),
            attributes: BTreeMap::new(),
        }
    }

    pub fn with_attribute(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.attributes.insert(key.into(), value.into());
        self
    }

    pub fn duration_ns(&self) -> u64 {
        self.end_time_unix_nano.saturating_sub(self.start_time_unix_nano)
    }
}

/// Batches `OtlpSpan` records and serializes them into OpenTelemetry OTLP/JSON `/v1/traces` format.
#[derive(Debug, Clone, Default)]
pub struct OtlpSpanExporter {
    service_name: String,
    endpoint_url: String,
    buffered_spans: Vec<OtlpSpan>,
    max_batch_size: usize,
    total_exported_spans: u64,
}

impl OtlpSpanExporter {
    pub fn new(service_name: impl Into<String>, endpoint_url: impl Into<String>) -> Self {
        Self {
            service_name: service_name.into(),
            endpoint_url: endpoint_url.into(),
            buffered_spans: Vec::new(),
            max_batch_size: 512,
            total_exported_spans: 0,
        }
    }

    /// Overrides the auto-flush span batch threshold (minimum 1).
    pub fn with_max_batch_size(mut self, max_batch_size: usize) -> Self {
        self.max_batch_size = max_batch_size.max(1);
        self
    }

    /// Returns true once the buffer has reached `max_batch_size`.
    pub fn should_flush(&self) -> bool {
        self.buffered_spans.len() >= self.max_batch_size
    }

    /// Cumulative number of spans flushed or exported by this exporter.
    pub fn total_exported_spans(&self) -> u64 {
        self.total_exported_spans
    }

    pub fn endpoint_url(&self) -> &str {
        &self.endpoint_url
    }

    pub fn record_span(&mut self, span: OtlpSpan) {
        self.buffered_spans.push(span);
    }

    pub fn buffered_count(&self) -> usize {
        self.buffered_spans.len()
    }

    /// Serializes buffered spans into an OTLP `resourceSpans` JSON payload and drains the buffer.
    pub fn flush_otlp_json(&mut self) -> String {
        let spans = std::mem::take(&mut self.buffered_spans);
        self.total_exported_spans += spans.len() as u64;
        let payload = serde_json::json!({
            "resourceSpans": [{
                "resource": {
                    "attributes": [
                        { "key": "service.name", "value": { "stringValue": self.service_name } }
                    ]
                },
                "scopeSpans": [{
                    "scope": { "name": "aether.observability.otlp", "version": "1.0.0" },
                    "spans": spans
                }]
            }]
        });
        serde_json::to_string(&payload).unwrap_or_else(|_| "{}".to_string())
    }

    /// Asynchronously posts buffered trace spans directly to the configured OTLP HTTP collector endpoint.
    /// If the buffer is empty, returns Ok(0) immediately.
    pub async fn export_to_remote_endpoint(&mut self) -> anyhow::Result<usize> {
        use std::time::Duration;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let count = self.buffered_count();
        if count == 0 {
            return Ok(0);
        }

        let (host, port, path) = url_parse_helper(&self.endpoint_url)
            .map_err(|_| anyhow::anyhow!("Invalid OTLP endpoint URL: {}", self.endpoint_url))?;
        let addr = format!("{}:{}", host, port);

        let mut stream = tokio::time::timeout(
            Duration::from_secs(2),
            tokio::net::TcpStream::connect(&addr),
        )
        .await
        .map_err(|_| anyhow::anyhow!("Timed out connecting to OTLP endpoint {}", addr))?
        .map_err(|e| anyhow::anyhow!("Failed to connect to OTLP endpoint {}: {}", addr, e))?;

        let json_body = self.flush_otlp_json();
        let request = format!(
            "POST {} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            path, host, json_body.len(), json_body
        );

        stream.write_all(request.as_bytes()).await?;
        stream.flush().await?;

        let mut resp_buf = [0u8; 512];
        let n = tokio::time::timeout(Duration::from_secs(2), stream.read(&mut resp_buf))
            .await
            .map_err(|_| anyhow::anyhow!("Timed out waiting for OTLP response from {}", addr))??;

        let resp_str = String::from_utf8_lossy(&resp_buf[..n]);
        let status_line = resp_str.lines().next().unwrap_or("");
        let status_code = status_line
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse::<u16>().ok())
            .ok_or_else(|| anyhow::anyhow!("Invalid HTTP response from OTLP collector: '{}'", status_line))?;

        if status_code >= 400 {
            anyhow::bail!("OTLP collector returned HTTP error status {}", status_code);
        }

        Ok(count)
    }
}

fn url_parse_helper(url: &str) -> Result<(String, u16, String), ()> {
    let clean = url.trim_start_matches("http://").trim_start_matches("https://");
    let parts: Vec<&str> = clean.splitn(2, '/').collect();
    let host_port: Vec<&str> = parts[0].splitn(2, ':').collect();
    let host = host_port[0].to_string();
    if host.is_empty() {
        return Err(());
    }
    let port = if host_port.len() > 1 {
        host_port[1].parse::<u16>().unwrap_or(4318)
    } else {
        4318
    };
    let path = if parts.len() > 1 {
        format!("/{}", parts[1])
    } else {
        "/v1/traces".to_string()
    };
    Ok((host, port, path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn test_otlp_exporter_posts_to_live_tcp_collector() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let server_task = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 4096];
            let n = socket.read(&mut buf).await.unwrap();
            let req = String::from_utf8_lossy(&buf[..n]).to_string();

            let resp = "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}";
            socket.write_all(resp.as_bytes()).await.unwrap();
            socket.flush().await.unwrap();
            req
        });

        let endpoint = format!("http://{}/v1/traces", addr);
        let mut exporter = OtlpSpanExporter::new("aether-test-service", endpoint);
        let ctx = TraceContext::new_root();
        exporter.record_span(OtlpSpan::from_context(&ctx, "live_otlp_span", 100, 200));

        let exported = exporter.export_to_remote_endpoint().await.unwrap();
        assert_eq!(exported, 1);

        let received_req = server_task.await.unwrap();
        assert!(received_req.contains("POST /v1/traces HTTP/1.1"));
        assert!(received_req.contains("resourceSpans"));
        assert!(received_req.contains("live_otlp_span"));
    }

    #[tokio::test]
    async fn test_otlp_exporter_returns_error_on_http_500() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let _server_task = tokio::spawn(async move {
            if let Ok((mut socket, _)) = listener.accept().await {
                let mut buf = vec![0u8; 2048];
                let _ = socket.read(&mut buf).await;
                let resp = "HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                let _ = socket.write_all(resp.as_bytes()).await;
                let _ = socket.flush().await;
            }
        });

        let endpoint = format!("http://{}/v1/traces", addr);
        let mut exporter = OtlpSpanExporter::new("aether-err-test", endpoint);
        let ctx = TraceContext::new_root();
        exporter.record_span(OtlpSpan::from_context(&ctx, "failing_span", 10, 20));

        let res = exporter.export_to_remote_endpoint().await;
        assert!(res.is_err(), "OTLP exporter must return Err on HTTP 500");
    }

    #[test]
    fn test_fr016_otlp_batch_size_threshold_and_export_counter() {
        let mut exporter =
            OtlpSpanExporter::new("aether-batch", "http://127.0.0.1:4318/v1/traces")
                .with_max_batch_size(2);
        let ctx = TraceContext::new_root();

        assert!(!exporter.should_flush());
        exporter.record_span(OtlpSpan::from_context(&ctx, "span_1", 10, 20));
        assert!(!exporter.should_flush());
        exporter.record_span(OtlpSpan::from_context(&ctx, "span_2", 20, 35));
        assert!(exporter.should_flush());

        let json = exporter.flush_otlp_json();
        assert!(json.contains("span_1"));
        assert!(json.contains("span_2"));
        assert_eq!(exporter.buffered_count(), 0);
        assert_eq!(exporter.total_exported_spans(), 2);
        assert!(!exporter.should_flush());
    }
}

