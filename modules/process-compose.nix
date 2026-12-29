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
      darwinLdSetup = lib.optionalString pkgs.stdenv.hostPlatform.isDarwin ''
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
                    -x 'run --package ironstar -- --local'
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
          };
        };
      };
    };
}
