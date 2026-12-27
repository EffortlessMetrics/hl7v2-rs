# Development Guide

Get up and running with `hl7v2-rs` development.

## Prerequisites

The CI-verified setup path uses the checked-in `rust-toolchain.toml` (Rust
`1.95.0` with `rustfmt` and Clippy) and `xtask`:

- Rust `1.95.0` with `rustfmt` and Clippy (automatically selected by `rustup`
  from `rust-toolchain.toml`).
- `just`, if you want to run the documented short commands:
  `cargo install just`.
- Optional quality tools used by local workflows:
  `cargo install cargo-nextest cargo-deny cargo-audit`.

An optional Nix development shell (`nix develop`) is also provided via
`flake.nix` for convenience, though GitHub Actions CI does not currently run
Nix builds or `nix flake check` (flake/CI parity is tracked in issue #264; see
[NIX_USAGE.md](NIX_USAGE.md)).

The checked-in `.editorconfig` keeps editor defaults aligned with repository
formatting: UTF-8, LF line endings, final newlines, rustfmt-compatible Rust
indentation, and two-space YAML/JSON indentation.

Every `just <task>` entry in this guide has an equivalent
`cargo run -p xtask -- <task>` form. For example, use
`cargo run -p xtask -- setup` if `just` is not installed yet.

The default workspace HTTP client path uses rustls. Fresh non-Nix builds should
not need OpenSSL or `pkg-config` just to run the Rust test graph. If a platform
or local feature reports an OpenSSL/pkg-config error, use `nix develop` or
install the platform packages before retrying:

- Ubuntu/Debian: `sudo apt-get install pkg-config libssl-dev`
- Fedora/RHEL: `sudo dnf install pkgconf-pkg-config openssl-devel`
- macOS/Homebrew: `brew install pkg-config openssl`

## Quick Start

### 1. Setup Environment

Ensure Rust `1.95.0` is active (via `rustup` reading `rust-toolchain.toml`), or
optionally enter the Nix development shell if you have Nix with flakes enabled
(note: Nix CI parity is tracked under issue #264):

```bash
nix develop
```

### 2. Repository Setup

Activate the automated git hooks and prepare the workspace:

```bash
just setup
# or, without just:
cargo run -p xtask -- setup
```

### 3. Verify Everything

Run the gate command to verify formatting, lints, and tests:

```bash
just gate
# or:
cargo run -p xtask -- gate
```

## Unified Development Workflow

We use `just` as the primary entry point. It wraps `cargo xtask` for complex
automation.

### Basic Loop

| Command | Action |
| --- | --- |
| `just lint-fix` | Mutating. Auto-formats code and applies safe clippy fixes. |
| `just gate` | Fast local CI preview. Checks fmt, clippy, and compiles tests. |
| `just gate-check` | Strict CI-parity gate. No mutations allowed. |
| `just gate-changed` | Faster checks for crates impacted by your changes. |
| `just test` | Runs all tests using `cargo-nextest` when available, otherwise `cargo test`. |

### Adding New Implementation

Normal feature work should add modules under `crates/hl7v2/src`. Add a new
workspace crate only when the design needs a separate product, binary, service,
foreign-language binding, benchmark, test, or tool boundary.

### Documentation

```bash
just docs        # Build and open workspace documentation
just docs-build  # Build docs without opening, for CI
```

### Quality And Security

```bash
just audit       # Run security vulnerability scan and license check
just outdated    # Check for outdated dependencies
just bench       # Run all benchmarks
```

## Project Structure

The project is a Cargo workspace with one public Rust library crate, two public
Rust wrapper crates, a separate Python binding lane, and private test/tool
crates:

1. **Library**: `hl7v2`, which owns parser, writer, query, transport,
   conformance, synthetic, lifecycle, and operational modules.
2. **Rust products**: `hl7v2-server` and `hl7v2-cli`, which depend on `hl7v2`.
3. **Python lane**: `hl7v2-python`, a publishable binding backend crate that
   remains outside the primary Rust product graph and is released only with
   separate binding-backend receipts.
4. **Internal support**: `hl7v2-e2e-tests`, `hl7v2-test-utils`, `hl7v2-bench`,
   `xtask`, and the root examples package.

## Agent Workflow

If you are an AI agent, follow this loop:

1. Perform your edits.
2. Run `just lint-fix` when the lane allows mutating fixes.
3. Run `just gate-check` before opening a PR.
4. Do not rely on CI to discover lint or formatting errors.

## Testing Tips

### Focused Testing

```bash
# Test the canonical library crate
cargo test -p hl7v2

# Run a specific test with output
cargo test test_name -- --nocapture
```

### Integration And E2E

Integration tests live in `tests/` directories within retained crates.
End-to-end tests involving the CLI and network are in
`crates/hl7v2-e2e-tests`.

## Related Guides

- [Testing Guide](TESTING.md) — unit, integration, BDD, property, benchmark, and coverage commands
- [CI Pipeline](docs/CI_PIPELINE.md) — GitHub Actions workflows, routed lanes, and local equivalents
- [Coverage Policy](docs/ci/coverage.md) — `cargo-llvm-cov` workflow and claim boundaries
- [Nix Usage](NIX_USAGE.md) — optional Nix flake shell and current CI-parity status (#264)
- [ADRs](docs/adr/) — durable architecture decisions; review them before proposing significant architectural changes
