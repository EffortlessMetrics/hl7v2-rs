# ADR-013: Authentication Strategy

**Date**: 2026-03-04
**Status**: ACCEPTED (Amended 2026-12-27 — Issue #195)
**Author**: Gemini CLI
**Deciders**: Project Team

## Context

The `hl7v2-server` provides HTTP/REST endpoints for parsing and validating HL7v2 messages. As these messages often contain Protected Health Information (PHI), securing access to the API is critical. We need an authentication strategy that balances security, simplicity for internal integration, and a clear path toward more robust standards.

### Requirements

- Prevent unauthorized access to HL7 processing endpoints.
- Support common integration patterns for healthcare IT systems.
- Easy to rotate and manage in CI/CD and Kubernetes environments.
- Minimal latency overhead for high-throughput processing.
- Fail-closed behavior (no access if misconfigured).

## Decision

We will implement **API Key Authentication** via a dedicated middleware for the v1.2.0 release.

### Implementation Details

1.  **Transport Security**: The server assumes it is running behind a TLS-terminating reverse proxy (e.g., Nginx, Traefik, or a Cloud Load Balancer). Authentication is only considered secure over HTTPS.
2.  **Header-based**: Clients must provide the key in the `X-API-Key` HTTP header.
3.  **Environment Configuration**: The expected key is loaded from the `HL7V2_API_KEY` environment variable.
4.  **Fail-Closed**: If `HL7V2_API_KEY` is not set or is empty, the server will log an error and return `500 Internal Server Error` for all authenticated routes, preventing accidental open access.
5.  **Middleware Integration**: The authentication layer is applied to all `/hl7/*` routes while keeping `/health`, `/ready`, and `/metrics` (optionally) public.

### Example Usage

```bash
curl -X POST http://localhost:8080/hl7/parse \
  -H "X-API-Key: your-secret-key" \
  -H "Content-Type: application/json" \
  -d '{"message":"..."}'
```

## Rationale

1.  **Simplicity**: API keys are the industry standard for server-to-server integration where OIDC/OAuth2 might be overkill for internal service mesh traffic.
2.  **Performance**: Validating a static string in a header has near-zero latency impact compared to JWT validation or OIDC introspection.
3.  **Kubernetes Native**: API keys map perfectly to Kubernetes Secrets and are easily injected as environment variables.
4.  **Standard for MVP**: This provides immediate "Production Readiness" for v1.2.0 while acknowledging that more complex requirements (RBAC, Scopes) will come in v2.0.0.

## Consequences

### Positive

- ✅ Immediate protection against unauthorized network access.
- ✅ Easy integration for legacy systems and simple scripts.
- ✅ Zero external dependencies (no need for an Identity Provider like Keycloak for the base install).

### Negative

- ⚠️ Keys are static and must be rotated manually or via orchestration.
- ⚠️ No built-in support for multiple keys or granular permissions (all or nothing).
- ⚠️ Vulnerable if the transport layer (HTTPS) is not properly configured.

## Amendment (2026-12-27, Issue #195): Exposure Policy Alignment (Option A)

### Context for Amendment

The original 2026-03-04 decision stated that an absent or empty `HL7V2_API_KEY` would return `500 Internal Server Error` on authenticated routes. In practice, the HTTP server conditionally mounted `auth_middleware` only when `api_key.is_some()` and defaulted to loopback (`127.0.0.1:8080`), creating a contradiction between this ADR and runtime behavior when an operator bound the server to an external or unspecified interface without an API key or with permissive `CorsAllowedOrigins::Any`.

### Amended Contract (v1.x)

To preserve zero-config local development while enforcing fail-closed security for networked deployments, `hl7v2-server` implements **Option A — fail closed on externally reachable binds** via a pure exposure-policy classifier (`evaluate_exposure_policy`):

1. **Bind classification (`BindScope`)**:
   - **Loopback**: IPv4 `127.0.0.0/8`, IPv6 `::1`, and IPv4-mapped loopback (`::ffff:127.0.0.0/104`).
   - **Unspecified**: IPv4 `0.0.0.0`, IPv6 `::`, and IPv4-mapped unspecified (`::ffff:0.0.0.0`).
   - **External**: Any other valid numeric IP socket literal.
   - **Invalid**: Any non-`SocketAddr` value, including hostnames (matching `Server::serve`, `Server::serve_grpc`, and `ServerConfig::readiness_checks`, which bind numeric IP literals without DNS resolution).
2. **Loopback ergonomics**:
   - Loopback binds permit unauthenticated operation and permissive `CorsAllowedOrigins::Any` with structured startup warnings (`ExposureDisposition::AllowWithWarnings`).
3. **Fail-closed external binds**:
   - Non-loopback binds (`Unspecified` or `External`) are **rejected at startup** (`ExposureDisposition::Reject`) if:
     - no API key is configured (including empty or whitespace-only values), **or**
     - CORS is set to `CorsAllowedOrigins::Any`.
   - Operators who intentionally run behind isolated network controls without an API key or with wildcard CORS must supply the explicit override `HL7V2_ALLOW_INSECURE_EXPOSURE=true` (or `server.allow_insecure_exposure = true`), which downgrades the blocking rejection to loud startup warnings.
4. **Key hygiene and middleware fail-closed**:
   - Empty or whitespace-only API keys are normalized to absent (`None`) and cannot bypass the external-bind check.
   - Known weak documentation/example placeholder keys (such as `CHANGE_ME_TO_A_SECURE_RANDOM_STRING` or `your-secret-api-key-here`) are always rejected at startup, even on loopback or with `HL7V2_ALLOW_INSECURE_EXPOSURE=true`.
   - Constant-time comparison (`subtle::ct_eq`) is used for `X-API-Key` validation. If `auth_middleware` is ever mounted without a configured key, it still fails closed with `500 Internal Server Error`.
5. **Explicit route exposure**:
   - **Authenticated when an API key is configured**: `/hl7/*` and `/metrics` (and gRPC RPCs via `x-api-key` metadata).
   - **Public by design (minimal, non-PHI)**: `/health` and `/ready` for load-balancer and Kubernetes orchestration probes.
   - **Public by design (static compile-time contract)**: `/api/openapi.yaml` and `/api/docs` (Swagger UI). They serve only the embedded static OpenAPI document and UI assets, take no runtime `AppState`, and cannot expose runtime PHI or secret configuration. Operators who wish to restrict API documentation should block `/api/*` at the reverse proxy.
6. **Transport boundary**:
   - `hl7v2-server` serves plain HTTP/gRPC without native TLS termination. Protected deployments must terminate TLS at a trusted reverse proxy (e.g., nginx, Traefik, or cloud load balancer).
7. **Diagnostics**:
   - `hl7v2-server --print-config` prints sanitized JSON including `exposure_policy` (`bind_scope`, `api_key_configured`, `cors_permissive`, `allow_insecure_exposure`, `disposition`, and `findings`) without exposing secret material, allowing operators to diagnose startup rejections before running the server.

## Future Evolution

Planned for v2.0.0:
- Support for multiple valid API keys with rotation windows.
- Optional OAuth 2.0 / OIDC integration for organizations with centralized IAM.
- mTLS (mutual TLS) support for high-security environments.

## References

- [ADR-012: Rate Limiting and Backpressure Strategy](0012-rate-limiting-and-backpressure.md)
- [Axum Middleware Documentation](https://docs.rs/axum/latest/axum/middleware/index.html)
- [HIPAA Security Rule: Technical Safeguards](https://www.hhs.gov/hipaa/for-professionals/security/guidance/index.html)
