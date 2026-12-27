# HL7 v2 Rust Workspace - Testing Architecture (Historical Design)

**Version:** 1.0  
**Created:** 2026-02-24  
**Status:** Historical Design Document (Non-Normative)

> [!WARNING]
> **Historical archive — do not copy commands, manifests, or code samples from this file.**
>
> This document records the original February 2026 testing architecture proposed
> when the workspace had 26 microcrates. The workspace was later collapsed to
> the current eight-member layout (`hl7v2`, `hl7v2-cli`, `hl7v2-server`,
> `hl7v2-python`, `hl7v2-bench`, `hl7v2-e2e-tests`, `hl7v2-test-utils`,
> `xtask`) and a routed GitHub Actions workflow graph.
>
> Use the current normative guides instead:
> - **Executable testing guide & panic-free samples:** [../TESTING.md](../TESTING.md)
> - **Current CI workflows, triggers, and commands:** [CI_PIPELINE.md](CI_PIPELINE.md)
> - **Current routed evidence lanes:** [ci/test-evidence-lanes.md](ci/test-evidence-lanes.md)
> - **Current coverage workflow and claim boundaries:** [ci/coverage.md](ci/coverage.md)
> - **Current Rust module and package surface:** [architecture/module-map.md](architecture/module-map.md)
> - **Crate-surface collapse decision:** [adr/0015-collapse-public-crate-surface.md](adr/0015-collapse-public-crate-surface.md)

---

## Historical Summary

This design established the multi-layer testing philosophy that guided the
project's test stack before the crate-surface collapse:

1. **Shared test utilities (`hl7v2-test-utils`):** Centralize sample HL7
   fixtures, fluent message builders, HL7 assertions, and mock network helpers
   in one internal dev-dependency crate rather than duplicating fixtures across
   crates.
2. **Layered verification:** Combine built-in Rust unit/integration tests,
   Cucumber-rs BDD scenarios, `proptest` property-based tests, Criterion
   benchmarks (`hl7v2-bench`), and nightly deep checks (`cargo-mutants`,
   extended property tests, security audits).
3. **Staged CI feedback:** Separate fast feedback (formatting, lints, unit and
   doc tests) from integration/BDD checks, multi-OS/toolchain compatibility,
   and deeper scheduled/routed verification.

## What Changed After This Design

Several concrete assumptions in the original 2026-02-24 draft were superseded:

| Original 2026-02-24 Design | Current Workspace Reality |
| --- | --- |
| 26 microcrates with per-crate `Cargo.toml` wiring | Consolidated 8-member workspace with canonical `hl7v2` library crate ([module-map.md](architecture/module-map.md)). |
| Copy-pasteable test snippets using `.unwrap()` / `.expect()` | Workspace Clippy policy denies `unwrap_used` and `expect_used` (`Cargo.toml`, [NO_PANIC_POLICY.md](NO_PANIC_POLICY.md)). |
| Fixed 4-stage CI with coverage inside `extended` | Routed GitHub Actions graph with dedicated `coverage.yml` (`cargo-llvm-cov`), `pr-gate.yml`, `msrv-smoke` (Rust `1.95`), `ripr.yml`, `mutation.yml`, and `contracts.yml` ([CI_PIPELINE.md](CI_PIPELINE.md)). |
| Proposed `insta` snapshot testing and per-crate fuzz targets | `insta` is not a workspace dependency; golden evidence verification uses `fixtures/evidence/` and `cargo run -p xtask -- evidence-schema-check`. Nightly fuzzing checks `cargo fuzz list` and skips absent targets. |
| BDD tests targeting `hl7v2-core` | Active `bdd_tests` integration targets live in `hl7v2-cli` and `hl7v2-server`. |

## Preserved Design Rationale

The durable principles from this design that remain in effect today are:

- **Deterministic, PHI-free fixtures:** All committed test fixtures use
  synthetic data and deterministic seeds.
- **Shared utilities in `crates/hl7v2-test-utils`:** Reusable fixtures
  (`SampleMessages`), builders (`MessageBuilder`, `SegmentBuilder`),
  assertions (`assert_message_valid`, `assert_hl7_roundtrips`), mocks, and
  security/parity fixtures live in `hl7v2-test-utils`.
- **Descriptive test naming:** Tests follow `test_<unit>_<scenario>_<expected>`
  naming so failures explain which invariant broke.
- **Bounded PR feedback with deeper routed proof:** Fast policy, lint, unit,
  doc, integration, BDD, and MSRV checks run on ordinary PRs, while matrix,
  extended property tests, benchmarks, coverage, and mutation lanes are routed
  by branch, path, label, or schedule.

Obsolete copy-pasteable microcrate manifests, retired crate paths, panic-based
code snippets, and superseded YAML templates were intentionally removed from
this archive to prevent accidental reuse. Refer to git history if the full
pre-collapse draft is needed for archaeology, and use [../TESTING.md](../TESTING.md)
and [CI_PIPELINE.md](CI_PIPELINE.md) for all current development work.
