# CI/CD Pipeline Documentation

This document is the current contributor reference for GitHub Actions workflows,
required versus routed lanes, cancellation and caching behavior, manual
dispatch inputs, and local CI-equivalent commands in the `hl7v2-rs` workspace.

For lane cost budgets and risk-pack routing, see
[docs/ci/inventory.md](ci/inventory.md),
[docs/ci/branch-protection.md](ci/branch-protection.md), and
[docs/ci/test-evidence-lanes.md](ci/test-evidence-lanes.md).
For local testing guidance, see [TESTING.md](../TESTING.md) and
[DEVELOPMENT.md](../DEVELOPMENT.md).

## Workflow Overview

The workspace runs a staged, routed GitHub Actions graph rather than running
every expensive check on every pull request. Wall-clock duration depends on
runner load and cache warmth; lane cost budgets are tracked in Linux-Equivalent
Minutes (LEM) in `policy/ci-lane-whitelist.toml` and
[docs/ci/inventory.md](ci/inventory.md).

| Workflow | File | Triggers | Role / Routing |
| --- | --- | --- | --- |
| **CI** | `.github/workflows/ci.yml` | `push` (`main`, `release/**`, `claude/**`), `pull_request` (`main`), `merge_group`, `workflow_dispatch` | Primary Rust verification: default PR lanes (`fast`, `standard`, `msrv-smoke`, `ci-success`) plus routed deep lanes (`matrix-test`, `extended`, `benchmarks`). |
| **PR Gate** | `.github/workflows/pr-gate.yml` | `pull_request` (`main`), `merge_group`, `workflow_dispatch` | Calls `pr-plan.yml`, runs `Rust Fast Gate` (`xtask gate --check`) or `Docs Gate`, and aggregates into `PR Gate Success`. |
| **PR Plan** | `.github/workflows/pr-plan.yml` | `pull_request` (`main`), `workflow_call` | Classifies PR diffs (`docs_only`, `estimated_lem`, `tier`, `matched_packs`) via `scripts/ci/pr-plan.py` and uploads `ci-plan`. |
| **CI Policy** | `.github/workflows/ci-policy.yml` | `pull_request` (`main`), `push` (`main`, `release/**`, `claude/**`), `workflow_dispatch` | Enforces `cargo run -p xtask -- check-ci-lane-whitelist`. |
| **Coverage** | `.github/workflows/coverage.yml` | Path-scoped `push` (`main`), path-scoped `pull_request` (`main`), `workflow_dispatch` | Routed `cargo-llvm-cov` + `cargo-nextest` lane on Rust `1.95` (`push`, dispatch, or labels `coverage`, `full-ci`). |
| **Security** | `.github/workflows/security.yml` | `push` (`main`), `pull_request` (`main`), weekly `schedule` (`0 0 * * 0`) | `cargo-audit`, `cargo-deny`, Semgrep SAST, Clippy security lints, license regression check, TruffleHog secrets scan, Trivy fs scan. |
| **API Contracts** | `.github/workflows/contracts.yml` | Path-scoped `push`, `pull_request`, `workflow_dispatch` | OpenAPI Spectral/Redocly validation, Buf proto lint/breaking check, AJV schema checks, and `xtask evidence-schema-check`. |
| **ripr** | `.github/workflows/ripr.yml` | Path-scoped `pull_request` (`main`), `workflow_dispatch` | Advisory (`continue-on-error: true`) static mutation-exposure and impacted-evidence lane. |
| **Targeted Mutation** | `.github/workflows/mutation.yml` | Path-scoped `pull_request` (`main`), `workflow_dispatch` | Advisory `cargo-mutants` lane routed by high-risk diff packs, labels (`mutation`, `full-ci`, `release-check`), or manual dispatch. |
| **Nightly Tests** | `.github/workflows/nightly.yml` | Daily `schedule` (`0 2 * * *`), `workflow_dispatch` | Deep scheduled proof: fuzzing, workspace mutation testing, 10,000-case property tests, security audit, and API docs build. |
| **Python Wheels** | `.github/workflows/python-wheels.yml` | Path-scoped `push` (`main`), `pull_request` (`main`), `workflow_dispatch` | Builds and smoke-tests `hl7v2` Python wheels on Ubuntu, Windows, and macOS (Python `3.13`, Rust `1.95.0`). Does not publish. |
| **Python TestPyPI Proof** | `.github/workflows/python-testpypi.yml` | `workflow_dispatch` | Manual wheel smoke, optional OIDC claim diagnostics, and guarded TestPyPI Trusted Publishing + install-back proof. |
| **Python PyPI Release Proof** | `.github/workflows/python-pypi.yml` | `workflow_dispatch` | Manual wheel smoke and guarded production PyPI Trusted Publishing + install-back proof (requires matching `main` TestPyPI proof). |
| **Server Docker Smoke** | `.github/workflows/server-smoke.yml` | Path-scoped `push`/`pull_request` (`main`), `workflow_dispatch` | Validates `infrastructure/docker/docker-compose.yml`, boots the sidecar, and runs `tests/server_smoke/smoke.py`. |
| **Release Readiness** | `.github/workflows/release-readiness.yml` | `push` (`release/**`), `workflow_dispatch` | Full Rust `1.95.0` release verification: fmt, check, clippy, tests, doc tests, policy rails, evidence schemas, publish dry-runs, and Python boundary check. |
| **Publish to crates.io** | `.github/workflows/publish.yml` | `workflow_dispatch` | Prints `xtask publish-plan` and, only when `execute=true`, runs `xtask publish --yes` using `CARGO_REGISTRY_TOKEN`. |
| **Droid Manual** | `.github/workflows/droid.yml` | PR comments and reviews (`issue_comment`, `pull_request_review_comment`, `pull_request_review`) | Optional manual `@droid` review automation (excludes `@droid security --full`). |

