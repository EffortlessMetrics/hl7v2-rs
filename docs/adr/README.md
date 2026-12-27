# Architecture Decision Records (ADRs)

This directory contains Architecture Decision Records (ADRs) documenting significant architectural decisions in the hl7v2-rs project.

## What is an ADR?

An ADR captures an important architectural decision made along with its context and consequences.

## Format

We use the format popularized by Michael Nygard:

- **Title**: Short noun phrase
- **Status**: Proposed, Accepted, Deprecated, Superseded
- **Context**: What forces are at play?
- **Decision**: What is the change that we're proposing/doing?
- **Consequences**: What becomes easier or harder?

## Index

| ADR | Title | Status | Date |
|-----|-------|--------|------|
| [0001](0001-use-rust-for-implementation.md) | Use Rust for Implementation | Accepted | 2025-11-19 |
| [0002](0002-adopt-event-based-streaming-parser.md) | Adopt Event-Based Streaming Parser | Accepted | 2025-11-19 |
| [0003](0003-use-tokio-for-async-runtime.md) | Use Tokio for Async Runtime | Accepted | 2025-11-19 |
| [0004](0004-schema-driven-validation.md) | Schema-Driven Validation | Accepted | 2025-11-19 |
| [0005](0005-nix-for-reproducible-builds.md) | Nix for Reproducible Builds | Accepted | 2025-11-19 |
| [0006](0006-opa-for-policy-enforcement.md) | OPA for Policy Enforcement | Proposed | 2025-11-19 |
| [0007](0007-axum-for-http-server.md) | Axum for HTTP Server | Accepted | 2025-11-19 |
| [0008](0008-tonic-for-grpc.md) | Tonic for gRPC Server | Accepted | 2025-11-19 |
| [0009](0009-serde-for-serialization.md) | Serde for Serialization | Accepted | 2025-11-19 |
| [0010](0010-thiserror-for-error-handling.md) | Thiserror for Error Handling | Accepted | 2025-11-19 |
| [0011](0011-cross-field-rule-semantics.md) | Cross-Field Rule Semantics | Accepted | 2025-11-19 |
| [0012](0012-rate-limiting-and-backpressure.md) | Rate Limiting and Backpressure | Accepted | 2025-11-19 |
| [0013](0013-authentication-strategy.md) | Authentication Strategy | Accepted (Amended) | 2026-03-04 |
| [0014](0014-observability-architecture.md) | Observability Architecture | Accepted | 2026-03-04 |
| [0015](0015-collapse-public-crate-surface.md) | Collapse Public Crate Surface | Accepted | 2026-05-06 |

## HL7V2 Governance ADRs

| ADR | Title | Status | Date |
|-----|-------|--------|------|
| [HL7V2-ADR-0001](HL7V2-ADR-0001-evidence-artifacts-are-contracts.md) | Evidence Artifacts Are Contracts | Accepted | 2026-05-12 |
| [HL7V2-ADR-0002](HL7V2-ADR-0002-python-is-separate-distribution-lane.md) | Python Is A Separate Distribution Lane | Accepted, amended by HL7V2-ADR-0003 | 2026-05-12 |
| [HL7V2-ADR-0003](HL7V2-ADR-0003-publishable-binding-backend-crates.md) | Publishable Binding Backend Crates | Accepted | 2026-05-13 |

## Recent Closeouts

- 2026-05-19: The early Rust/Nix ADRs now point at the current Rust 1.95
  support boundary and the post-demicrocrating product graph. Historical
  microcrate notes are superseded by ADR-0015, not reopened as the target
  architecture.
- 2026-05-14: #604-#608 closed the package-boundary policy train. The repo now
  distinguishes the primary Rust product graph from binding backend crates in
  ADRs, status docs, Python backend metadata, and `xtask publish-plan`
  surfaces. The closeout did not publish any crates.io, TestPyPI, or PyPI
  artifact.

## Creating a New ADR

```bash
# Use the next sequential number
cp docs/adr/template.md docs/adr/NNNN-title-with-dashes.md

# Edit the new file with your decision
vim docs/adr/NNNN-title-with-dashes.md

# Update this README index
```

## Superseding an ADR

When a decision is superseded:
1. Mark the old ADR status as "Superseded by ADR-NNNN"
2. Create a new ADR with the new decision
3. Link them together

## References

- [Michael Nygard's ADR format](https://cognitect.com/blog/2011/11/15/documenting-architecture-decisions)
- [ADR GitHub organization](https://adr.github.io/)
