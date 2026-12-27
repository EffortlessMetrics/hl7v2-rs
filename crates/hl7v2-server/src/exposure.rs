// SPDX-License-Identifier: AGPL-3.0-or-later

//! Network exposure and authentication policy classification.
//!
//! This module implements the pure, side-effect-free exposure policy for
//! `hl7v2-server` (ADR-013 Amendment / Issue #195). It classifies the effective
//! server configuration from bind address, API-key presence, CORS mode, and
//! explicit insecure-override state without reading process globals.

use std::net::SocketAddr;

use serde::{Deserialize, Serialize};

use crate::server::CorsAllowedOrigins;

/// Network reachability classification of a server bind address.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BindScope {
    /// Loopback-only address (`127.0.0.0/8`, `::1`, IPv4-mapped loopback, or `localhost:<port>`).
    Loopback,
    /// Unspecified all-interface bind (`0.0.0.0`, `::`, or IPv4-mapped unspecified).
    Unspecified,
    /// Any other explicit IP address or non-loopback hostname.
    External,
    /// Bind address could not be parsed as a valid `host:port` socket address.
    Invalid,
}

/// Startup policy decision for a server configuration.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ExposureDisposition {
    /// Configuration satisfies the exposure policy with no warnings.
    Allow,
    /// Configuration is permitted to start, with operator-visible security warnings.
    AllowWithWarnings,
    /// Configuration is rejected fail-closed at startup.
    Reject,
}

/// Machine-readable identifier for an exposure policy finding.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ExposureFindingCode {
    /// Loopback bind with no API key configured (permitted for local development).
    LoopbackUnauthenticated,
    /// Loopback bind with permissive `CorsAllowedOrigins::Any` (permitted for local development).
    LoopbackPermissiveCors,
    /// Externally reachable bind with no API key configured.
    ExternalUnauthenticated,
    /// Externally reachable bind with permissive `CorsAllowedOrigins::Any`.
    ExternalPermissiveCors,
    /// All-interface (`0.0.0.0` / `::`) bind warning about network controls and reverse-proxy TLS.
    UnspecifiedBind,
    /// API key matches a known weak documentation/example placeholder value.
    WeakApiKeyPlaceholder,
    /// Bind address is not a valid socket address.
    InvalidBindAddress,
}

/// A single diagnostic finding produced by [`evaluate_exposure_policy`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExposureFinding {
    /// Machine-readable finding code.
    pub code: ExposureFindingCode,
    /// Whether this finding blocks startup.
    pub blocking: bool,
    /// Human-readable description of the unsafe or noteworthy condition (never contains secrets).
    pub message: String,
    /// Actionable remediation guidance.
    pub remediation: String,
}

/// Full sanitized report produced by [`evaluate_exposure_policy`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExposurePolicyReport {
    /// Classified reachability of the configured bind address.
    pub bind_scope: BindScope,
    /// Whether a non-empty API key is configured.
    pub api_key_configured: bool,
    /// Whether CORS currently permits any origin.
    pub cors_permissive: bool,
    /// Whether `HL7V2_ALLOW_INSECURE_EXPOSURE` / `allow_insecure_exposure` is enabled.
    pub allow_insecure_exposure: bool,
    /// Effective startup disposition.
    pub disposition: ExposureDisposition,
    /// Ordered policy findings (warnings and blocking rejections).
    pub findings: Vec<ExposureFinding>,
}

impl ExposurePolicyReport {
    /// Returns `true` when startup must be rejected under this policy report.
    pub fn is_rejected(&self) -> bool {
        self.disposition == ExposureDisposition::Reject
    }

    /// Formats all blocking findings into a single startup error message without exposing secrets.
    pub fn rejection_summary(&self) -> Option<String> {
        let blocking: Vec<String> = self
            .findings
            .iter()
            .filter(|finding| finding.blocking)
            .map(|finding| format!("{} Remediation: {}", finding.message, finding.remediation))
            .collect();

        if blocking.is_empty() {
            None
        } else {
            Some(blocking.join("; "))
        }
    }
}