> **Nix status:** There is currently no Nix GitHub Actions workflow in
> `.github/workflows/`. Nix flake validation and CI parity are tracked
> separately under issue #264; see [NIX_USAGE.md](../NIX_USAGE.md).

## Branch Protection vs. Optional Routed Lanes

Keep the branch-protection contract distinct from optional deep lanes:

- **Current live branch protection on `main`** requires `Fast Checks` from
  `.github/workflows/ci.yml` (see [docs/ci/branch-protection.md](ci/branch-protection.md)).
- **`CI Success` (`.github/workflows/ci.yml`)** aggregates `fast`, `standard`,
  `msrv-smoke` (all must succeed), and `matrix-test` (must succeed or skip
  cleanly). It intentionally excludes `extended` and `benchmarks`.
- **Target normalized check (`PR Gate Success` in `.github/workflows/pr-gate.yml`)**
  aggregates `plan`, `rust`, and `docs` so Rust PRs run `xtask gate --check`
  while docs-only PRs skip Rust compilation cleanly.
- **Optional and routed lanes** (`matrix-test`, `extended`, `benchmarks`,
  `coverage`, `targeted-mutation`, `ripr`, `contracts`, `python-wheels`,
  `server-smoke`) provide targeted or scheduled proof without inflating default
  PR blocking cost.

## Detailed Workflow Reference

### `.github/workflows/ci.yml` - Main CI Pipeline

Runs on `push` (`main`, `release/**`, `claude/**`), `pull_request` (`main`),
`merge_group`, and `workflow_dispatch`. Sets `RUSTFLAGS=-Dwarnings`,
`RUSTDOCFLAGS=-Dwarnings`, and `PYO3_USE_ABI3_FORWARD_COMPATIBILITY=1`.

#### Jobs:

1. **`fast` (`Fast Checks`)** - Default PR / push (Ubuntu, stable)
   - `cargo run -p xtask -- gate --check --only fmt`
   - `cargo run -p xtask -- gate --check --only clippy`
   - `cargo run -p xtask -- check-lint-policy`
   - `cargo run -p xtask -- check-no-panic-family`
   - `cargo run -p xtask -- check-file-policy`
   - `cargo test --lib --workspace --all-features`
   - `cargo test --doc --workspace --all-features`

