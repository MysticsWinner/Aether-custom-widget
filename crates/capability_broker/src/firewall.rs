use crate::token::{CapabilityError, CapabilityToken, CapabilityType};
use anyhow::Result;
use std::collections::{HashMap, HashSet, VecDeque};
use tracing::{info, warn};

/// Gateway firewall validating active capability tokens for widget requests.
pub struct WidgetFirewall;

impl WidgetFirewall {
    /// Validates token against target capability and timestamp.
    pub fn validate_access(
        token: &CapabilityToken,
        requested_capability: &CapabilityType,
        now_ms: u64,
    ) -> Result<(), CapabilityError> {
        if requested_capability.is_forbidden() {
            return Err(CapabilityError::Forbidden(
                requested_capability.as_str().to_string(),
            ));
        }

        if &token.capability != requested_capability {
            warn!(
                token_cap = %token.capability.as_str(),
                requested = %requested_capability.as_str(),
                "Capability mismatch in token validation"
            );
            return Err(CapabilityError::Denied(
                requested_capability.as_str().to_string(),
                token.widget_id.clone(),
            ));
        }

        if !token.is_valid(now_ms) {
            warn!(token_id = %token.token_id, "Attempted to use invalid or expired token");
            return Err(CapabilityError::TokenExpired(token.token_id.clone()));
        }

        info!(
            widget_id = %token.widget_id,
            cap = %requested_capability.as_str(),
            "Firewall access granted"
        );
        Ok(())
    }
}

/// Per-widget domain allowlist and 60-second sliding-window rate-limiting firewall (`FR-008`).
#[derive(Debug, Default, Clone)]
pub struct NetworkPolicyFirewall {
    allowlists: HashMap<String, HashSet<String>>,
    request_windows: HashMap<String, VecDeque<u64>>,
}

impl NetworkPolicyFirewall {
    pub fn new() -> Self {
        Self::default()
    }

    /// Authorizes `domain` (normalized lowercase) for outbound requests from `widget_id`.
    pub fn allow_domain(&mut self, widget_id: &str, domain: &str) {
        let normalized = domain.trim().trim_start_matches('.').to_ascii_lowercase();
        if !normalized.is_empty() {
            self.allowlists
                .entry(widget_id.to_string())
                .or_default()
                .insert(normalized);
        }
    }

    /// Verifies that `host` matches an allowlisted domain for `widget_id` and stays within
    /// `max_per_minute` requests inside the trailing 60,000 ms sliding window.
    pub fn check_rate_limited_request(
        &mut self,
        widget_id: &str,
        host: &str,
        now_ms: u64,
        max_per_minute: usize,
    ) -> std::result::Result<(), String> {
        let host_norm = host.trim().to_ascii_lowercase();
        let allowed = self
            .allowlists
            .get(widget_id)
            .map(|set| {
                set.iter().any(|allowed_domain| {
                    host_norm == *allowed_domain
                        || host_norm.ends_with(&format!(".{allowed_domain}"))
                })
            })
            .unwrap_or(false);

        if !allowed {
            return Err(format!(
                "Domain '{host}' is not on the allowlist for widget '{widget_id}'"
            ));
        }

        let window = self
            .request_windows
            .entry(widget_id.to_string())
            .or_default();
        while let Some(&ts) = window.front() {
            if now_ms.saturating_sub(ts) >= 60_000 {
                window.pop_front();
            } else {
                break;
            }
        }

        if window.len() >= max_per_minute {
            return Err(format!(
                "Rate limit exceeded for widget '{widget_id}': max {max_per_minute} req/min"
            ));
        }

        window.push_back(now_ms);
        Ok(())
    }
}
