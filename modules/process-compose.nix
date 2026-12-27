{ inputs, ... }:
{
  imports = [
    inputs.process-compose-flake.flakeModule
  ];

  perSystem =
    {
      pkgs,
      lib,
      config,
      ...
    }:
    let
      # Shared runtimeInputs for processes that invoke cargo (compile Rust).
      # writeShellApplication only adds bin/ to PATH via runtimeInputs;
      # it does not set up the full stdenv build environment.
      rustCompileInputs = [
        pkgs.cargo-watch
        config.ironstar.rustToolchain
        pkgs.stdenv.cc
      ];

      # On Darwin, the nix cc-wrapper reads NIX_LDFLAGS at invocation time
      # for library search paths. Its baked-in paths only cover clang-lib and
      # libcxx; libiconv comes exclusively from this environment variable.
      # Prepend to preserve any inherited value from the devShell.
      darwinLdSetup = lib.optionalString pkgs.stdenv.isDarwin ''
        export NIX_LDFLAGS="-L${pkgs.libiconv}/lib ''${NIX_LDFLAGS:-}"
      '';
    in
    {
      process-compose.dev-platform = {
        settings = {
          log_level = "info";
          log_length = 1000;

          environment = {
            RUST_BACKTRACE = "1";
            RUST_LOG = "debug,sqlx=warn,tower_http=debug";
          };

          processes = {
            # One-shot: ensure data directory exists for the database, which the program makes
            db-init = {
              command = pkgs.writeShellApplication {
                name = "db-init";
                text = ''
                  mkdir -p data
                  echo "data directory ready"
                '';
              };
              availability.restart = "no";
            };

            # Frontend: Rolldown/PostCSS dev watcher for CSS/JS bundling
            frontend = {
              command = pkgs.writeShellApplication {
                name = "frontend-dev";
                runtimeInputs = [
                  pkgs.bun
                  pkgs.nodejs
                ];
                text = ''
                  cd crates/ironstar/web
                  bun install --frozen-lockfile
                  bun run dev
                '';
              };
              availability = {
                restart = "on_failure";
                backoff_seconds = 2;
              };
            };

            # TypeScript type generation: watches domain crates for ts-rs derive changes,
            # runs cargo test --lib to trigger TS_RS_EXPORT_DIR exports.
            # Export directory configured in .cargo/config.toml (crates/ironstar/web/bindings).
            typegen = {
              command = pkgs.writeShellApplication {
                name = "typegen-dev";
                runtimeInputs = rustCompileInputs;
                text = ''
                  ${darwinLdSetup}
                  cargo watch \
                    -w crates/ironstar-core/src \
                    -w crates/ironstar-shared-kernel/src \
                    -w crates/ironstar-todo/src \
                    -w crates/ironstar-session/src \
                    -w crates/ironstar-analytics/src \
                    -w crates/ironstar-workspace/src \
                    -w crates/ironstar/src/domain \
                    -s 'cargo test --lib export_bindings 2>&1 || true'
                '';
              };
              depends_on = {
                backend.condition = "process_healthy";
              };
              availability = {
                restart = "on_failure";
                backoff_seconds = 5;
              };
            };

            # Backend: Rust server with cargo-watch for auto-rebuild
            backend = {
              command = pkgs.writeShellApplication {
                name = "backend-dev";
                runtimeInputs = rustCompileInputs;
                text = ''
                  ${darwinLdSetup}
                  cargo watch \
                    -w crates \
                    -i 'crates/ironstar/web/**' \
                    -x 'run --package ironstar'
                '';
              };
              depends_on = {
                db-init.condition = "process_completed_successfully";
                frontend.condition = "process_started";
              };
              readiness_probe = {
                http_get = {
                  host = "127.0.0.1";
                  port = 3000;
                  path = "/health/ready";
                };
                initial_delay_seconds = 15;
                period_seconds = 5;
                failure_threshold = 10;
              };
              liveness_probe = {
                http_get = {
                  host = "127.0.0.1";
                  port = 3000;
                  path = "/health/live";
                };
                period_seconds = 10;
              };
              environment = {
                IRONSTAR_DATABASE = "./data/ironstar.db";
              };
            };

            # Hot reload: watch source and static assets, trigger browser refresh
            # via curl to the backend. The browser polls /reload with datastar retry.
            # When cargo-watch restarts the server, the connection drops for a
            # moment and the browser reconnects. That gives live reload without a separate
            # websocket server.
            hotreload = {
              command = pkgs.writeShellApplication {
                name = "hotreload-dev";
                runtimeInputs = [
                  pkgs.cargo-watch
                  pkgs.curl
                ];
                text = ''
                  cargo watch \
                    -w crates \
                    -w crates/ironstar/web/dist \
                    -s 'curl -sf http://127.0.0.1:3000/health/ready > /dev/null && echo "reload triggered" || echo "server not ready"'
                '';
              };
              depends_on = {
                backend.condition = "process_healthy";
              };
              availability = {
                restart = "on_failure";
                backoff_seconds = 2;
              };
            };
          };
        };
      };
    };
}