2. **`standard` (`Standard Tests`, needs `fast`)** - Default PR / push (Ubuntu, stable)
   - Integration tests: `cargo test --test '*' --workspace --all-features`
   - BDD tests: `cargo test --test bdd_tests -p hl7v2-cli` and
     `cargo test --test bdd_tests -p hl7v2-server`
   - Limited property tests:
     `PROPTEST_CASES=100 cargo test -p hl7v2 --all-features property_tests`

3. **`msrv-smoke` (`MSRV Smoke (1.95)`, needs `fast`)** - Default PR / push (Ubuntu, Rust `1.95`)
   - Compile check against the declared MSRV:
     `cargo check --workspace --all-features`

4. **`matrix-test` (`Matrix Tests`, needs `fast`)** - Routed
   - Runs on `push`, `merge_group`, `workflow_dispatch`, or PR labels
     `platform-matrix`, `full-ci`, `release-check`.
   - Strategy: `fail-fast: false`.
   - Matrix: `ubuntu-latest` (`stable`, `beta`, `1.95`), `windows-latest`
     (`stable`), `macos-latest` (`stable`).
   - Command: `cargo test --workspace --all-features`.

5. **`extended` (`Extended Tests`, needs `fast`, `standard`)** - Routed
   - Runs on `push` to `main`, `workflow_dispatch`, or PR labels
     `property-tests`, `full-ci`, `release-check`.
   - Runs full property tests only:
     `PROPTEST_CASES=1000 cargo test -p hl7v2 --all-features property_tests`.
   - Coverage is not generated here; see `.github/workflows/coverage.yml`.

6. **`benchmarks` (`Benchmarks`, needs `fast`, `standard`)** - Routed
   - Runs on `push` to `main`, `workflow_dispatch`, or PR labels `benchmarks`,
     `full-ci`, `release-check`.
   - Command:
     `cargo bench -p hl7v2-bench -- --sample-size 10 --warm-up-time 1 --measurement-time 1 --noplot`
   - Uploads `benchmark-results` artifact (30-day retention).
   - Command failures fail the `Benchmarks` job, but `benchmarks` is not
     aggregated into `CI Success`.

7. **`ci-success` (`CI Success`, needs `fast`, `standard`, `msrv-smoke`, `matrix-test`)**
   - Runs with `if: always()`.
   - Requires `fast`, `standard`, and `msrv-smoke` to report `success`, and
     `matrix-test` to report `success` or `skipped`.

### `.github/workflows/coverage.yml` - Coverage Reports

Dedicated routed workflow for execution-surface coverage using `cargo-llvm-cov`
and `cargo-nextest` (installed via `taiki-e/install-action@v2`) on Rust `1.95`
with `llvm-tools-preview`. See [docs/ci/coverage.md](ci/coverage.md) for the
full claim boundary.

- **Routing:** Runs on `push` to `main` (path-scoped), `workflow_dispatch`, or
  path-scoped PRs labeled `coverage` or `full-ci`.
- **Execution:** Runs `cargo llvm-cov nextest --workspace --locked --all-features -E 'not binary(bdd_tests)' --no-report` (Cucumber `bdd_tests` use a custom harness and run in `ci.yml` `standard`), then generates and validates non-empty `coverage.json`, `coverage.txt`, and `lcov.info`.
- **Codecov upload:** Uploads `lcov.info` with flag `rust-core` only when
  `CODECOV_TOKEN` is configured (`fail_ci_if_error: true` on `push`, `false` on
  PR/dispatch).
- **Receipt & artifact:** Writes `target/coverage/coverage-receipt.json`
  documenting explicit claim boundaries (`execution_surface_only`, not HL7
  conformance, clinical safety, mutation adequacy, fuzz proof, Python binding
  validation, or publish readiness) and uploads `coverage-report` (14-day
  retention).

### `.github/workflows/nightly.yml` - Nightly Tests

Runs daily at `02:00 UTC` (`0 2 * * *`) and via `workflow_dispatch`.

#### Jobs:

