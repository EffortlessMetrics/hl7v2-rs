// SPDX-License-Identifier: AGPL-3.0-or-later

//! Table-driven exposure policy, route authentication matrix, and startup diagnostic tests
//! for Issue #195 / ADR-013 Amendment.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Instant;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use hl7v2_server::{
    AppState, BindScope, CorsAllowedOrigins, ExposureDisposition, ExposureFindingCode, Server,
    ServerConfig, build_router, classify_bind_scope, evaluate_exposure_policy,
};
use http_body_util::BodyExt;
use tower::ServiceExt;

const SAMPLE_PARSE_BODY: &str = r#"{"message":"MSH|^~\\&|SEND|FAC|RECV|FAC|202605030101||ADT^A01|CTRL1|P|2.5\r","mllp_framed":false}"#;

#[test]
fn exposure_policy_table_driven_matrix() {
    struct Case {
        name: &'static str,
        bind_address: &'static str,
        api_key: Option<&'static str>,
        cors_origins: CorsAllowedOrigins,
        allow_insecure_exposure: bool,
        expected_scope: BindScope,
        expected_api_key_configured: bool,
        expected_disposition: ExposureDisposition,
        expected_codes: &'static [ExposureFindingCode],
    }

    let explicit_cors = || CorsAllowedOrigins::list(["https://app.example"]);
    let valid_key = Some("generated-non-placeholder-key-9f3a2c");

    let cases = [
        // Loopback IPv4
        Case {
            name: "ipv4 loopback + no key + cors any",
            bind_address: "127.0.0.1:8080",
            api_key: None,
            cors_origins: CorsAllowedOrigins::Any,
            allow_insecure_exposure: false,
            expected_scope: BindScope::Loopback,
            expected_api_key_configured: false,
            expected_disposition: ExposureDisposition::AllowWithWarnings,
            expected_codes: &[
                ExposureFindingCode::LoopbackUnauthenticated,
                ExposureFindingCode::LoopbackPermissiveCors,
            ],
        },
        Case {
            name: "ipv4 loopback + no key + cors list",
            bind_address: "127.0.0.1:8080",
            api_key: None,
            cors_origins: explicit_cors(),
            allow_insecure_exposure: false,
            expected_scope: BindScope::Loopback,
            expected_api_key_configured: false,
            expected_disposition: ExposureDisposition::AllowWithWarnings,
            expected_codes: &[ExposureFindingCode::LoopbackUnauthenticated],
        },
        Case {
            name: "ipv4 loopback + key + cors any",
            bind_address: "127.0.0.1:8080",
            api_key: valid_key,
            cors_origins: CorsAllowedOrigins::Any,
            allow_insecure_exposure: false,
            expected_scope: BindScope::Loopback,
            expected_api_key_configured: true,
            expected_disposition: ExposureDisposition::AllowWithWarnings,
            expected_codes: &[ExposureFindingCode::LoopbackPermissiveCors],
        },
        Case {
            name: "ipv4 loopback + key + cors list",
            bind_address: "127.0.0.1:8080",
            api_key: valid_key,
            cors_origins: explicit_cors(),
            allow_insecure_exposure: false,
            expected_scope: BindScope::Loopback,
            expected_api_key_configured: true,
            expected_disposition: ExposureDisposition::Allow,
            expected_codes: &[],
        },
        // Loopback IPv6 & localhost & IPv4-mapped IPv6
        Case {
            name: "ipv6 loopback + no key + cors any",
            bind_address: "[::1]:8080",
            api_key: None,
            cors_origins: CorsAllowedOrigins::Any,
            allow_insecure_exposure: false,
            expected_scope: BindScope::Loopback,
            expected_api_key_configured: false,
            expected_disposition: ExposureDisposition::AllowWithWarnings,
            expected_codes: &[
                ExposureFindingCode::LoopbackUnauthenticated,
                ExposureFindingCode::LoopbackPermissiveCors,
            ],
        },
        Case {
            name: "ipv6 loopback + key + cors list",
            bind_address: "[::1]:8080",
            api_key: valid_key,
            cors_origins: explicit_cors(),
            allow_insecure_exposure: false,
            expected_scope: BindScope::Loopback,
            expected_api_key_configured: true,
            expected_disposition: ExposureDisposition::Allow,
            expected_codes: &[],
        },
        Case {
            name: "localhost hostname rejected as invalid numeric socket address",
            bind_address: "localhost:8080",
            api_key: None,
            cors_origins: explicit_cors(),
            allow_insecure_exposure: false,
            expected_scope: BindScope::Invalid,
            expected_api_key_configured: false,
            expected_disposition: ExposureDisposition::Reject,
            expected_codes: &[ExposureFindingCode::InvalidBindAddress],
        },
        Case {
            name: "ipv4-mapped ipv6 loopback + key + cors list",
            bind_address: "[::ffff:127.0.0.1]:8080",
            api_key: valid_key,
            cors_origins: explicit_cors(),
            allow_insecure_exposure: false,
            expected_scope: BindScope::Loopback,
            expected_api_key_configured: true,
            expected_disposition: ExposureDisposition::Allow,
            expected_codes: &[],
        },
        // IPv4 unspecified
        Case {
            name: "ipv4 unspecified + no key + cors any",
            bind_address: "0.0.0.0:8080",
            api_key: None,
            cors_origins: CorsAllowedOrigins::Any,
            allow_insecure_exposure: false,
            expected_scope: BindScope::Unspecified,
            expected_api_key_configured: false,
            expected_disposition: ExposureDisposition::Reject,
            expected_codes: &[
                ExposureFindingCode::UnspecifiedBind,
                ExposureFindingCode::ExternalUnauthenticated,
                ExposureFindingCode::ExternalPermissiveCors,
            ],
        },
        Case {
            name: "ipv4 unspecified + no key + cors list",
            bind_address: "0.0.0.0:8080",
            api_key: None,
            cors_origins: explicit_cors(),
            allow_insecure_exposure: false,
            expected_scope: BindScope::Unspecified,
            expected_api_key_configured: false,
            expected_disposition: ExposureDisposition::Reject,
            expected_codes: &[
                ExposureFindingCode::UnspecifiedBind,
                ExposureFindingCode::ExternalUnauthenticated,
            ],
        },
        Case {
            name: "ipv4 unspecified + key + cors any",
            bind_address: "0.0.0.0:8080",
            api_key: valid_key,
            cors_origins: CorsAllowedOrigins::Any,
            allow_insecure_exposure: false,
            expected_scope: BindScope::Unspecified,
            expected_api_key_configured: true,
            expected_disposition: ExposureDisposition::Reject,
            expected_codes: &[
                ExposureFindingCode::UnspecifiedBind,
                ExposureFindingCode::ExternalPermissiveCors,
            ],
        },
        Case {
            name: "ipv4 unspecified + key + cors list",
            bind_address: "0.0.0.0:8080",
            api_key: valid_key,
            cors_origins: explicit_cors(),
            allow_insecure_exposure: false,
            expected_scope: BindScope::Unspecified,
            expected_api_key_configured: true,
            expected_disposition: ExposureDisposition::AllowWithWarnings,
            expected_codes: &[ExposureFindingCode::UnspecifiedBind],
        },
        // IPv6 unspecified
        Case {
            name: "ipv6 unspecified + no key + cors any",
            bind_address: "[::]:8080",
            api_key: None,
            cors_origins: CorsAllowedOrigins::Any,
            allow_insecure_exposure: false,
            expected_scope: BindScope::Unspecified,
            expected_api_key_configured: false,
            expected_disposition: ExposureDisposition::Reject,
            expected_codes: &[
                ExposureFindingCode::UnspecifiedBind,
                ExposureFindingCode::ExternalUnauthenticated,
                ExposureFindingCode::ExternalPermissiveCors,
            ],
        },
        Case {
            name: "ipv6 unspecified + no key + cors list",
            bind_address: "[::]:8080",
            api_key: None,
            cors_origins: explicit_cors(),
            allow_insecure_exposure: false,
            expected_scope: BindScope::Unspecified,
            expected_api_key_configured: false,
            expected_disposition: ExposureDisposition::Reject,
            expected_codes: &[
                ExposureFindingCode::UnspecifiedBind,
                ExposureFindingCode::ExternalUnauthenticated,
            ],
        },
        Case {
            name: "ipv6 unspecified + key + cors any",
            bind_address: "[::]:8080",
            api_key: valid_key,
            cors_origins: CorsAllowedOrigins::Any,
            allow_insecure_exposure: false,
            expected_scope: BindScope::Unspecified,
            expected_api_key_configured: true,
            expected_disposition: ExposureDisposition::Reject,
            expected_codes: &[
                ExposureFindingCode::UnspecifiedBind,
                ExposureFindingCode::ExternalPermissiveCors,
            ],
        },
        Case {
            name: "ipv6 unspecified + key + cors list",
            bind_address: "[::]:8080",
            api_key: valid_key,
            cors_origins: explicit_cors(),
            allow_insecure_exposure: false,
            expected_scope: BindScope::Unspecified,
            expected_api_key_configured: true,
            expected_disposition: ExposureDisposition::AllowWithWarnings,
            expected_codes: &[ExposureFindingCode::UnspecifiedBind],
        },
        // External IPv4 and IPv6 addresses
        Case {
            name: "external ipv4 + no key + cors any",
            bind_address: "192.0.2.10:8080",
            api_key: None,
            cors_origins: CorsAllowedOrigins::Any,
            allow_insecure_exposure: false,
            expected_scope: BindScope::External,
            expected_api_key_configured: false,
            expected_disposition: ExposureDisposition::Reject,
            expected_codes: &[
                ExposureFindingCode::ExternalUnauthenticated,
                ExposureFindingCode::ExternalPermissiveCors,
            ],
        },
        Case {
            name: "external ipv4 + no key + cors list",
            bind_address: "192.0.2.10:8080",
            api_key: None,
            cors_origins: explicit_cors(),
            allow_insecure_exposure: false,
            expected_scope: BindScope::External,
            expected_api_key_configured: false,
            expected_disposition: ExposureDisposition::Reject,
            expected_codes: &[ExposureFindingCode::ExternalUnauthenticated],
        },
        Case {
            name: "external ipv4 + key + cors any",
            bind_address: "192.0.2.10:8080",
            api_key: valid_key,
            cors_origins: CorsAllowedOrigins::Any,
            allow_insecure_exposure: false,
            expected_scope: BindScope::External,
            expected_api_key_configured: true,
            expected_disposition: ExposureDisposition::Reject,
            expected_codes: &[ExposureFindingCode::ExternalPermissiveCors],
        },
        Case {
            name: "external ipv4 + key + cors list",
            bind_address: "192.0.2.10:8080",
            api_key: valid_key,
            cors_origins: explicit_cors(),
            allow_insecure_exposure: false,
            expected_scope: BindScope::External,
            expected_api_key_configured: true,
            expected_disposition: ExposureDisposition::Allow,
            expected_codes: &[],
        },
        Case {
            name: "external ipv6 + no key + cors list",
            bind_address: "[2001:db8::1]:8080",
            api_key: None,
            cors_origins: explicit_cors(),
            allow_insecure_exposure: false,
            expected_scope: BindScope::External,
            expected_api_key_configured: false,
            expected_disposition: ExposureDisposition::Reject,
            expected_codes: &[ExposureFindingCode::ExternalUnauthenticated],
        },
        Case {
            name: "external ipv6 + key + cors list",
            bind_address: "[2001:db8::1]:8080",
            api_key: valid_key,
            cors_origins: explicit_cors(),
            allow_insecure_exposure: false,
            expected_scope: BindScope::External,
            expected_api_key_configured: true,
            expected_disposition: ExposureDisposition::Allow,
            expected_codes: &[],
        },
        // Non-numeric hostnames are rejected as invalid bind addresses (matching SocketAddr binding)
        Case {
            name: "hostname rejected as invalid numeric socket address",
            bind_address: "api.internal:8080",
            api_key: None,
            cors_origins: explicit_cors(),
            allow_insecure_exposure: false,
            expected_scope: BindScope::Invalid,
            expected_api_key_configured: false,
            expected_disposition: ExposureDisposition::Reject,
            expected_codes: &[ExposureFindingCode::InvalidBindAddress],
        },
        // Empty and whitespace-only API keys treated as absent (cannot bypass fail-closed)
        Case {
            name: "external ipv4 + empty key + cors list",
            bind_address: "192.0.2.10:8080",
            api_key: Some(""),
            cors_origins: explicit_cors(),
            allow_insecure_exposure: false,
            expected_scope: BindScope::External,
            expected_api_key_configured: false,
            expected_disposition: ExposureDisposition::Reject,
            expected_codes: &[ExposureFindingCode::ExternalUnauthenticated],
        },
        Case {
            name: "ipv4 unspecified + whitespace-only key + cors list",
            bind_address: "0.0.0.0:8080",
            api_key: Some("   \t\n "),
            cors_origins: explicit_cors(),
            allow_insecure_exposure: false,
            expected_scope: BindScope::Unspecified,
            expected_api_key_configured: false,
            expected_disposition: ExposureDisposition::Reject,
            expected_codes: &[
                ExposureFindingCode::UnspecifiedBind,
                ExposureFindingCode::ExternalUnauthenticated,
            ],
        },
        // Explicit insecure override allows external unauthenticated / permissive CORS with warnings
        Case {
            name: "ipv4 unspecified + no key + cors any + explicit insecure override",
            bind_address: "0.0.0.0:8080",
            api_key: None,
            cors_origins: CorsAllowedOrigins::Any,
            allow_insecure_exposure: true,
            expected_scope: BindScope::Unspecified,
            expected_api_key_configured: false,
            expected_disposition: ExposureDisposition::AllowWithWarnings,
            expected_codes: &[
                ExposureFindingCode::UnspecifiedBind,
                ExposureFindingCode::ExternalUnauthenticated,
                ExposureFindingCode::ExternalPermissiveCors,
            ],
        },
        // Weak placeholder API keys are always rejected, even on loopback or with insecure override
        Case {
            name: "loopback + weak placeholder key + cors list",
            bind_address: "127.0.0.1:8080",
            api_key: Some("CHANGE_ME_TO_A_SECURE_RANDOM_STRING"),
            cors_origins: explicit_cors(),
            allow_insecure_exposure: false,
            expected_scope: BindScope::Loopback,
            expected_api_key_configured: true,
            expected_disposition: ExposureDisposition::Reject,
            expected_codes: &[ExposureFindingCode::WeakApiKeyPlaceholder],
        },
        Case {
            name: "external + weak placeholder key + insecure override still rejected",
            bind_address: "0.0.0.0:8080",
            api_key: Some("your-secret-api-key-here"),
            cors_origins: explicit_cors(),
            allow_insecure_exposure: true,
            expected_scope: BindScope::Unspecified,
            expected_api_key_configured: true,
            expected_disposition: ExposureDisposition::Reject,
            expected_codes: &[
                ExposureFindingCode::WeakApiKeyPlaceholder,
                ExposureFindingCode::UnspecifiedBind,
            ],
        },
    ];

    for case in cases {
        let report = evaluate_exposure_policy(
            case.bind_address,
            case.api_key,
            &case.cors_origins,
            case.allow_insecure_exposure,
        );

        assert_eq!(
            report.bind_scope, case.expected_scope,
            "case '{}' bind_scope mismatch",
            case.name
        );
        assert_eq!(
            report.api_key_configured, case.expected_api_key_configured,
            "case '{}' api_key_configured mismatch",
            case.name
        );
        assert_eq!(
            report.disposition, case.expected_disposition,
            "case '{}' disposition mismatch (findings: {:?})",
            case.name, report.findings
        );

        let actual_codes: Vec<ExposureFindingCode> =
            report.findings.iter().map(|f| f.code).collect();
        assert_eq!(
            actual_codes.as_slice(),
            case.expected_codes,
            "case '{}' finding codes mismatch",
            case.name
        );

        // Verify no finding leaks the API key value.
        if let Some(key) = case.api_key.filter(|k| !k.trim().is_empty()) {
            for finding in &report.findings {
                assert!(
                    !finding.message.contains(key) && !finding.remediation.contains(key),
                    "case '{}' leaked API key in finding",
                    case.name
                );
            }
        }
    }
}