/// Normalize an optional API key, treating empty or whitespace-only values as absent.
pub fn normalize_api_key(api_key: Option<&str>) -> Option<&str> {
    api_key.filter(|key| !key.trim().is_empty())
}

/// Returns `true` when an API key matches a known weak documentation or example placeholder.
pub fn is_weak_api_key_placeholder(api_key: &str) -> bool {
    let normalized = api_key.trim().to_ascii_lowercase();
    if normalized.is_empty() {
        return false;
    }

    const EXACT_PLACEHOLDERS: &[&str] = &[
        "changeme",
        "change-me",
        "change_me",
        "replace-me",
        "replace_me",
        "placeholder",
        "your-secret-key",
        "your-secret-api-key",
        "your-secret-api-key-here",
        "your_secret_key",
        "your_secret_api_key",
        "your_secret_api_key_here",
    ];

    const PREFIX_PLACEHOLDERS: &[&str] = &[
        "change_me_",
        "change-me-",
        "replace_me_",
        "replace-me-",
        "replace_with_",
        "replace-with-",
        "generate_a_",
        "generate-a-",
    ];

    EXACT_PLACEHOLDERS.contains(&normalized.as_str())
        || PREFIX_PLACEHOLDERS
            .iter()
            .any(|prefix| normalized.starts_with(prefix))
}

/// Classify a bind address string into a [`BindScope`].
///
/// IPv4 and IPv6 socket literals (including IPv4-mapped IPv6 addresses) are
/// classified via canonical IP semantics. For hostname forms (`<host>:<port>`),
/// `localhost` (case-insensitive) is classified as [`BindScope::Loopback`], while
/// any other hostname is classified fail-closed as [`BindScope::External`] because
/// DNS resolution is not performed during policy classification.
pub fn classify_bind_scope(bind_address: &str) -> BindScope {
    let trimmed = bind_address.trim();
    if let Ok(addr) = trimmed.parse::<SocketAddr>() {
        let canonical = addr.ip().to_canonical();
        return if canonical.is_loopback() {
            BindScope::Loopback
        } else if canonical.is_unspecified() {
            BindScope::Unspecified
        } else {
            BindScope::External
        };
    }

    let Some((host, port)) = trimmed.rsplit_once(':') else {
        return BindScope::Invalid;
    };

    if host.is_empty()
        || port.is_empty()
        || port.parse::<u16>().is_err()
        || host.contains(char::is_whitespace)
        || host.contains('[')
        || host.contains(']')
        || host.contains(':')
    {
        return BindScope::Invalid;
    }

    if host.eq_ignore_ascii_case("localhost") {
        BindScope::Loopback
    } else {
        BindScope::External
    }
}

