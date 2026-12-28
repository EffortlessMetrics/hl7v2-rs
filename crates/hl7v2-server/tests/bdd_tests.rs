// SPDX-License-Identifier: AGPL-3.0-or-later

//! BDD tests for `hl7v2-server` driven directly by `gherkin`.
//!
//! Run with: `cargo test -p hl7v2-server --test bdd_tests`

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode},
};
use gherkin::{Feature, GherkinEnv, Step, StepType};
use http_body_util::BodyExt;
use tower::ServiceExt;

type TestResult<T = ()> = Result<T, String>;

/// Helper to send a request and capture status + Content-Type + body.
async fn send(
    router: Router,
    request: Request<Body>,
) -> TestResult<(StatusCode, Option<String>, String)> {
    let response = router
        .oneshot(request)
        .await
        .map_err(|err| format!("router oneshot failed: {err}"))?;
    let status = response.status();
    let content_type = response
        .headers()
        .get(axum::http::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let body = response
        .into_body()
        .collect()
        .await
        .map_err(|err| format!("failed to collect response body: {err}"))?
        .to_bytes();
    let body_text = String::from_utf8(body.to_vec())
        .map_err(|err| format!("response body was not valid UTF-8: {err}"))?;
    Ok((status, content_type, body_text))
}

fn connect_info() -> axum::extract::ConnectInfo<std::net::SocketAddr> {
    axum::extract::ConnectInfo(std::net::SocketAddr::from(([127, 0, 0, 1], 8080)))
}

#[derive(Debug, Default)]
struct ServerWorld {
    api_key: Option<String>,
    request_body: Option<String>,
    raw_body: Option<String>,
    response_status: Option<u16>,
    response_content_type: Option<String>,
    response_body: Option<String>,
}

impl ServerWorld {
    fn create_router(&self) -> Router {
        let metrics_handle = hl7v2_server::metrics::init_metrics_recorder();
        let state = Arc::new(hl7v2_server::server::AppState {
            start_time: Instant::now(),
            metrics_handle: Arc::new(metrics_handle),
            api_key: self.api_key.clone(),
            max_message_size: hl7v2_server::ServerConfig::default().max_message_size,
            cors_allowed_origins: Default::default(),
            readiness_checks: hl7v2_server::ServerConfig::default().readiness_checks(),
            bundle_output_root: None,
            ack_policy: Default::default(),
            quarantine: Default::default(),
        });
        hl7v2_server::routes::build_router(state)
    }

    async fn run_step(&mut self, step: &Step) -> TestResult {
        match step.ty {
            StepType::Given => self.run_given(step.value.trim()),
            StepType::When => self.run_when(step.value.trim()).await,
            StepType::Then => self.run_then(step.value.trim()),
        }
    }

    fn run_given(&mut self, text: &str) -> TestResult {
        if text == "the test server is running" {
            self.api_key = None;
            return Ok(());
        }
        if let Some(key) =
            match_single_quoted(text, "the test server is running with API key \"", "\"")
        {
            self.api_key = Some(key.to_string());
            return Ok(());
        }
        if text == "a valid HL7 ADT^A01 message payload" {
            let msg = "MSH|^~\\&|SendingApp|SendingFac|ReceivingApp|ReceivingFac|20231119120000||ADT^A01|MSG001|P|2.5\rPID|1||MRN123^^^Facility^MR||Doe^John^A||19800101|M\r";
            let body = serde_json::json!({
                "message": msg,
                "mllp_framed": false,
                "options": { "include_json": true }
            });
            self.request_body = Some(
                serde_json::to_string(&body)
                    .map_err(|err| format!("json serialize error: {err}"))?,
            );
            return Ok(());
        }
        if text == "a valid HL7 ORU^R01 message payload" {
            let msg = "MSH|^~\\&|LabSys|Lab|LIS|Hospital|20231119140000||ORU^R01|MSG003|P|2.5\rPID|1||MRN789^^^Lab^MR||Patient^Test||19850610|M\rOBR|1|ORD123|FIL456|CBC^Complete Blood Count\rOBX|1|NM|WBC^White Blood Count||7.5|10^9/L\r";
            let body = serde_json::json!({
                "message": msg,
                "mllp_framed": false,
                "options": { "include_json": true }
            });
            self.request_body = Some(
                serde_json::to_string(&body)
                    .map_err(|err| format!("json serialize error: {err}"))?,
            );
            return Ok(());
        }
        if text == "a malformed HL7 message payload" {
            let body = serde_json::json!({
                "message": "This is not a valid HL7 message",
                "mllp_framed": false
            });
            self.request_body = Some(
                serde_json::to_string(&body)
                    .map_err(|err| format!("json serialize error: {err}"))?,
            );
            return Ok(());
        }
        if text == "an invalid JSON payload" {
            self.raw_body = Some("not valid json".to_string());
            return Ok(());
        }
        if text == "a valid HL7 ADT^A01 message payload with profile" {
            let msg = "MSH|^~\\&|SendingApp|SendingFac|ReceivingApp|ReceivingFac|20231119120000||ADT^A01|MSG001|P|2.5\rPID|1||MRN123^^^Facility^MR||Doe^John^A||19800101|M\r";
            let profile = r#"
message_structure: "ADT_A01"
version: "2.5"
segments:
  - id: "MSH"
    required: true
  - id: "PID"
    required: true
constraints:
  - path: "PID.3"
    required: true
"#;
            let body = serde_json::json!({
                "message": msg,
                "profile": profile,
                "mllp_framed": false
            });
            self.request_body = Some(
                serde_json::to_string(&body)
                    .map_err(|err| format!("json serialize error: {err}"))?,
            );
            return Ok(());
        }

        Err(format!("unrecognized Given step: {text}"))
    }

    async fn run_when(&mut self, text: &str) -> TestResult {
        if let Some(uri) = match_single_quoted(text, "I send GET request to \"", "\"") {
            let router = self.create_router();
            let request = Request::builder()
                .extension(connect_info())
                .uri(uri)
                .body(Body::empty())
                .map_err(|err| format!("failed to build GET request: {err}"))?;
            let (status, content_type, body) = send(router, request).await?;
            self.response_status = Some(status.as_u16());
            self.response_content_type = content_type;
            self.response_body = Some(body);
            return Ok(());
        }
        if let Some(uri) = match_single_quoted(text, "I POST the message to \"", "\"")
            .or_else(|| match_single_quoted(text, "I POST to \"", "\""))
            .or_else(|| match_single_quoted(text, "I POST without credentials to \"", "\""))
        {
            let router = self.create_router();
            let body_content = self.request_body.clone().unwrap_or_default();
            let request = Request::builder()
                .extension(connect_info())
                .uri(uri)
                .method("POST")
                .header("Content-Type", "application/json")
                .body(Body::from(body_content))
                .map_err(|err| format!("failed to build POST request: {err}"))?;
            let (status, content_type, body) = send(router, request).await?;
            self.response_status = Some(status.as_u16());
            self.response_content_type = content_type;
            self.response_body = Some(body);
            return Ok(());
        }
        if let Some(uri) = match_single_quoted(text, "I POST raw body to \"", "\"") {
            let router = self.create_router();
            let body_content = self
                .raw_body
                .clone()
                .or_else(|| self.request_body.clone())
                .unwrap_or_default();
            let request = Request::builder()
                .extension(connect_info())
                .uri(uri)
                .method("POST")
                .header("Content-Type", "application/json")
                .body(Body::from(body_content))
                .map_err(|err| format!("failed to build POST raw request: {err}"))?;
            let (status, content_type, body) = send(router, request).await?;
            self.response_status = Some(status.as_u16());
            self.response_content_type = content_type;
            self.response_body = Some(body);
            return Ok(());
        }
        if let Some((key, uri)) = match_two_quoted(text, "I POST with API key \"", "\" to \"", "\"")
        {
            let router = self.create_router();
            let body_content = self.request_body.clone().unwrap_or_default();
            let request = Request::builder()
                .extension(connect_info())
                .uri(uri)
                .method("POST")
                .header("Content-Type", "application/json")
                .header("X-API-Key", key)
                .body(Body::from(body_content))
                .map_err(|err| format!("failed to build authenticated POST request: {err}"))?;
            let (status, content_type, body) = send(router, request).await?;
            self.response_status = Some(status.as_u16());
            self.response_content_type = content_type;
            self.response_body = Some(body);
            return Ok(());
        }

        Err(format!("unrecognized When step: {text}"))
    }

    fn run_then(&mut self, text: &str) -> TestResult {
        if let Some(expected_str) = text.strip_prefix("the response status should be ") {
            let expected: u16 = expected_str
                .parse()
                .map_err(|err| format!("invalid expected status '{expected_str}': {err}"))?;
            let actual = self
                .response_status
                .ok_or_else(|| "no response received".to_string())?;
            if actual != expected {
                return Err(format!(
                    "expected status {expected}, got {actual}. Body: {}",
                    self.response_body.as_deref().unwrap_or("<empty>")
                ));
            }
            return Ok(());
        }
        if let Some(expected) = match_single_quoted(text, "the response should contain \"", "\"") {
            let body = self
                .response_body
                .as_deref()
                .ok_or_else(|| "no response body".to_string())?;
            if !body.contains(expected) {
                let preview: String = body.chars().take(200).collect();
                return Err(format!(
                    "response body should contain '{expected}', got: {preview}"
                ));
            }
            return Ok(());
        }
        if let Some(expected) =
            match_single_quoted(text, "the response Content-Type should contain \"", "\"")
        {
            let content_type = self.response_content_type.as_deref().unwrap_or("");
            if !content_type.contains(expected) {
                return Err(format!(
                    "response Content-Type should contain '{expected}', got: '{content_type}'"
                ));
            }
            return Ok(());
        }

        Err(format!("unrecognized Then step: {text}"))
    }
}

fn match_single_quoted<'a>(text: &'a str, prefix: &str, suffix: &str) -> Option<&'a str> {
    let inner = text.strip_prefix(prefix)?.strip_suffix(suffix)?;
    if inner.contains('"') {
        None
    } else {
        Some(inner)
    }
}