#[test]
fn classify_bind_scope_handles_ipv4_mapped_and_invalid_addresses() {
    assert_eq!(
        classify_bind_scope("[::ffff:0.0.0.0]:8080"),
        BindScope::Unspecified
    );
    assert_eq!(
        classify_bind_scope("[::ffff:127.0.0.1]:8080"),
        BindScope::Loopback
    );
    assert_eq!(
        classify_bind_scope("[::ffff:192.0.2.1]:8080"),
        BindScope::External
    );
    assert_eq!(classify_bind_scope("not-an-address"), BindScope::Invalid);
    assert_eq!(
        classify_bind_scope("not-a-bind-address:50051"),
        BindScope::Invalid
    );
    assert_eq!(classify_bind_scope("localhost:8080"), BindScope::Invalid);
    assert_eq!(classify_bind_scope("127.0.0.1"), BindScope::Invalid);
    assert_eq!(classify_bind_scope("[::1]:notaport"), BindScope::Invalid);
}

#[test]
fn server_new_rejects_external_bind_with_empty_or_missing_key_and_reports_remediation()
-> Result<(), Box<dyn std::error::Error>> {
    let config = ServerConfig {
        bind_address: "0.0.0.0:8080".to_string(),
        api_key: Some("   ".to_string()),
        cors_allowed_origins: CorsAllowedOrigins::list(["https://app.example"]),
        ..ServerConfig::default()
    };

    let Err(err) = Server::new(config) else {
        return Err("external bind with whitespace-only API key must be rejected".into());
    };
    let message = err.to_string();
    if !message.contains("unauthenticated externally reachable bind") {
        return Err(format!("expected unsafe condition in error, got: {message}").into());
    }
    if !message.contains("HL7V2_API_KEY") || !message.contains("HL7V2_ALLOW_INSECURE_EXPOSURE") {
        return Err(format!("expected actionable remediation in error, got: {message}").into());
    }
    Ok(())
}

