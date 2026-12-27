# ADR-0005: Nix for Reproducible Builds

**Status**: Accepted

**Date**: 2025-11-19

**Deciders**: Architecture team

**Technical Story**: Development and CI environments exhibited inconsistencies across machines due to differing Rust toolchain versions, system library versions, and tool availability. A healthcare integration system demands reproducible builds to satisfy regulatory and operational requirements.

## Context

Building a healthcare integration system introduces several environmental challenges:

1. **Toolchain drift**: Developers on different machines may have different Rust versions. The project targets Rust edition 2024 with MSRV 1.95, and even minor version differences can cause compilation failures or behavioral changes.

2. **System library dependencies**: Native code generation (`protoc` for `hl7v2-server` gRPC bindings) and platform-specific link libraries (such as macOS frameworks) vary across Linux distributions, macOS, and Windows. The default HTTP/TLS path uses pure `rustls` rather than OpenSSL.

3. **Tool sprawl**: The development workflow requires 20+ tools beyond the Rust compiler: cargo extensions (watch, edit, audit, outdated, llvm-cov, nextest, expand, deny), schema validation (nodejs, ajv-cli), policy enforcement (open-policy-agent), BDD testing (cucumber), infrastructure management (docker-compose, kubectl, k9s), observability (prometheus, grafana), and utilities (jq, yq-go, just, watchexec, gh).

4. **CI/local parity**: Differences between local development environments and CI cause "works on my machine" failures. The CI pipeline runs formatting, clippy, tests, and schema validation, and all of these must pass locally before pushing.

5. **macOS portability**: macOS requires additional frameworks (Security, CoreFoundation) for TLS, and these must be conditionally included without breaking Linux builds.

6. **Container builds**: The project produces Docker images for `hl7v2-server` exposing its HTTP API (port 8080). Container image construction must be reproducible and minimal.

## Decision

We will use **Nix flakes** (`flake.nix`) as the single source of truth for development environments, CI dependencies, and container image builds.

The flake provides:

1. **Pinned Rust toolchain** via `oxalica/rust-overlay`, derived directly from `rust-toolchain.toml` (currently Rust `1.95.0` with `rustfmt` and `clippy`), with `rust-src` and `rust-analyzer` added in `devShells.default`.
2. **Explicit product packages**: `packages.hl7v2-cli`, `packages.hl7v2-server`, an aggregate `packages.default` joining those two Rust product binaries, and `packages.docker` built from `packages.hl7v2-server`.
3. **Two development shells**: `devShells.default` (full development with 20+ tools) and `devShells.ci` (minimal shell with the pinned toolchain, `protobuf`, and `ajv-cli`).
4. **Flake checks** (`nix flake check`): package builds, formatting, clippy (excluding `hl7v2-python`), primary crate unit tests, and (on Linux) the Docker image build. Note that hosted CI currently validates the workspace via `.github/workflows/ci.yml` and Docker Compose via `.github/workflows/server-smoke.yml`, rather than invoking Nix on every PR.

**Rationale:**

1. **Single-command setup**: `nix develop` provides a complete development environment with no manual installation steps.
2. **Exact reproducibility**: Nix's content-addressed store and lock file (`flake.lock`) ensure every developer and CI runner uses identical tool versions.
3. **Declarative specification**: All dependencies are declared in one file, making the environment auditable and reviewable.
4. **Cross-platform**: Nix handles platform-specific dependencies (macOS frameworks, Linux system libraries) through conditional expressions.
5. **CI parity**: The `devShells.ci` shell provides exactly what CI needs, and `nix flake check` runs the same gates locally.

## Consequences

### Positive

- **Eliminated environment drift**: Every developer gets identical Rust toolchain, OpenSSL, and tool versions regardless of their host OS or existing system packages.
- **Fast onboarding**: New contributors run `nix develop` and immediately have a working environment with all 20+ required tools.
- **CI/local parity**: `nix flake check` runs the same build, format, clippy, and test checks that CI runs, catching failures before push.
- **Minimal Docker images**: `dockerTools.buildLayeredImage` produces images containing only the compiled binary and its runtime dependencies, without a base OS layer or build tools.
- **Auditable supply chain**: `flake.lock` pins every transitive dependency to exact content hashes, providing a complete software bill of materials.
- **Platform abstraction**: The `eachDefaultSystem` helper generates outputs for all supported platforms (x86_64-linux, aarch64-linux, x86_64-darwin, aarch64-darwin) from a single definition.

### Negative