fn match_two_quoted<'a>(
    text: &'a str,
    prefix: &str,
    middle: &str,
    suffix: &str,
) -> Option<(&'a str, &'a str)> {
    let rest = text.strip_prefix(prefix)?.strip_suffix(suffix)?;
    let (first, second) = rest.split_once(middle)?;
    if first.contains('"') || second.contains('"') {
        None
    } else {
        Some((first, second))
    }
}

#[tokio::test]
async fn http_server_feature_scenarios_pass() -> Result<(), Box<dyn std::error::Error>> {
    let feature_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("features/http_server.feature");
    let feature = Feature::parse_path(&feature_path, GherkinEnv::default())
        .map_err(|err| format!("failed to parse {}: {err}", feature_path.display()))?;

    if feature.scenarios.is_empty() {
        return Err("expected at least one scenario in http_server.feature".into());
    }

    for scenario in &feature.scenarios {
        let mut world = ServerWorld::default();
        if let Some(background) = &feature.background {
            for step in &background.steps {
                world.run_step(step).await.map_err(|err| {
                    format!(
                        "scenario '{}' background step '{} {}' failed: {err}",
                        scenario.name, step.keyword, step.value
                    )
                })?;
            }
        }
        for step in &scenario.steps {
            world.run_step(step).await.map_err(|err| {
                format!(
                    "scenario '{}' step '{} {}' failed: {err}",
                    scenario.name, step.keyword, step.value
                )
            })?;
        }
    }

    Ok(())
}