#[test]
fn server_new_rejects_weak_placeholder_without_printing_secret()
-> Result<(), Box<dyn std::error::Error>> {
    let placeholder = "CHANGE_ME_TO_A_SECURE_RANDOM_STRING";
    let config = ServerConfig {
        bind_address: "127.0.0.1:8080".to_string(),
        api_key: Some(placeholder.to_string()),
        cors_allowed_origins: CorsAllowedOrigins::list(["https://app.example"]),
        ..ServerConfig::default()
    };

    let Err(err) = Server::new(config) else {
        return Err("weak placeholder API key must be rejected".into());
    };
    let message = err.to_string();
    if !message.contains("placeholder") {
        return Err(format!("expected placeholder diagnostic, got: {message}").into());
    }
    if message.contains(placeholder) {
        return Err("error message must not echo the API key value".into());
    }
    Ok(())
}

#[test]
fn binary_startup_rejects_external_unauthenticated_and_print_config_diagnoses_it()
-> Result<(), Box<dyn std::error::Error>> {
    // 1. --print-config succeeds and reports sanitized exposure_policy with disposition = reject
    let print_output = assert_cmd::Command::cargo_bin("hl7v2-server")?
        .arg("--print-config")
        .env("BIND_ADDRESS", "0.0.0.0:8080")
        .env("HL7V2_API_KEY", "   ")
        .env_remove("HL7V2_CORS_ALLOWED_ORIGINS")
        .env_remove("HL7V2_ALLOW_INSECURE_EXPOSURE")
        .env_remove("HL7V2_CONFIG")
        .output()?;

    if !print_output.status.success() {
        return Err(format!(
            "--print-config should succeed for diagnostics, stderr: {}",
            String::from_utf8_lossy(&print_output.stderr)
        )
        .into());
    }
    let printed: serde_json::Value = serde_json::from_slice(&print_output.stdout)?;
    if printed
        .get("api_key_configured")
        .and_then(serde_json::Value::as_bool)
        != Some(false)
    {
        return Err("expected api_key_configured == false for whitespace-only key".into());
    }
    let policy = printed
        .get("exposure_policy")
        .ok_or("missing exposure_policy in --print-config output")?;
    if policy.get("bind_scope").and_then(serde_json::Value::as_str) != Some("unspecified") {
        return Err("expected exposure_policy.bind_scope == unspecified".into());
    }
    if policy
        .get("disposition")
        .and_then(serde_json::Value::as_str)
        != Some("reject")
    {
        return Err("expected exposure_policy.disposition == reject".into());
    }

    // 2. Normal startup fails closed and prints exact unsafe condition + remediation
    let start_output = assert_cmd::Command::cargo_bin("hl7v2-server")?
        .env("BIND_ADDRESS", "0.0.0.0:8080")
        .env("HL7V2_API_KEY", "")
        .env_remove("HL7V2_CORS_ALLOWED_ORIGINS")
        .env_remove("HL7V2_ALLOW_INSECURE_EXPOSURE")
        .env_remove("HL7V2_CONFIG")
        .output()?;

    if start_output.status.success() {
        return Err(
            "server startup must fail closed for external bind without API key or CORS allowlist"
                .into(),
        );
    }
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&start_output.stdout),
        String::from_utf8_lossy(&start_output.stderr)
    );
    if !(combined.contains("unauthenticated externally reachable bind")
        && combined.contains("permissive CORS policy")
        && combined.contains("HL7V2_API_KEY")
        && combined.contains("HL7V2_CORS_ALLOWED_ORIGINS"))
    {
        return Err(format!(
            "startup failure should name unsafe conditions and remediation, got:\n{combined}"
        )
        .into());
    }

    Ok(())
}

