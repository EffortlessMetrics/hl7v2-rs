# Nix Flake Usage Guide

This project uses [Nix flakes](https://nixos.wiki/wiki/Flakes) for reproducible builds and development environments.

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
- **Rust toolchain**: Pinned to the exact channel, profile, and components in `rust-toolchain.toml` (currently Rust `1.95.0` with `rustfmt` and `clippy`), plus `rust-src` and `rust-analyzer` as development additions
- **Cargo extensions**: watch, edit, audit, outdated, llvm-cov, nextest, expand, deny
- **Code generation**: `protobuf` (`protoc` exposed via `PROTOC`) for `hl7v2-server` gRPC bindings
- **Schema validation**: Node.js, ajv-cli for YAML schema validation
- **BDD testing**: Cucumber for behavior-driven development
- **Infrastructure tools**: Docker Compose, kubectl, k9s
- **Policy as code**: Open Policy Agent (OPA)
- **Observability**: Prometheus, Grafana
- **Utilities**: jq, yq, just, watchexec, gh

The shell also:
- Configures the tracked `.githooks/` workflow automatically when the repository hooks are present
- Displays helpful command reference
- Configures `PROTOC`, `RUST_SRC_PATH`, and `RUST_BACKTRACE`

### CI Shell (Minimal)

For CI environments, use the minimal shell:

```bash
nix develop .#ci
```

Includes only:
- Pinned Rust toolchain from `rust-toolchain.toml` (`rustfmt`, `clippy`)
- Native build inputs (`protobuf` with `PROTOC`)
- Schema validation (`ajv-cli`)

### Building

Build the aggregate Rust product package (`hl7v2-cli` and `hl7v2-server`):

```bash
nix build
```

Build a specific package:

```bash
nix build .#hl7v2-cli     # CLI executable (bin/hl7v2-cli)
nix build .#hl7v2-server  # HTTP/REST and gRPC server executable (bin/hl7v2-server)
nix build .#default       # Aggregate of hl7v2-cli and hl7v2-server
nix build .#docker        # Layered server container image (Linux)
```

The primary Rust package outputs do not build `hl7v2-examples` or the `hl7v2-python` binding backend.

### Running

Run the CLI or server directly:

```bash
nix run .#hl7v2-cli -- --help
HL7V2_API_KEY="$(openssl rand -base64 32)" BIND_ADDRESS="127.0.0.1:8080" nix run .#hl7v2-server
```

### Docker Image

Build the layered server image with Nix (on Linux):

```bash
nix build .#docker
docker load < result
docker run --rm -p 8080:8080 -e HL7V2_API_KEY="$(openssl rand -base64 32)" -e HL7V2_CORS_ALLOWED_ORIGINS="https://app.example" hl7v2-rs:1.5.0
```

The Nix Docker image:
- Is built from `packages.hl7v2-server` plus CA certificates (`pkgs.cacert`)
- Uses the workspace package version as its tag
- Exposes `8080/tcp` and sets `BIND_ADDRESS=0.0.0.0:8080` and `RUST_LOG=info`
- Intentionally does not embed a default `HL7V2_API_KEY`; operators must supply authentication configuration at runtime

### Checks

Run flake checks (package builds, formatting, clippy, and unit tests):

```bash
nix flake check
```

Individual checks (example on `x86_64-linux`):

```bash
nix build .#checks.x86_64-linux.hl7v2-cli     # CLI package build
nix build .#checks.x86_64-linux.hl7v2-server  # Server package build
nix build .#checks.x86_64-linux.format        # Format check
nix build .#checks.x86_64-linux.clippy        # Workspace clippy (excluding hl7v2-python)
nix build .#checks.x86_64-linux.test          # Primary product crate unit tests
nix build .#checks.x86_64-linux.docker        # Server image build (Linux only)
```

## Flake Outputs

### Packages

- **`packages.hl7v2-cli`**: Builds `-p hl7v2-cli --bin hl7v2-cli` and verifies `$out/bin/hl7v2-cli`
- **`packages.hl7v2-server`**: Builds `-p hl7v2-server --bin hl7v2-server` and verifies `$out/bin/hl7v2-server`
- **`packages.default`**: `symlinkJoin` aggregate containing `hl7v2-cli` and `hl7v2-server`
- **`packages.docker`**: Layered Docker image built from `packages.hl7v2-server` and `pkgs.cacert`

### Development Shells

- **`devShells.default`**: Full development environment with `rust-src`, `rust-analyzer`, and local tooling
- **`devShells.ci`**: Minimal environment with the `rust-toolchain.toml` toolchain, `protobuf`, and `ajv-cli`

### Checks

- **`checks.hl7v2-cli`** / **`checks.hl7v2-server`**: Explicit product package builds
- **`checks.format`**: `cargo fmt --all -- --check`
- **`checks.clippy`**: `cargo clippy --locked --workspace --exclude hl7v2-python --all-targets --all-features -- -D warnings`
- **`checks.test`**: `cargo test --locked` unit tests for `hl7v2` (`--all-features`), `hl7v2-cli`, and `hl7v2-server`
- **`checks.docker`** (Linux only): Builds the `packages.docker` server image

## Reproducibility

### Pinned Dependencies

The flake pins nixpkgs and overlays via `flake.lock`:

```bash
# Update all inputs
nix flake update

# Update specific input
nix flake update nixpkgs
nix flake update rust-overlay
```

### Rust Toolchain

`flake.nix` derives the Rust version, profile, and base components directly from `rust-toolchain.toml` via [rust-overlay](https://github.com/oxalica/rust-overlay):

```nix
rustToolchainToml = builtins.fromTOML (builtins.readFile ./rust-toolchain.toml);
rustVersion = rustToolchainToml.toolchain.channel;
rustProfile = rustToolchainToml.toolchain.profile;
rustComponents = rustToolchainToml.toolchain.components;

rustToolchain = pkgs.rust-bin.stable.${rustVersion}.${rustProfile}.override {
  extensions = rustComponents;
};
```

`devShells.default` extends this toolchain with `rust-src` and `rust-analyzer`.

### Native Dependency Boundary

The default HTTP/TLS stack uses pure `rustls` and does not require OpenSSL or `pkg-config`:

- **Native build inputs**: `rustToolchain`, `protobuf` (with `PROTOC` pointing to `${pkgs.protobuf}/bin/protoc`)
- **Darwin-specific link inputs**: `Security` and `CoreFoundation` frameworks

## Platform Support

`flake.nix` uses `flake-utils.lib.eachDefaultSystem` to generate outputs for:
- **Linux**: `x86_64-linux`, `aarch64-linux`
- **macOS**: `x86_64-darwin`, `aarch64-darwin`

Generating flake outputs for a system does not by itself prove that every system is continuously tested in CI; `packages.docker` and `checks.docker` are Linux container outputs, and hosted CI currently validates the primary Rust workspace via `.github/workflows/ci.yml` and the Docker sidecar via `.github/workflows/server-smoke.yml`.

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

### Changing the Rust Toolchain Version

Update `rust-toolchain.toml` (and `Cargo.toml` MSRV when appropriate). Because `flake.nix` reads `rust-toolchain.toml` directly, the Nix toolchain follows automatically without editing a second version literal.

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
# Check flake syntax and checks
nix flake check --show-trace

# Show flake outputs
nix flake show

# Show flake metadata
nix flake metadata
```

### Build Failures

```bash
# Build with verbose output
nix build .#hl7v2-server --print-build-logs

# Build with trace on error
nix build .#hl7v2-server --show-trace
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

## References

- [Nix Flakes Guide](https://nixos.wiki/wiki/Flakes)
- [Rust Overlay Documentation](https://github.com/oxalica/rust-overlay)
- [Nix Pills](https://nixos.org/guides/nix-pills/) - In-depth Nix tutorial
- [Zero to Nix](https://zero-to-nix.com/) - Gentle introduction to Nix
- [Nix Package Search](https://search.nixos.org/packages) - Find packages

## License

This flake configuration is part of the hl7v2-rs project and is licensed under AGPL-3.0-or-later.