- **Nix learning curve**: Nix's functional language and concepts (derivations, overlays, flakes) have a steep learning curve for developers unfamiliar with the ecosystem.
- **Disk usage**: Nix stores every dependency version independently in `/nix/store`, consuming more disk space than shared system libraries.
- **Initial build time**: The first `nix develop` invocation downloads and builds all dependencies, which can take significant time on a fresh machine.
- **Windows limitations**: Nix does not natively support Windows. Windows developers must use WSL2, which adds a layer of indirection.
- **Nix installation required**: Unlike Makefiles or shell scripts, Nix itself must be installed, which requires root access or a user-level install.

### Neutral

- **Parallel to Cargo**: Cargo already manages Rust dependencies. Nix manages everything else (system libraries, non-Rust tools, container images). The two systems coexist without conflict.
- **Pre-commit hooks**: The shell hook configures Git worktree `core.hooksPath` to use the tracked `.githooks/` directory (which delegates to `xtask`), keeping Nix and non-Nix hook workflows aligned.

## Alternatives Considered

### Alternative 1: Docker-Only Development

**Pros:**
- Widely adopted and understood
- Works on Windows, macOS, and Linux
- Provides environment isolation
- Simpler mental model than Nix

**Cons:**
- Volume mounts for source code add filesystem overhead, especially on macOS
- IDE integration (rust-analyzer, debugger attachment) is more difficult inside containers
- Docker-in-Docker is needed for container image builds during development
- Rebuilding the development image after dependency changes is slow
- Docker images are not content-addressed; rebuilding from the same Dockerfile can produce different results

**Why not chosen:**
The developer experience cost of running IDE tooling inside Docker containers is too high. Volume mount performance on macOS degrades compile times significantly. Nix provides the same isolation guarantees while keeping tools native to the host.

### Alternative 2: Makefiles + Manual Tool Installation

**Pros:**
- No additional tooling required beyond `make`
- Familiar to most developers
- Works everywhere
- Zero learning curve

**Cons:**
- Cannot enforce tool versions; relies on each developer installing the right versions
- No mechanism to handle platform-specific dependencies declaratively
- "Works on my machine" is the inevitable outcome
- Maintaining install instructions for 20+ tools across Linux, macOS, and Windows is a documentation burden
- No reproducible container image building

**Why not chosen:**
With 20+ required tools and strict version requirements for a healthcare system, manual installation is error-prone and unenforceable. A single `nix develop` command replaces pages of setup documentation.

### Alternative 3: asdf/rtx (mise) Version Manager

**Pros:**
- Simpler than Nix; `.tool-versions` file specifies versions
- Growing ecosystem of plugins
- Easier learning curve
- Familiar to polyglot developers

**Cons:**
- Cannot manage system libraries (OpenSSL, macOS frameworks)
- No Docker image building capability
- Plugins are community-maintained and may lag behind releases
- Cannot provide CI-specific minimal environments
- No content-addressed caching; downloads are not verified against hashes

**Why not chosen:**
asdf/mise manages language runtimes but not system libraries. Since the project depends on OpenSSL and platform-specific frameworks, asdf alone cannot guarantee reproducibility. We would still need another tool for system dependencies and container builds.

### Alternative 4: GitHub Actions Containers

**Pros:**
- CI environment is defined in workflow YAML
- No local tool installation needed for CI
- GitHub-managed, maintained, and updated
- Good integration with GitHub features

**Cons:**
- Only solves CI reproducibility, not local development
- Developers still need to manually install tools locally
- No mechanism to share environment definitions between CI and local
- Cannot build Docker images reproducibly
- Vendor lock-in to GitHub Actions

**Why not chosen:**
This only addresses half the problem. Local development environments would remain uncontrolled. Nix flakes provide a single definition that serves both local and CI needs.

## Implementation Notes

### Flake Structure

The `flake.nix` is organized into four outputs:

```nix
{
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    rust-overlay.url = "github:oxalica/rust-overlay";
    flake-utils.url = "github:numtide/flake-utils";
  };

  outputs = { self, nixpkgs, rust-overlay, flake-utils }:
    flake-utils.lib.eachDefaultSystem (system: {
      packages.default      = /* symlinkJoin of hl7v2-cli + hl7v2-server */;
      packages.hl7v2-cli    = /* CLI binary */;
      packages.hl7v2-server = /* Server binary */;
      packages.docker       = /* Layered server Docker image */;
      devShells.default     = /* Full dev shell */;
      devShells.ci          = /* Minimal CI shell */;
      checks                = /* Product builds, format, clippy, unit tests, Linux docker */;
    });
}
```

### Pinned Rust Toolchain