fn router_for_auth_matrix(api_key: Option<&str>) -> axum::Router {
    let metrics_handle = hl7v2_server::metrics::init_metrics_recorder();
    let state = Arc::new(AppState {
        start_time: Instant::now(),
        metrics_handle: Arc::new(metrics_handle),
        api_key: api_key.map(str::to_string),
        max_message_size: ServerConfig::default().max_message_size,
        cors_allowed_origins: CorsAllowedOrigins::list(["https://app.example"]),
        readiness_checks: ServerConfig::default().readiness_checks(),
        bundle_output_root: None,
        ack_policy: Default::default(),
        quarantine: Default::default(),
    });
    build_router(state)
}

async fn send_request(
    app: axum::Router,
    method: &str,
    uri: &str,
    api_key: Option<&str>,
    body: Option<&str>,
) -> Result<(StatusCode, String), Box<dyn std::error::Error>> {
    let mut builder = Request::builder()
        .extension(axum::extract::ConnectInfo(SocketAddr::from((
            [127, 0, 0, 1],
            8080,
        ))))
        .method(method)
        .uri(uri);

    if let Some(key) = api_key {
        builder = builder.header("X-API-Key", key);
    }

    let request = if let Some(payload) = body {
        builder
            .header("Content-Type", "application/json")
            .body(Body::from(payload.to_string()))?
    } else {
        builder.body(Body::empty())?
    };

    let response = app.oneshot(request).await?;
    let status = response.status();
    let bytes = response.into_body().collect().await?.to_bytes();
    Ok((status, String::from_utf8_lossy(&bytes).into_owned()))
}

