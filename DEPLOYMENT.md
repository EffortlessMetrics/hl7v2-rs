# Deployment Guide

Comprehensive guide for deploying hl7v2-rs in production environments.

## Table of Contents

- [Quick Start](#quick-start)
- [Docker Deployment](#docker-deployment)
- [Kubernetes Deployment](#kubernetes-deployment)
- [Nix Deployment](#nix-deployment)
- [Configuration](#configuration)
- [Monitoring](#monitoring)
- [Security](#security)
- [Performance Tuning](#performance-tuning)
- [High Availability](#high-availability)
- [Troubleshooting](#troubleshooting)

## Quick Start

### Local Development

```bash
# Clone the repository
git clone https://github.com/EffortlessMetrics/hl7v2-rs.git
cd hl7v2-rs

# Build and run
cargo run --bin hl7v2-server

# Server starts on http://localhost:8080
```

### Environment Variables

```bash
# Omit BIND_ADDRESS for the local loopback default (127.0.0.1:8080).
# For container or network exposure, set an explicit bind address along with
# HL7V2_API_KEY and an explicit HL7V2_CORS_ALLOWED_ORIGINS allowlist
# (external binds fail closed unless both are set or HL7V2_ALLOW_INSECURE_EXPOSURE=true):
export BIND_ADDRESS="0.0.0.0:8080"
export HL7V2_MAX_MESSAGE_SIZE="52428800"  # Max decoded HL7 message size (default: 50MiB)
export HL7V2_API_KEY="$(openssl rand -base64 32)" # Required for non-loopback binds
export HL7V2_CORS_ALLOWED_ORIGINS="https://app.example" # Required explicit allowlist for non-loopback binds
export RUST_LOG="info"                    # Log level: trace, debug, info, warn, error
```

## Docker Deployment

### Using Pre-built Dockerfile

```bash
# Build Docker image
docker build -t hl7v2-server:1.5.0 .

# Run container (non-loopback binds require HL7V2_API_KEY and HL7V2_CORS_ALLOWED_ORIGINS)
docker run -p 8080:8080 \
  -e BIND_ADDRESS=0.0.0.0:8080 \
  -e HL7V2_API_KEY="$(openssl rand -base64 32)" \
  -e HL7V2_CORS_ALLOWED_ORIGINS="https://app.example" \
  -e RUST_LOG=info \
  hl7v2-server:1.5.0
```

### Using Nix-built Docker Image

```bash
# Build with Nix (reproducible, minimal image)
nix build .#docker
docker load < result

# Run
docker run -p 8080:8080 hl7v2-rs:1.5.0
```

### Docker Compose

The checked-in Compose file runs the standalone `hl7v2-server` sidecar with
configured bundle and quarantine roots:

```bash
docker compose -f infrastructure/docker/docker-compose.yml up --build -d
python tests/server_smoke/smoke.py
docker compose -f infrastructure/docker/docker-compose.yml down -v
```

The smoke script checks `/health`, `/ready`, `/hl7/validate-redacted`,
`/hl7/bundle`, `/hl7/replay`, and `/hl7/corpus/diff` against the running
sidecar. It uses `HL7V2_SERVER_URL` and `HL7V2_API_KEY` when set, defaulting to
the local Compose values in `infrastructure/docker/sidecar.env.example`.

## Kubernetes Deployment

### Prerequisites

- Kubernetes cluster (1.24+)
- kubectl configured

### Basic Deployment

Apply the manifests:

```bash
kubectl create namespace hl7v2-system --dry-run=client -o yaml | kubectl apply -f -
kubectl apply --namespace hl7v2-system -f infrastructure/k8s/deployment.yaml
```

`infrastructure/k8s/deployment.yaml` is a version-tagged example aligned to the
workspace release. For production provenance receipts, render the digest-pinned
template with an image digest from the release image receipt before applying:

```bash
HL7V2_IMAGE_DIGEST='ghcr.io/effortlessmetrics/hl7v2-rs@sha256:<receipted-digest>'
mkdir -p target
envsubst < infrastructure/k8s/deployment.digest.example.yaml > target/hl7v2-deployment.digest.yaml
kubectl apply --namespace hl7v2-system -f target/hl7v2-deployment.digest.yaml
```

Do not use the digest template as a deployment success claim by itself. Record a
deployment smoke receipt after the rendered manifest is applied.

### With an external Ingress

The repository does not ship an Ingress or Helm chart. Create or apply an
Ingress resource appropriate for your cluster separately, targeting the
`hl7v2-server` Service created by `infrastructure/k8s/deployment.yaml`.

### Deployment verification

```bash
# Verify the deployment selected in the deployment steps above
kubectl get pods -n hl7v2-system
kubectl get svc -n hl7v2-system

# Check logs
kubectl logs -n hl7v2-system -l app=hl7v2-server --tail=100 -f

# Port-forward for local testing
kubectl port-forward -n hl7v2-system svc/hl7v2-server 8080:80
```

Do not apply `deployment.digest.example.yaml` directly. Render it with a
receipted image digest first, as shown above. Monitoring resources are managed
separately from these application manifests.

### Customizing Deployment

Edit `infrastructure/k8s/deployment.yaml`:

```yaml
spec:
  replicas: 3  # Scale to 3 instances
  template:
    spec:
      containers:
      - name: hl7v2-server
        resources:
          requests:
            memory: "128Mi"
            cpu: "250m"
          limits:
            memory: "512Mi"
            cpu: "1000m"
        env:
        - name: HL7V2_MAX_MESSAGE_SIZE
          value: "52428800"  # 50 MiB decoded HL7 message limit
        - name: RUST_LOG
          value: "info"
```

Apply changes:

```bash
kubectl apply --namespace hl7v2-system -f infrastructure/k8s/deployment.yaml
```

### Horizontal Pod Autoscaling

The checked-in `infrastructure/k8s/deployment.yaml` already includes an HPA.
To use a separate customized HPA, save the following example as `hpa.yaml`:

```yaml
apiVersion: autoscaling/v2
kind: HorizontalPodAutoscaler
metadata:
  name: hl7v2-server-hpa
  namespace: hl7v2-system
spec:
  scaleTargetRef:
    apiVersion: apps/v1
    kind: Deployment
    name: hl7v2-server
  minReplicas: 2
  maxReplicas: 10
  metrics:
  - type: Resource
    resource:
      name: cpu
      target:
        type: Utilization
        averageUtilization: 70
  - type: Resource
    resource:
      name: memory
      target:
        type: Utilization
        averageUtilization: 80
```

Apply the separately saved HPA example:

```bash
kubectl apply --namespace hl7v2-system -f hpa.yaml
```

## Nix Deployment

### Using Nix Flakes

```bash
# Enter development environment
nix develop

# Build all packages
nix build

# Run server directly
nix run

# Build Docker image
nix build .#docker
docker load < result
```

### NixOS Module

For NixOS deployments, see [NIX_USAGE.md](NIX_USAGE.md) for complete guide.

## Configuration

### Server Configuration

**Bind Address and Port:**
```bash
BIND_ADDRESS="0.0.0.0:8080"  # Listen on all interfaces
```

**Request Limits:**
```bash
HL7V2_MAX_MESSAGE_SIZE="52428800"  # 50MiB application-level HL7 message limit
```

**Authentication (Optional):**
```bash
HL7V2_API_KEY="$(openssl rand -base64 32)"
```

When set, all requests must include `X-API-Key` header:

```bash
curl -H "X-API-Key: ${HL7V2_API_KEY}" http://localhost:8080/hl7/parse ...
```

### Logging Configuration

```bash
# Log levels: trace, debug, info, warn, error
export RUST_LOG="info"

# Module-specific logging
export RUST_LOG="hl7v2_server=debug,hl7v2_prof=info"

# JSON structured logging
export RUST_LOG_FORMAT="json"
```

`RUST_LOG_FORMAT=json` emits tracing fields as JSON records. The server's HL7
evidence workflow logs include message type, validation status, issue counts,
redaction status, hashed control/correlation identifiers, and hashed caller
bundle IDs. Raw HL7 payloads, raw `MSH.10` control IDs, profile YAML, redaction
policies, bundle output roots, and quarantine roots are not logged by default.

### Configuration File

Set `HL7V2_CONFIG` to a TOML or YAML file. The server consumes the `[server]`
section from the same checked config shape as `config.example.toml`.

Create `config.toml`:

```toml
[server]
host = "127.0.0.1"
port = 8080
# api_key = "GENERATE_A_UNIQUE_SECRET_AND_STORE_IT_OUTSIDE_SOURCE_CONTROL"

[logging]
level = "info"
log_to_file = false
```

Then run:

```bash
HL7V2_CONFIG=/etc/hl7v2/config.toml hl7v2-server --print-config
HL7V2_CONFIG=/etc/hl7v2/config.toml hl7v2-server
```

## Monitoring

### Prometheus Metrics

The server exposes metrics at `/metrics`:

**Key Metrics:**
- `hl7v2_requests_total` - HTTP request count by endpoint and status.
- `hl7v2_request_duration_seconds` - HTTP request latency histogram by endpoint.
- `hl7v2_messages_parsed_total` - Messages parsed by bounded evidence operation.
- `hl7v2_messages_validated_total` - Messages validated by bounded evidence operation.
- `hl7v2_message_size_bytes` - Input HL7 message size histogram.
- `hl7v2_parse_failures_total` - Parse failures by bounded evidence operation.
- `hl7v2_validation_failures_total` - Validation failures by bounded evidence operation.
- `hl7v2_redaction_failures_total` - Redaction failures by bounded evidence operation.
- `hl7v2_bundles_created_total` - Evidence bundles created by the server.
- `hl7v2_replays_total` - Evidence replay attempts.
- `hl7v2_replay_failures_total` - Replay attempts that did not reproduce.
- `hl7v2_corpus_diffs_total` - Inline corpus diff requests completed by the server.

Metric labels are intentionally low-cardinality. The server does not use raw
HL7 payloads, profile YAML, redaction policies, local paths, raw message control
IDs, raw bundle IDs, or patient identifiers as metric labels.

**Prometheus Configuration:**

Create `prometheus.yml`:

```yaml
global:
  scrape_interval: 15s
  evaluation_interval: 15s

scrape_configs:
  - job_name: 'hl7v2-server'
    static_configs:
      - targets: ['hl7v2-server:8080']
    metrics_path: '/metrics'
```

### Grafana Dashboards

Import dashboards from `infrastructure/grafana/`:

1. **HL7v2 Server Overview**: Request rates, latencies, error rates
2. **HL7v2 Validation**: Validation success/failure rates by bounded operation

The server overview dashboard includes the primary performance panels; no
separate performance dashboard is shipped.

### Health Checks

**Health Endpoint:**
```bash
curl http://localhost:8080/health
# {"status":"healthy","uptime_seconds":1234}
```

**Readiness Endpoint:**
```bash
curl http://localhost:8080/ready
# {"ready":true}
```

**Kubernetes Probes:**

```yaml
livenessProbe:
  httpGet:
    path: /health
    port: 8080
  initialDelaySeconds: 30
  periodSeconds: 10
  timeoutSeconds: 5
  failureThreshold: 3

readinessProbe:
  httpGet:
    path: /ready
    port: 8080
  initialDelaySeconds: 5
  periodSeconds: 5
  timeoutSeconds: 3
  failureThreshold: 2
```

## Security

### API Key Authentication

Enable API key authentication:

```bash
export HL7V2_API_KEY="$(openssl rand -base64 32)"
```

Clients must include the key:

```bash
curl -H "X-API-Key: ${HL7V2_API_KEY}" http://localhost:8080/hl7/parse ...
```

### Startup Exposure Policy & Security Warnings

`hl7v2-server` enforces a fail-closed exposure policy at startup (see
[ADR-013](docs/adr/0013-authentication-strategy.md)):

- **Loopback binds (`127.0.0.1`, `[::1]`)** allow unauthenticated operation and
  permissive CORS (`*`) for local development, logging startup warnings.
- **Externally reachable binds (`0.0.0.0`, `[::]`, or any non-loopback IP)**
  are **rejected at startup** unless both:
  1. a non-empty, non-placeholder `HL7V2_API_KEY` (or `server.api_key`) is
     configured, **and**
  2. `HL7V2_CORS_ALLOWED_ORIGINS` is set to an explicit origin allowlist.
- Empty or whitespace-only API keys are treated as absent, and known weak
  placeholder strings are always rejected.
- If you intentionally run an externally bound instance without API-key
  authentication or with wildcard CORS behind isolated network controls, set
  `HL7V2_ALLOW_INSECURE_EXPOSURE=true` (or `server.allow_insecure_exposure = true`
  in config) to downgrade the rejection to loud startup warnings.
- Run `hl7v2-server --print-config` to inspect the sanitized `exposure_policy`
  state (`bind_scope`, `disposition`, and `findings`) without printing secrets.

#### Route Exposure Surface

- **Authenticated when `HL7V2_API_KEY` is configured**: `/hl7/*` and `/metrics`
  (constant-time `X-API-Key` validation).
- **Public by design (minimal, non-PHI)**: `/health` and `/ready` for
  load-balancer and Kubernetes probes.
- **Public by design (static compile-time contract)**: `/api/openapi.yaml` and
  `/api/docs` (Swagger UI). They serve only the embedded static OpenAPI schema
  and UI assets and cannot expose runtime PHI or secret configuration. Block
  `/api/*` at your reverse proxy if you do not want API documentation reachable.

### TLS/HTTPS

Native HTTP/gRPC TLS termination is **not** provided by the `hl7v2-server`
binary. Deploy `hl7v2-server` behind a trusted TLS-terminating reverse proxy
(nginx, Traefik, or cloud load balancer) for all protected traffic:

**nginx example:**

```nginx
server {
    listen 443 ssl http2;
    server_name hl7.example.com;

    ssl_certificate /etc/ssl/certs/hl7.example.com.crt;
    ssl_certificate_key /etc/ssl/private/hl7.example.com.key;

    ssl_protocols TLSv1.2 TLSv1.3;
    ssl_ciphers HIGH:!aNULL:!MD5;

    location / {
        proxy_pass http://hl7v2-server:8080;
        proxy_set_header Host $host;
        proxy_set_header X-Real-IP $remote_addr;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
    }
}
```

### Network Policies (Kubernetes)

Restrict network access:

```yaml
apiVersion: networking.k8s.io/v1
kind: NetworkPolicy
metadata:
  name: hl7v2-server-policy
  namespace: hl7v2-system
spec:
  podSelector:
    matchLabels:
      app: hl7v2-server
  policyTypes:
  - Ingress
  - Egress
  ingress:
  - from:
    - namespaceSelector:
        matchLabels:
          name: api-gateway
    ports:
    - protocol: TCP
      port: 8080
  egress:
  - to:
    - namespaceSelector:
        matchLabels:
          name: kube-system
    ports:
    - protocol: TCP
      port: 53  # DNS
```

### Security Best Practices

#### CORS policy

On loopback binds, the server permits any origin, method, and header when
`HL7V2_CORS_ALLOWED_ORIGINS` is unset or set to `*`, and emits a startup
warning. On externally reachable binds, permissive CORS is rejected at startup
unless `HL7V2_ALLOW_INSECURE_EXPOSURE=true` is explicitly set. Set an explicit
comma-separated origin allowlist for browser clients:

```bash
export HL7V2_CORS_ALLOWED_ORIGINS="https://app.example,https://ops.example"
```

CORS is a browser policy, not authentication. Keep API-key authentication,
network policy, and TLS termination configured separately; an origin allowlist
does not protect non-browser clients or replace `X-API-Key`.

✅ **DO**:
- Use API key authentication in production
- Deploy behind HTTPS/TLS reverse proxy
- Implement rate limiting at API gateway
- Use network policies to restrict access
- Enable audit logging
- Rotate API keys regularly
- Set `HL7V2_CORS_ALLOWED_ORIGINS` to explicit trusted origins when browser access is required
- Monitor for security events

❌ **DON'T**:
- Expose server directly to public internet
- Use HTTP in production
- Share API keys across environments
- Leave the permissive CORS default enabled for an internet-facing browser client without reviewing the warning
- Run as root user

## Performance Tuning

### Resource Limits

**Kubernetes:**

```yaml
resources:
  requests:
    memory: "128Mi"
    cpu: "250m"  # 0.25 CPU
  limits:
    memory: "512Mi"
    cpu: "1000m"  # 1 CPU
```

**Docker:**

```bash
docker run --cpus="1.0" --memory="512m" hl7v2-server:1.5.0
```

### Benchmarking

Run performance tests:

```bash
# Install hey (HTTP load generator)
go install github.com/rakyll/hey@latest

# Benchmark parse endpoint
hey -n 10000 -c 100 -m POST \
  -H "Content-Type: application/json" \
  -d '{"message":"MSH|^~\\&|...","mllp_framed":false}' \
  http://localhost:8080/hl7/parse

# Expected results (modern CPU):
# Requests/sec: 5000-10000
# Latency P50: 5-10ms
# Latency P99: 20-50ms
```

### Performance Targets

| Metric | Target | Notes |
|--------|--------|-------|
| Request throughput | ≥5000 req/s | Parse endpoint, 200-byte messages |
| P50 latency | ≤10ms | Parse and validate |
| P99 latency | ≤50ms | Parse and validate |
| Memory per request | ≤1MB | Peak usage |
| Concurrent requests | ≥100 | With 1 CPU, 512MB RAM |

## High Availability

### Multi-Region Deployment

Deploy in multiple regions with global load balancer:

```
┌─────────────────┐
│ Global Load     │
│ Balancer (DNS)  │
└────────┬────────┘
         │
    ┌────┴─────┐
    │          │
┌───▼────┐ ┌──▼─────┐
│ US-East│ │ EU-West│
│ Region │ │ Region │
└────────┘ └────────┘
```

### Replication

Stateless design enables simple horizontal scaling:

```bash
# Kubernetes: Scale replicas
kubectl scale deployment hl7v2-server --replicas=5 -n hl7v2-system

# Verify
kubectl get pods -n hl7v2-system
```

### Load Balancing

**Layer 7 (HTTP) Load Balancing:**
- AWS Application Load Balancer
- GCP HTTP(S) Load Balancer
- Azure Application Gateway
- Kubernetes Ingress

**Layer 4 (TCP) Load Balancing:**
- AWS Network Load Balancer
- GCP Network Load Balancer
- HAProxy
- nginx (stream module)

### Disaster Recovery

**Backup:**
- No persistent state to backup
- Version control conformance profiles
- Document configuration as code

**Recovery:**
- Deploy new instances from container image
- Restore configuration from version control
- DNS failover to backup region

**RTO/RPO Targets:**
- Recovery Time Objective (RTO): <5 minutes
- Recovery Point Objective (RPO): 0 (no data loss - stateless)

## Troubleshooting

### Common Issues

**Server won't start:**

```bash
# Check port availability
lsof -i :8080

# Check environment variables
env | grep HL7V2

# Check logs
RUST_LOG=debug cargo run --bin hl7v2-server
```

**High latency:**

```bash
# Check metrics
curl http://localhost:8080/metrics | grep duration

# Check active connections
curl http://localhost:8080/metrics | grep active

# Check for 503 responses (concurrency limit hit)
curl http://localhost:8080/metrics | grep requests_total
```

**Parse errors:**

```bash
# Enable debug logging
RUST_LOG=hl7v2_core=debug cargo run --bin hl7v2-server

# Test with minimal message
curl -X POST http://localhost:8080/hl7/parse \
  -H "Content-Type: application/json" \
  -d '{"message":"MSH|^~\\&|A|B|C|D|20231119120000||ADT^A01|1|P|2.5\r"}'
```

**Memory issues:**

```bash
# Monitor memory usage
docker stats hl7v2-server

# Reduce the application-level decoded HL7 message limit
export HL7V2_MAX_MESSAGE_SIZE="524288"  # 512KiB
```

### Debug Mode

Enable comprehensive logging:

```bash
export RUST_LOG="trace"
export RUST_BACKTRACE="full"
cargo run --bin hl7v2-server
```

### Support

- **Issues**: https://github.com/EffortlessMetrics/hl7v2-rs/issues
- **Documentation**: [README.md](README.md), [docs/STATUS.md](docs/STATUS.md)
- **API Spec**: [api/openapi/hl7v2-api-v1.yaml](api/openapi/hl7v2-api-v1.yaml)

## Related Documentation

- [README.md](README.md) - Project overview and features
- [docs/STATUS.md](docs/STATUS.md) - Implementation roadmap
- [NIX_USAGE.md](NIX_USAGE.md) - Nix flake usage guide
- [OpenAPI Specification](api/openapi/hl7v2-api-v1.yaml) - Complete API reference
- [Example Profiles](examples/profiles/README.md) - Conformance profile examples

## License

This deployment guide is part of the hl7v2-rs project and licensed under AGPL-3.0-or-later.