The Rust toolchain is derived directly from `rust-toolchain.toml` (currently
Rust `1.95.0`, `minimal` profile, `rustfmt` and `clippy`) via `rust-overlay`:

```nix
rustToolchainToml = builtins.fromTOML (builtins.readFile ./rust-toolchain.toml);
rustVersion = rustToolchainToml.toolchain.channel;
rustProfile = rustToolchainToml.toolchain.profile;
rustComponents = rustToolchainToml.toolchain.components;

rustToolchain = pkgs.rust-bin.stable.${rustVersion}.${rustProfile}.override {
  extensions = rustComponents;
};
```

`devShells.default` adds `rust-src` and `rust-analyzer` on top of those
components. The Cargo workspace version drives the Nix package and Docker image
tags so metadata stays aligned with the published Rust release.

### Development Shell Tools

The full development shell includes tools grouped by purpose:

```nix
devTools = with pkgs; [
  # Rust ecosystem
  cargo-watch cargo-edit cargo-audit cargo-outdated
  cargo-llvm-cov cargo-nextest cargo-expand cargo-deny

  # Schema validation
  nodejs nodePackages.ajv-cli

  # Policy enforcement
  open-policy-agent

  # BDD testing
  cucumber

  # Infrastructure
  docker-compose kubectl k9s

  # Observability
  prometheus grafana

  # Utilities
  jq yq-go just watchexec gh
];
```

### CI Shell

The CI shell is deliberately minimal to reduce Nix evaluation and download time in pipelines:

```nix
devShells.ci = pkgs.mkShell {
  buildInputs = nativeBuildInputs ++ buildInputs ++ [
    pkgs.nodePackages.ajv-cli
  ];
};
```

It includes only the pinned Rust toolchain, `protobuf` (`PROTOC`), platform link inputs, and `ajv-cli` for schema validation.

### Docker Image Building

Container images are built from `packages.hl7v2-server` using Nix's `dockerTools.buildLayeredImage`, which produces layered images without a base OS:

```nix
dockerImage = pkgs.dockerTools.buildLayeredImage {
  name = "hl7v2-server";
  tag = workspaceVersion;
  contents = [
    hl7v2Server
    pkgs.cacert
  ];
  config = {
    Cmd = [ "${hl7v2Server}/bin/hl7v2-server" ];
    ExposedPorts = {
      "8080/tcp" = {};
    };
    Env = [
      "RUST_LOG=info"
      "BIND_ADDRESS=0.0.0.0:8080"
    ];
  };
};
```

This approach produces smaller, more secure images than Dockerfile-based builds because the image contains only the compiled server binary, CA certificates, and its runtime closure. Operators supply `HL7V2_API_KEY` at runtime.

### Flake Checks

`nix flake check` validates the primary Rust product surfaces offline using the pinned toolchain:

```nix
checks = {
  hl7v2-cli    = hl7v2Cli;
  hl7v2-server = hl7v2Server;
  format       = /* cargo fmt --all -- --check */;
  clippy       = /* cargo clippy --locked --workspace --exclude hl7v2-python --all-targets --all-features -- -D warnings */;
  test         = /* cargo test --locked -p hl7v2 --all-features --lib && -p hl7v2-cli --lib && -p hl7v2-server --lib */;
} // pkgs.lib.optionalAttrs pkgs.stdenv.isLinux {
  docker = dockerImage;
};
```

### Platform-Specific Dependencies

The workspace HTTP/TLS stack uses `rustls` (no OpenSSL build input); macOS frameworks are conditionally included:

```nix
buildInputs = with pkgs; lib.optionals stdenv.isDarwin [
  darwin.apple_sdk.frameworks.Security
  darwin.apple_sdk.frameworks.CoreFoundation
];
```

## References

- [Nix Flakes](https://nixos.wiki/wiki/Flakes) -- Flake specification and usage
- [rust-overlay](https://github.com/oxalica/rust-overlay) -- Nix overlay for pinned Rust toolchains
- [flake-utils](https://github.com/numtide/flake-utils) -- Helper for multi-platform flake outputs
- [dockerTools](https://nixos.org/manual/nixpkgs/stable/#sec-pkgs-dockerTools) -- Nix-native Docker image building
- [Nix Pills](https://nixos.org/guides/nix-pills/) -- Introduction to Nix concepts
- [Reproducible Builds](https://reproducible-builds.org/) -- Industry initiative for build reproducibility
- Internal: `flake.nix` -- Flake definition (227 lines)
- Internal: `flake.lock` -- Pinned dependency hashes
- Internal: `.githooks/` -- Repository hook scripts complementing Nix shell hooks