#[tokio::test]
async fn route_authentication_matrix_keyed_and_unkeyed() -> Result<(), Box<dyn std::error::Error>> {
    let secret = "matrix-auth-secret-key-8d1e4b";

    // Unkeyed configuration (loopback dev): all routes accessible without X-API-Key
    let unkeyed = router_for_auth_matrix(None);
    if send_request(
        unkeyed.clone(),
        "POST",
        "/hl7/parse",
        None,
        Some(SAMPLE_PARSE_BODY),
    )
    .await?
    .0 != StatusCode::OK
    {
        return Err("unkeyed /hl7/parse should return 200 OK".into());
    }
    if send_request(unkeyed.clone(), "GET", "/metrics", None, None)
        .await?
        .0
        != StatusCode::OK
    {
        return Err("unkeyed /metrics should return 200 OK".into());
    }
    if send_request(unkeyed.clone(), "GET", "/health", None, None)
        .await?
        .0
        != StatusCode::OK
    {
        return Err("unkeyed /health should return 200 OK".into());
    }
    if send_request(unkeyed.clone(), "GET", "/ready", None, None)
        .await?
        .0
        != StatusCode::OK
    {
        return Err("unkeyed /ready should return 200 OK".into());
    }
    if send_request(unkeyed.clone(), "GET", "/api/openapi.yaml", None, None)
        .await?
        .0
        != StatusCode::OK
    {
        return Err("unkeyed /api/openapi.yaml should return 200 OK".into());
    }
    let (docs_status, _) = send_request(unkeyed, "GET", "/api/docs/", None, None).await?;
    if !(docs_status == StatusCode::OK || docs_status.is_redirection()) {
        return Err(
            format!("expected /api/docs/ to be public in unkeyed mode, got {docs_status}").into(),
        );
    }

    // Keyed configuration:
    // - /hl7/* and /metrics require valid X-API-Key (reject missing and invalid)
    // - /health, /ready, /api/openapi.yaml, and /api/docs remain public by design and leak no secrets
    let keyed = router_for_auth_matrix(Some(secret));

    if send_request(
        keyed.clone(),
        "POST",
        "/hl7/parse",
        None,
        Some(SAMPLE_PARSE_BODY),
    )
    .await?
    .0 != StatusCode::UNAUTHORIZED
    {
        return Err("keyed /hl7/parse without key must return 401".into());
    }
    if send_request(
        keyed.clone(),
        "POST",
        "/hl7/parse",
        Some("wrong-key"),
        Some(SAMPLE_PARSE_BODY),
    )
    .await?
    .0 != StatusCode::UNAUTHORIZED
    {
        return Err("keyed /hl7/parse with invalid key must return 401".into());
    }
    if send_request(
        keyed.clone(),
        "POST",
        "/hl7/parse",
        Some(secret),
        Some(SAMPLE_PARSE_BODY),
    )
    .await?
    .0 != StatusCode::OK
    {
        return Err("keyed /hl7/parse with valid key must return 200".into());
    }

    if send_request(keyed.clone(), "GET", "/metrics", None, None)
        .await?
        .0
        != StatusCode::UNAUTHORIZED
    {
        return Err("keyed /metrics without key must return 401".into());
    }
    if send_request(keyed.clone(), "GET", "/metrics", Some("wrong-key"), None)
        .await?
        .0
        != StatusCode::UNAUTHORIZED
    {
        return Err("keyed /metrics with invalid key must return 401".into());
    }
    if send_request(keyed.clone(), "GET", "/metrics", Some(secret), None)
        .await?
        .0
        != StatusCode::OK
    {
        return Err("keyed /metrics with valid key must return 200".into());
    }

    let (health_status, health_body) =
        send_request(keyed.clone(), "GET", "/health", None, None).await?;
    if health_status != StatusCode::OK || health_body.contains(secret) {
        return Err("keyed /health must remain public and leak no secrets".into());
    }

    let (ready_status, ready_body) =
        send_request(keyed.clone(), "GET", "/ready", None, None).await?;
    if ready_status != StatusCode::OK || ready_body.contains(secret) {
        return Err("keyed /ready must remain public and leak no secrets".into());
    }

    let (openapi_status, openapi_body) =
        send_request(keyed.clone(), "GET", "/api/openapi.yaml", None, None).await?;
    if openapi_status != StatusCode::OK
        || !openapi_body.contains("openapi:")
        || openapi_body.contains(secret)
    {
        return Err(
            "keyed /api/openapi.yaml must remain public static YAML and leak no secrets".into(),
        );
    }

    let (docs_status, docs_body) = send_request(keyed, "GET", "/api/docs/", None, None).await?;
    if !(docs_status == StatusCode::OK || docs_status.is_redirection())
        || docs_body.contains(secret)
    {
        return Err(format!(
            "expected /api/docs/ to be public and leak no secrets in keyed mode, got {docs_status}"
        )
        .into());
    }

    Ok(())
}