1. **`fuzz-tests`** - Nightly Rust + `cargo-fuzz` (`0.13.2`), matrix targets
   `parser`, `value_source`, `mllp_codec`, `escape`. Checks `cargo fuzz list`
   and skips targets not present in the repository. The fuzz step sets
   `continue-on-error: true`; crashes upload `fuzz-crash-<target>` (30-day
   retention).
2. **`mutation-tests`** - Runs on `schedule` or when `run_mutation == true`.
   Installs `cargo-mutants` (`26.1.2`), runs
   `cargo mutants --workspace --timeout 300 --output target/nightly-mutation --no-shuffle`,
   fails the job on missed mutants or errors, and uploads `mutation-report`
   (30-day retention).
3. **`extended-property-tests`** - Runs
   `PROPTEST_CASES=10000 cargo test -p hl7v2 --all-features property_tests -- --nocapture`.
4. **`security-audit`** - Runs `cargo audit` (with documented ignore IDs and
   `--deny warnings`) and `cargo deny check advisories licenses bans sources`.
5. **`docs`** - Builds `cargo doc --workspace --all-features --no-deps --document-private-items`
   and uploads `api-docs` (7-day retention).
6. **`nightly-summary`** - Runs with `if: always()` after `fuzz-tests`,
   `mutation-tests`, `extended-property-tests`, and `security-audit`; fails the
   workflow if any of those four jobs reports `failure`.

### `.github/workflows/security.yml` - Security

Runs on `push` (`main`), `pull_request` (`main`), and weekly on Sunday
(`0 0 * * 0`).

- **`audit`:** `cargo-audit` (`0.22.1`) with `--deny warnings`; uploads
  `audit-report` on failure.
- **`deny`:** `EmbarkStudios/cargo-deny-action@v2` (`check`).
- **`sast`:** Semgrep container (`returntocorp/semgrep` pinned by tag and
  digest) uploading SARIF via `github/codeql-action/upload-sarif@v4`.
- **`clippy-security`:** `cargo clippy --all-targets --all-features` with
  additional security/pointer/safety lints and `-D warnings`.
- **`license-check`:** Rejects stale permissive license references outside
  explicitly exempted files so the repository remains AGPL-3.0-or-later.
- **`secrets-scanning`:** TruffleHog OSS (`--only-verified`).
- **`trivy-scan`:** Trivy filesystem scan (`CRITICAL,HIGH`, ignoring unfixed).

### `.github/workflows/contracts.yml` - API Contracts

Path-scoped to `api/**`, `schemas/**`, `profiles/**`, `fixtures/evidence/**`,
`config.example.toml`, `config/**`, `.spectral.yml`, `buf.gen.yaml`,
`xtask/**`, and `.github/workflows/contracts.yml` (plus `workflow_dispatch`).

- **`validate-openapi`:** Lints `api/openapi/hl7v2-api-v1.yaml` with Spectral,
  builds HTML docs with Redocly, and uploads `api-docs`.
- **`validate-proto`:** Lints `api/proto` with Buf, runs breaking-change checks
  on PRs against the base branch, and generates proto docs via `buf.gen.yaml`.
- **`schema-validation`:** Validates profile, config, and canonical message
  schemas with `ajv-cli`, compiles all `schemas/**/*.schema.json` files, and
  runs `cargo run -p xtask -- evidence-schema-check`.

### `.github/workflows/ripr.yml` and `.github/workflows/mutation.yml` - Exposure & Targeted Mutation

- **`ripr.yml`** runs on path-scoped PRs and `workflow_dispatch` with
  `continue-on-error: true`. It runs `xtask badges --check`, `ripr-pr`,
  `ripr-review-comments`, `ripr-pr-summary`, `ripr-annotations`, and
  `impacted-evidence`, uploading `ripr-pr-evidence` (14-day retention).