/// Evaluate the server exposure policy without reading environment variables or globals.
pub fn evaluate_exposure_policy(
    bind_address: &str,
    api_key: Option<&str>,
    cors_allowed_origins: &CorsAllowedOrigins,
    allow_insecure_exposure: bool,
) -> ExposurePolicyReport {
    let bind_scope = classify_bind_scope(bind_address);
    let effective_key = normalize_api_key(api_key);
    let api_key_configured = effective_key.is_some();
    let cors_permissive = matches!(cors_allowed_origins, CorsAllowedOrigins::Any);

    let mut findings = Vec::new();

    if effective_key.is_some_and(is_weak_api_key_placeholder) {
        findings.push(ExposureFinding {
            code: ExposureFindingCode::WeakApiKeyPlaceholder,
            blocking: true,
            message: "configured API key matches a known weak placeholder value".to_string(),
            remediation: "generate a unique secret key (for example, `openssl rand -base64 32`) and set HL7V2_API_KEY or server.api_key".to_string(),
        });
    }

    match bind_scope {
        BindScope::Invalid => {
            findings.push(ExposureFinding {
                code: ExposureFindingCode::InvalidBindAddress,
                blocking: true,
                message: format!("Invalid bind address: '{bind_address}' is not a valid host:port socket address"),
                remediation: "set BIND_ADDRESS (or server.host/server.port) to a valid socket address such as 127.0.0.1:8080 or 0.0.0.0:8080".to_string(),
            });
        }
        BindScope::Loopback => {
            if !api_key_configured {
                findings.push(ExposureFinding {
                    code: ExposureFindingCode::LoopbackUnauthenticated,
                    blocking: false,
                    message: format!(
                        "API key authentication is disabled on loopback bind ({bind_address}); /hl7/* and /metrics routes are accessible without credentials"
                    ),
                    remediation: "set HL7V2_API_KEY or server.api_key before exposing the server beyond loopback".to_string(),
                });
            }
            if cors_permissive {
                findings.push(ExposureFinding {
                    code: ExposureFindingCode::LoopbackPermissiveCors,
                    blocking: false,
                    message: "CORS allows any origin, method, and header on loopback bind"
                        .to_string(),
                    remediation: "set HL7V2_CORS_ALLOWED_ORIGINS to a comma-separated allowlist for browser clients".to_string(),
                });
            }
        }
        BindScope::Unspecified | BindScope::External => {
            if bind_scope == BindScope::Unspecified {
                findings.push(ExposureFinding {
                    code: ExposureFindingCode::UnspecifiedBind,
                    blocking: false,
                    message: format!(
                        "server is bound to all network interfaces ({bind_address}); restrict network exposure and terminate TLS at a trusted reverse proxy"
                    ),
                    remediation: "bind to a specific internal interface or loopback when possible, enforce network policy, and terminate HTTPS at a trusted reverse proxy (hl7v2-server does not terminate HTTP/gRPC TLS natively)".to_string(),
                });
            }

            if !api_key_configured {
                let blocking = !allow_insecure_exposure;
                let message = if blocking {
                    format!(
                        "refusing unauthenticated externally reachable bind ({bind_address}); /hl7/* and /metrics would be exposed without credentials"
                    )
                } else {
                    format!(
                        "externally reachable bind ({bind_address}) has API key authentication disabled because allow_insecure_exposure is enabled; /hl7/* and /metrics are publicly accessible"
                    )
                };
                findings.push(ExposureFinding {
                    code: ExposureFindingCode::ExternalUnauthenticated,
                    blocking,
                    message,
                    remediation: "configure a non-empty HL7V2_API_KEY (or server.api_key), bind to loopback (127.0.0.1:8080 or [::1]:8080), or explicitly opt in with HL7V2_ALLOW_INSECURE_EXPOSURE=true only behind trusted network controls".to_string(),
                });
            }

            if cors_permissive {
                let blocking = !allow_insecure_exposure;
                let message = if blocking {
                    format!(
                        "refusing permissive CORS policy (any origin) on externally reachable bind ({bind_address})"
                    )
                } else {
                    format!(
                        "externally reachable bind ({bind_address}) allows any CORS origin, method, and header because allow_insecure_exposure is enabled"
                    )
                };
                findings.push(ExposureFinding {
                    code: ExposureFindingCode::ExternalPermissiveCors,
                    blocking,
                    message,
                    remediation: "set HL7V2_CORS_ALLOWED_ORIGINS to an explicit comma-separated origin allowlist (for example, https://app.example), bind to loopback, or explicitly opt in with HL7V2_ALLOW_INSECURE_EXPOSURE=true".to_string(),
                });
            }
        }
    }

    let disposition = if findings.iter().any(|finding| finding.blocking) {
        ExposureDisposition::Reject
    } else if !findings.is_empty() {
        ExposureDisposition::AllowWithWarnings
    } else {
        ExposureDisposition::Allow
    };

    ExposurePolicyReport {
        bind_scope,
        api_key_configured,
        cors_permissive,
        allow_insecure_exposure,
        disposition,
        findings,
    }
}
