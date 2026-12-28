# Nix Flake Usage Guide

This project provides an optional [Nix flake](https://nixos.wiki/wiki/Flakes)
(`flake.nix`) for local development shells and Nix-based package builds.

> [!NOTE]
> **Current CI status (tracked in issue #264):** GitHub Actions CI does not
> currently run `nix build` or `nix flake check`. The active CI-verified
> toolchain is Rust `1.95.0` pinned in `rust-toolchain.toml` (whereas
> `flake.nix` currently selects `rust-bin.stable.latest`). Do not treat Nix
> outputs as proven CI-parity or bit-for-bit release receipts until #264 lands.
> For the CI-verified local workflow, see [DEVELOPMENT.md](DEVELOPMENT.md) and
> [docs/CI_PIPELINE.md](docs/CI_PIPELINE.md).

## Prerequisites

Install Nix with flakes enabled:

```bash
# Install Nix (if not already installed)
sh <(curl -L https://nixos.org/nix/install) --daemon

# Enable flakes (add to ~/.config/nix/nix.conf or /etc/nix/nix.conf)
experimental-features = nix-command flakes
```

## Quick Start

### Development Shell

Enter the development environment with all tools:

```bash
nix develop
```

This provides:
- **Rust toolchain**: Latest stable with rust-analyzer, clippy, rustfmt
- **Cargo extensions**: watch, edit, audit, outdated, llvm-cov, nextest
- **Schema validation**: Node.js, ajv-cli for YAML schema validation
- **BDD testing**: Cucumber for behavior-driven development
- **Infrastructure tools**: Docker Compose, kubectl, k9s
- **Policy as code**: Open Policy Agent (OPA)
- **Observability**: Prometheus, Grafana
- **Utilities**: jq, yq, just, watchexec

The shell also:
- Configures the tracked `.githooks/` workflow automatically when the repository hooks are present
- Displays helpful command reference
- Configures Rust environment variables

### CI Shell (Minimal)

For CI environments, use the minimal shell:

```bash
nix develop .#ci
```

Includes only:
- Rust toolchain
- Build dependencies
- Schema validation (ajv-cli)

### Building

Build all packages:

```bash
nix build
```

Build specific package:

```bash
nix build .#default      # Main package (all binaries)
nix build .#docker       # Docker image
```

### Running

Run the server directly:

```bash
nix run . -- server --host 0.0.0.0 --port 8080
```

### Docker Image

Build Docker image with Nix:

```bash
nix build .#docker
docker load < result
docker run -p 8080:8080 hl7v2-rs:1.5.0
```

The Nix Docker image tag follows the workspace package version.

### Checks

Run all checks (format, clippy, tests):

```bash
nix flake check
```

Individual checks:

```bash
nix build .#checks.x86_64-linux.format  # Format check
nix build .#checks.x86_64-linux.clippy  # Linting
nix build .#checks.x86_64-linux.test    # Tests
```

## Flake Outputs

### Packages

- **`packages.default`**: Main Rust package with all binaries
  - `hl7v2-server` - HTTP/REST API server
  - `hl7v2-cli` - Command-line interface
- **`packages.docker`**: Layered Docker image optimized for caching

### Development Shells

- **`devShells.default`**: Full development environment with all tools
- **`devShells.ci`**: Minimal environment for CI/CD pipelines

### Checks

- **`checks.build`**: Build succeeds
- **`checks.format`**: Code is properly formatted
- **`checks.clippy`**: No clippy warnings
- **`checks.test`**: All tests pass

## Reproducibility

### Pinned Dependencies

The flake pins all dependencies via `flake.lock`:

```bash
# Update all inputs
nix flake update

# Update specific input
nix flake update nixpkgs
nix flake update rust-overlay
```

### Rust Toolchain

Uses [rust-overlay](https://github.com/oxalica/rust-overlay) for precise Rust version control:

```nix
rustToolchain = pkgs.rust-bin.stable.latest.default.override {
  extensions = [ "rust-src" "rust-analyzer" "clippy" "rustfmt" ];
};
```

### Build Inputs

Native dependencies are explicitly listed:

- **Native build inputs**: `rustToolchain`, `pkg-config`, `openssl`
- **Build inputs**: `openssl`
- **Darwin-specific**: `Security`, `CoreFoundation` frameworks

## Cross-Platform Support

The flake supports:
- **Linux**: x86_64-linux, aarch64-linux
- **macOS**: x86_64-darwin, aarch64-darwin (Apple Silicon)

Darwin builds include necessary Apple SDK frameworks.

## Repository Hooks

When the tracked `.githooks/` directory is present, `nix develop` enables
Git's worktree configuration and sets the current worktree's `core.hooksPath`
to use it. The hooks delegate to the repository's `xtask` workflow, so Nix and
non-Nix development use the same behavior:

1. **Pre-commit**: `cargo run -p xtask -- hook-pre-commit`
2. **Pre-push**: `cargo run -p xtask -- hook-pre-push`

The pre-commit command only runs when staged Rust or Cargo files are present,
and it restages files after lint fixes. Run `just setup` (or
`cargo run -p xtask -- setup`) to configure the same hook path explicitly.

## CI/CD Integration

Active repository CI workflows under `.github/workflows/` currently use
`dtolnay/rust-toolchain@v1` rather than Nix; aligning and validating Nix in CI
is tracked under issue #264. For ad-hoc Nix evaluation locally or in external
pipelines, use `nix build` and `nix flake check`.

## Advanced Usage

### Direnv Integration

For automatic environment loading with [direnv](https://direnv.net/):

```bash
# .envrc
use flake
```

Then run:

```bash
direnv allow
```

Now `cd`-ing into the directory automatically loads the Nix environment.

### Custom Rust Version

To pin a specific Rust version in `flake.nix` (for example the workspace MSRV
`1.95.0`):

```nix
rustToolchain = pkgs.rust-bin.stable."1.95.0".default.override {
  extensions = [ "rust-src" "rust-analyzer" "clippy" "rustfmt" ];
};
```

Or use nightly:

```nix
rustToolchain = pkgs.rust-bin.nightly.latest.default.override {
  extensions = [ "rust-src" "rust-analyzer" "clippy" "rustfmt" ];
};
```

### Adding Development Tools

To add tools to the development shell, edit `devTools` in `flake.nix`:

```nix
devTools = with pkgs; [
  # ... existing tools ...

  # Add your tools
  ripgrep
  fd
  bat
];
```

## Troubleshooting

### Flake Evaluation Errors

```bash
# Check flake syntax
nix flake check --show-trace

# Show flake info
nix flake show

# Show flake metadata
nix flake metadata
```

### Build Failures

```bash
# Build with verbose output
nix build --print-build-logs

# Build with trace on error
nix build --show-trace
```

### Garbage Collection

Nix stores all builds in `/nix/store`. Clean up old builds:

```bash
# Remove build artifacts not referenced by any profile
nix-collect-garbage

# Remove all generations older than 7 days
nix-collect-garbage --delete-older-than 7d

# Aggressive cleanup (removes all old generations)
nix-collect-garbage -d
```

## Goals And Current Limits

- **Local convenience:** `nix develop` bundles Rust, Cargo extensions, schema
  tools, and infrastructure utilities in an isolated shell without modifying
  global host packages.
- **Locked inputs:** `flake.lock` pins nixpkgs and `rust-overlay` revisions in
  version control.
- **Current boundary:** CI parity (`nix flake check` vs. `.github/workflows/ci.yml`),
  Rust `1.95.0` alignment, and Nix container runtime validation are tracked in
  issue #264 and are not yet part of the active CI proof graph.

## References

- [Nix Flakes Guide](https://nixos.wiki/wiki/Flakes)
- [Rust Overlay Documentation](https://github.com/oxalica/rust-overlay)
- [Nix Pills](https://nixos.org/guides/nix-pills/) - In-depth Nix tutorial
- [Zero to Nix](https://zero-to-nix.com/) - Gentle introduction to Nix
- [Nix Package Search](https://search.nixos.org/packages) - Find packages

## License

This flake configuration is part of the hl7v2-rs project and is licensed under AGPL-3.0-or-later.