- **`mutation.yml`** runs a `plan` job to check whether changed files match
  high-risk HL7 packs (`parser-core`, `mllp-network`, `profile-validation`,
  `safe-analysis-redaction`, `evidence-contracts`, `server-api`,
  `python-binding`) or PR labels (`mutation`, `full-ci`, `release-check`). When
  selected (or manually dispatched), `targeted-mutation` runs advisory
  `cargo-mutants` scoped to `--in-diff` (PRs) or `--file <file_glob>` (manual)
  and uploads `targeted-mutation` (14-day retention).

### Python Distribution Lanes

- **`.github/workflows/python-wheels.yml`:** Path-scoped `push`/`pull_request`
  (`main`) and `workflow_dispatch`. Builds the `hl7v2` wheel from
  `crates/hl7v2-python` with `maturin==1.13.1` on `ubuntu-latest`,
  `windows-latest`, and `macos-latest` (Python `3.13`, Rust `1.95.0`), installs
  it, runs `tests/python_smoke/smoke.py`,
  `tests/python_smoke/evidence_workflow_guide.py`, and
  `tests/python_smoke/dirty_evidence_workflow.py`, and uploads
  `python-wheel-<os>-py3.13` (7-day retention). Does not publish.
- **`.github/workflows/python-testpypi.yml`:** Manual-only (`workflow_dispatch`).
  Default dispatch builds and smoke-tests the wheel without publishing.
  `diagnose_trusted_publisher=true` records `audience=pypi` OIDC claims in the
  `testpypi` environment without uploading. `publish_to_testpypi=true` publishes
  from `refs/heads/main` via Trusted Publishing (`id-token: write`) and runs
  `cargo run -p xtask -- python-public-registry-proof --index testpypi`.
- **`.github/workflows/python-pypi.yml`:** Manual-only (`workflow_dispatch`).
  Default dispatch builds and smoke-tests without publishing.
  `publish_to_pypi=true` requires `refs/heads/main` and a `testpypi_proof_url`
  pointing to a passing `Python TestPyPI Proof` run on the same commit, publishes
  from the `pypi` environment via Trusted Publishing (`id-token: write`), and
  runs `cargo run -p xtask -- python-public-registry-proof --index pypi`.

Local policy rail:

```bash
cargo run -p xtask -- check-python-publish-policy
```

### `.github/workflows/server-smoke.yml` - Server Docker Smoke

Path-scoped `push`/`pull_request` (`main`) and `workflow_dispatch`. Validates
`infrastructure/docker/docker-compose.yml`, starts the checked-in Compose
stack with `HL7V2_API_KEY=dev-secret`, runs `python tests/server_smoke/smoke.py`,
prints container logs on failure, and tears the stack down with `down -v`.

### `.github/workflows/release-readiness.yml` and `.github/workflows/publish.yml`

- **`release-readiness.yml`** runs on `push` to `release/**` and
  `workflow_dispatch` using Rust `1.95.0`. It executes formatting, check,
  Clippy, workspace and doc tests (`--locked --all-features`), policy checks
  (`check-lint-policy`, `check-no-panic-family`, `check-file-policy`,
  `check-ci-lane-whitelist`), `evidence-schema-check`, contract workflow
  coverage checks, `publish-plan`, `publish-dry-run --workspace-patches --allow-dirty`,
  and `check-python-publish-policy`.
- **`publish.yml`** is manual-only (`workflow_dispatch`). It prints
  `xtask publish-plan` and executes `xtask publish --yes` only when
  `execute=true` and `CARGO_REGISTRY_TOKEN` is configured.

### `.github/workflows/droid.yml` - Factory Droid Manual Review

Optional manual review automation triggered only by explicit `@droid` mentions
in PR comments or review text (`@droid security --full` is excluded). Requires
the Factory Droid GitHub App and `FACTORY_API_KEY`. It does not add a status
check to ordinary PRs.

### Markdown Local-Link and Current-Doc Drift Policy

```bash
cargo run -p xtask -- check-doc-links
```

Scans tracked and untracked non-ignored Markdown files outside generated/vendor
directories, verifying that:

- relative local links resolve to case-exact checked-in targets inside the
  workspace; and
- current (non-historical) documentation does not drift to retired workspace
  package names, missing `.github/workflows/*.yml` paths, obsolete GitHub
  Actions major versions, or obsolete server environment variables.

