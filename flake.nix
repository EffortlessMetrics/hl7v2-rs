{
  description = "HL7v2-rs - Modern Rust HL7v2 Processor with reproducible builds";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    rust-overlay.url = "github:oxalica/rust-overlay";
    flake-utils.url = "github:numtide/flake-utils";
  };

  outputs = { self, nixpkgs, rust-overlay, flake-utils }:
    flake-utils.lib.eachDefaultSystem (system:
      let
        cargoToml = builtins.fromTOML (builtins.readFile ./Cargo.toml);
        workspaceVersion = cargoToml.workspace.package.version;

        rustToolchainToml = builtins.fromTOML (builtins.readFile ./rust-toolchain.toml);
        rustVersion = rustToolchainToml.toolchain.channel;
        rustProfile = rustToolchainToml.toolchain.profile;
        rustComponents = rustToolchainToml.toolchain.components;

        overlays = [ (import rust-overlay) ];
        pkgs = import nixpkgs {
          inherit system overlays;
        };

        # Pinned Rust toolchain derived directly from rust-toolchain.toml
        # so Nix builds and checks match the repository MSRV contract.
        rustToolchain = pkgs.rust-bin.stable.${rustVersion}.${rustProfile}.override {
          extensions = rustComponents;
        };

        # Development shell adds rust-src and rust-analyzer on top of the
        # MSRV/CI components required by rust-toolchain.toml.
        devRustToolchain = pkgs.rust-bin.stable.${rustVersion}.${rustProfile}.override {
          extensions = rustComponents ++ [ "rust-src" "rust-analyzer" ];
        };

        rustPlatform = pkgs.makeRustPlatform {
          cargo = rustToolchain;
          rustc = rustToolchain;
        };

        # Native build inputs: the workspace HTTP/TLS stack uses rustls
        # (no OpenSSL dependency), utoipa-swagger-ui uses vendored assets for
        # offline sandbox builds, and protobuf provides protoc for gRPC codegen.
        nativeBuildInputs = with pkgs; [
          rustToolchain
          protobuf
        ];

        # Platform-specific link inputs
        buildInputs = with pkgs; lib.optionals stdenv.isDarwin [
          darwin.apple_sdk.frameworks.Security
          darwin.apple_sdk.frameworks.CoreFoundation
        ];

        # Development tools
        devTools = with pkgs; [
          # Rust tools
          cargo-watch
          cargo-edit
          cargo-audit
          cargo-outdated
          cargo-llvm-cov
          cargo-nextest
          cargo-expand
          cargo-deny

          # Schema validation
          nodejs
          nodePackages.ajv-cli

          # BDD testing
          cucumber

          # Infrastructure tools
          docker-compose
          kubectl
          k9s

          # Policy as code
          open-policy-agent

          # Observability
          prometheus
          grafana

          # Development utilities
          jq
          yq-go
          just
          watchexec
          gh
        ];

        commonMeta = with pkgs.lib; {
          homepage = "https://github.com/EffortlessMetrics/hl7v2-rs";
          license = licenses.agpl3Plus;
          maintainers = [ ];
        };

        commonRustArgs = {
          version = workspaceVersion;
          src = ./.;
          cargoLock = {
            lockFile = ./Cargo.lock;
          };
          inherit nativeBuildInputs buildInputs;
          PROTOC = "${pkgs.protobuf}/bin/protoc";
        };

        hl7v2Cli = rustPlatform.buildRustPackage (commonRustArgs // {
          pname = "hl7v2-cli";
          cargoBuildFlags = [ "-p" "hl7v2-cli" "--bin" "hl7v2-cli" ];
          doCheck = false;

          postInstall = ''
            test -x "$out/bin/hl7v2-cli"
          '';

          meta = commonMeta // {
            description = "Command-line interface for HL7 v2 message manipulation and validation";
            mainProgram = "hl7v2-cli";
          };
        });

        hl7v2Server = rustPlatform.buildRustPackage (commonRustArgs // {
          pname = "hl7v2-server";
          cargoBuildFlags = [ "-p" "hl7v2-server" "--bin" "hl7v2-server" ];
          doCheck = false;

          postInstall = ''
            test -x "$out/bin/hl7v2-server"
          '';

          meta = commonMeta // {
            description = "HTTP/REST and gRPC API server for HL7v2 message processing";
            mainProgram = "hl7v2-server";
          };
        });

        defaultPackage = pkgs.symlinkJoin {
          name = "hl7v2-rs-${workspaceVersion}";
          paths = [
            hl7v2Cli
            hl7v2Server
          ];
          meta = commonMeta // {
            description = "HL7v2-rs primary Rust product binaries (hl7v2-cli and hl7v2-server)";
          };
        };

        dockerImage = pkgs.dockerTools.buildLayeredImage {
          name = "hl7v2-rs";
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
      in
      {
        packages = {
          default = defaultPackage;
          hl7v2-cli = hl7v2Cli;
          hl7v2-server = hl7v2Server;
          docker = dockerImage;
        };

        # Development shell
        devShells.default = pkgs.mkShell {
          buildInputs = [ devRustToolchain pkgs.protobuf ] ++ buildInputs ++ devTools;

          shellHook = ''
            echo "🏥 HL7v2-rs Development Environment"
            echo ""
            echo "Rust version: $(rustc --version)"
            echo "Cargo version: $(cargo --version)"
            echo ""
            echo "Available commands:"
            echo "  cargo build       - Build the project"
            echo "  cargo test        - Run tests"
            echo "  cargo bench       - Run benchmarks"
            echo "  cargo clippy      - Lint code"
            echo "  cargo fmt         - Format code"
            echo "  cargo watch       - Watch for changes and rebuild"
            echo "  just <task>       - Run justfile tasks"
            echo ""
            echo "Schema validation:"
            echo "  ajv validate -s schemas/profile/profile-v1.schema.json -d 'examples/profiles/*.yaml'"
            echo ""
            echo "Infrastructure:"
            echo "  docker compose -f infrastructure/docker/docker-compose.yml up --build -d"
            echo "  kubectl apply -f infrastructure/k8s/ - Deploy to Kubernetes"
            echo ""

            # Use the tracked repository hooks, which delegate to xtask.
            # This keeps Nix and non-Nix development on one hook workflow and
            # also works in linked worktrees where .git is a file.
            if REPO_ROOT="$(git rev-parse --show-toplevel 2>/dev/null)" &&
              [ -f "$REPO_ROOT/.githooks/pre-commit" ] &&
              [ -f "$REPO_ROOT/.githooks/pre-push" ]; then
              if chmod +x "$REPO_ROOT"/.githooks/pre-commit "$REPO_ROOT"/.githooks/pre-push &&
                git -C "$REPO_ROOT" config extensions.worktreeConfig true &&
                git -C "$REPO_ROOT" config --worktree core.hooksPath .githooks; then
                echo "✅ Using repository hooks from .githooks"
              else
                echo "⚠️ Could not configure repository hooks from .githooks" >&2
              fi
            fi
          '';

          # Environment variables
          PROTOC = "${pkgs.protobuf}/bin/protoc";
          RUST_SRC_PATH = "${devRustToolchain}/lib/rustlib/src/rust/library";
          RUST_BACKTRACE = "1";
        };

        # CI shell (minimal, fast)
        devShells.ci = pkgs.mkShell {
          buildInputs = nativeBuildInputs ++ buildInputs ++ [
            pkgs.nodePackages.ajv-cli
          ];

          PROTOC = "${pkgs.protobuf}/bin/protoc";
        };

        # Checks (run with `nix flake check`)
        checks = {
          hl7v2-cli = hl7v2Cli;
          hl7v2-server = hl7v2Server;

          format = pkgs.runCommand "hl7v2-check-format" {
            nativeBuildInputs = [ rustToolchain ];
          } ''
            cd ${./.}
            cargo fmt --all -- --check
            touch $out
          '';

          clippy = rustPlatform.buildRustPackage (commonRustArgs // {
            pname = "hl7v2-check-clippy";
            doBuild = false;
            doCheck = true;
            checkPhase = ''
              runHook preCheck
              cargo clippy --locked --workspace --exclude hl7v2-python --all-targets --all-features -- -D warnings
              runHook postCheck
            '';
            installPhase = ''
              touch $out
            '';
          });

          test = rustPlatform.buildRustPackage (commonRustArgs // {
            pname = "hl7v2-check-tests";
            doBuild = false;
            doCheck = true;
            checkPhase = ''
              runHook preCheck
              cargo test --locked -p hl7v2 --all-features --lib
              cargo test --locked -p hl7v2-cli --lib
              cargo test --locked -p hl7v2-server --lib
              runHook postCheck
            '';
            installPhase = ''
              touch $out
            '';
          });
        } // pkgs.lib.optionalAttrs pkgs.stdenv.isLinux {
          docker = dockerImage;
        };
      }
    );
}