Historical, audit, ADR, release, plan, proposal, and governance documents are
explicitly exempted so archival records remain intact. `xtask gate --check`
and `xtask gate --check --changed` invoke this check automatically.

## Manual Triggers (`workflow_dispatch`)

| Workflow | Inputs (verified against workflow YAML) |
| --- | --- |
| `ci.yml` | None |
| `pr-gate.yml` | None |
| `ci-policy.yml` | None |
| `coverage.yml` | None (Codecov upload runs automatically when `CODECOV_TOKEN` is configured) |
| `contracts.yml` | None |
| `ripr.yml` | None |
| `server-smoke.yml` | None |
| `release-readiness.yml` | None |
| `nightly.yml` | `fuzz_duration` (string, default `'300'`), `run_mutation` (boolean, default `true`) |
| `mutation.yml` | `file_glob` (string, default `'crates/hl7v2/src/parser/**/*.rs'`) |
| `publish.yml` | `from` (string, optional), `execute` (boolean, required, default `false`) |
| `python-wheels.yml` | None |
| `python-testpypi.yml` | `publish_to_testpypi` (boolean, default `false`), `diagnose_trusted_publisher` (boolean, default `false`) |
| `python-pypi.yml` | `publish_to_pypi` (boolean, default `false`), `testpypi_proof_url` (string, default `""`) |

## Caching Strategy

Rust workflows use `Swatinem/rust-cache@v2` with job-, OS-, and
toolchain-scoped `shared-key` values (often keyed on `Cargo.lock`). Most CI
jobs restrict cache writes via `save-if: ${{ github.ref == 'refs/heads/main' }}`
so PRs reuse `main` caches without polluting them. Cache retention and eviction
are governed by GitHub Actions' standard cache limits rather than a
repository-controlled fixed-day retention contract.

## Concurrency Control

Concurrency cancellation is configured per workflow rather than universally:

| Policy | Workflows | Behavior |
| --- | --- | --- |
| **Conditional (`pull_request` + `synchronize` only)** | `ci.yml`, `pr-gate.yml`, `pr-plan.yml`, `ci-policy.yml`, `security.yml`, `contracts.yml`, `ripr.yml`, `mutation.yml` | Cancels stale runs when new commits are pushed to a PR; does **not** cancel `push`, `label`, `merge_group`, `schedule`, or manual runs. |
| **Always cancel (`cancel-in-progress: true`)** | `coverage.yml`, `nightly.yml`, `python-wheels.yml`, `server-smoke.yml` | Cancels in-progress runs in the same concurrency group when a newer run starts. |
| **Never cancel (`cancel-in-progress: false`)** | `publish.yml`, `release-readiness.yml`, `python-testpypi.yml`, `python-pypi.yml`, `droid.yml` | Preserves in-progress release, publish, and manual review runs to completion. |

## Failure Handling

- **`fast` (`Fast Checks`):** Single non-matrix job; stops on the first failing
  step (note: `fail-fast` is a matrix strategy option and is not set on `fast`).
- **Matrix jobs (`matrix-test`, `fuzz-tests`, `wheel-smoke`):** Configure
  `strategy.fail-fast: false` so all platform/target failures are reported.
- **Advisory / `continue-on-error` lanes:** `ripr.yml` sets
  `continue-on-error: true` at the job level; `nightly.yml` sets
  `continue-on-error: true` on the fuzz execution step; `mutation.yml` exits
  `0` after writing an advisory summary.
- **Summary jobs:** `ci-success` (`ci.yml`), `PR Gate Success` (`pr-gate.yml`),
  and `nightly-summary` (`nightly.yml`) run with `if: always()` and exit
  non-zero when any required upstream job fails.

## Artifacts

| Workflow | Artifact | Retention | Contents |
| --- | --- | --- | --- |
| `ci.yml` | `benchmark-results` | 30 days | Criterion benchmark output (`benchmark-results.txt`) |
| `pr-plan.yml` | `ci-plan` | 7 days | PR classification and LEM estimate (`target/ci/ci-plan.json`) |
| `coverage.yml` | `coverage-report` | 14 days | `coverage.json`, `coverage.txt`, `lcov.info`, `target/coverage/coverage-receipt.json` |
| `contracts.yml` | `api-docs` | Default | Generated Redocly OpenAPI HTML (`docs/api-reference.html`) |
| `ripr.yml` | `ripr-pr-evidence` | 14 days | RIPR PR evidence, review comments, badges, impacted-evidence outputs |
| `mutation.yml` | `mutation-plan`, `targeted-mutation` | 14 days | Changed-file plan, diff, advisory summary, and `mutants.out/` |
| `nightly.yml` | `fuzz-crash-*`, `mutation-report`, `api-docs` | 30 / 30 / 7 days | Fuzz crash inputs (on failure), `mutants.out/`, and rustdoc output |
| `security.yml` | `audit-report` | Default | `cargo audit --json` output (uploaded on failure) |
| `python-wheels.yml` | `python-wheel-*` | 7 days | Smoke-tested Python wheels per OS |
| `python-testpypi.yml` | `python-testpypi-wheel` | 7 days | Built wheel for TestPyPI proof |
| `python-pypi.yml` | `python-pypi-wheel` | 7 days | Built wheel for production PyPI release proof |

## Secrets and Authentication

| Credential | Purpose | Used By |
| --- | --- | --- |
| `GITHUB_TOKEN` | Built-in GitHub API and SARIF upload access | Built-in, automatic |
| `CODECOV_TOKEN` | Optional Codecov upload authentication | `coverage.yml` (skipped cleanly when unset) |
| `CARGO_REGISTRY_TOKEN` | crates.io publishing | `publish.yml` (only when `execute=true`) |
| `FACTORY_API_KEY` | Factory Droid manual review | `droid.yml` (optional manual workflow) |
| GitHub OIDC (`id-token: write`) | PyPI / TestPyPI Trusted Publishing (no static PyPI secrets) | `python-testpypi.yml`, `python-pypi.yml` (publish jobs only) |

Codecov dashboard (when `CODECOV_TOKEN` is configured):
<https://codecov.io/gh/EffortlessMetrics/hl7v2-rs>.

## Local CI-Equivalent Commands

Run these commands locally before pushing to mirror the active CI lanes:

```bash
# Strict local gate (fmt, clippy, policy checks, tests, doc links)
cargo run -p xtask -- gate --check
# or:
just gate-check

# Policy checks individually
cargo run -p xtask -- check-lint-policy
cargo run -p xtask -- check-no-panic-family
cargo run -p xtask -- check-file-policy
cargo run -p xtask -- check-doc-links
cargo run -p xtask -- check-ci-lane-whitelist

# Integration and BDD tests (matching ci.yml standard job)
cargo test --test '*' --workspace --all-features
cargo test --test bdd_tests -p hl7v2-cli
cargo test --test bdd_tests -p hl7v2-server

# Limited property tests (matching ci.yml standard job)
PROPTEST_CASES=100 cargo test -p hl7v2 --all-features property_tests

# MSRV compile smoke (matching ci.yml msrv-smoke job)
cargo +1.95.0 check --workspace --all-features

# Bounded benchmark smoke (matching ci.yml benchmarks job)
cargo bench -p hl7v2-bench -- --sample-size 10 --warm-up-time 1 --measurement-time 1 --noplot
```

## Related Documentation

- [Testing Guide](../TESTING.md) (current executable testing guidance)
- [Development Guide](../DEVELOPMENT.md) (setup and local `xtask` / `just` workflow)
- [CI Lane Inventory](ci/inventory.md)
- [Branch Protection](ci/branch-protection.md)
- [Coverage Policy](ci/coverage.md)
- [Test Evidence Lanes](ci/test-evidence-lanes.md)
- [Contributing Guide](../CONTRIBUTING.md)
- [Historical Testing Architecture](TESTING_ARCHITECTURE.md) *(historical design document from the pre-collapse 26-crate era; non-normative)*
