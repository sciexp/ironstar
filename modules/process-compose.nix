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
            RUST_LOG = "info,lance=warn";
          };

          processes = {
            port = {
              command = pkgs.writeShellApplication {
                name = "port-is-free";
                runtimeInputs = [ pkgs.curl ];
                text = ''
                  if curl --silent --output /dev/null --max-time 2 http://127.0.0.1:3000/; then
                    echo "Port 3000 is taken: another program answers there. Stop it and start again; 'just platform port' names it."
                    exit 1
                  fi
                '';
              };
              availability.restart = "exit_on_failure";
            };

            # The program holds these files, and does not compile without them.
            web = {
              command = pkgs.writeShellApplication {
                name = "web-files";
                runtimeInputs = [
                  pkgs.bun
                  pkgs.nodejs
                ];
                text = ''
                  cd crates/ironstar/web
                  bun install --frozen-lockfile
                  bun run build
                '';
              };
              depends_on.port.condition = "process_completed_successfully";
              availability.restart = "exit_on_failure";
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
                  bun run dev
                '';
              };
              depends_on.web.condition = "process_completed_successfully";
              availability = {
                restart = "on_failure";
                backoff_seconds = 2;
              };
            };

            # PostCSS makes one sheet of all style sheets, and the bundler above watches that one.
            styles = {
              command = pkgs.writeShellApplication {
                name = "styles-dev";
                runtimeInputs = [
                  pkgs.bun
                  pkgs.nodejs
                ];
                # It ends when its input ends.
                text = ''
                  cd crates/ironstar/web
                  tail -f /dev/null | bun run dev:css
                '';
              };
              depends_on.web.condition = "process_completed_successfully";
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
              depends_on.web.condition = "process_completed_successfully";
              environment = {
                IRONSTAR_DATABASE = "./data/ironstar.db";
                IRONSTAR_PORT = "3000";
              };
            };

            # A probe of process-compose would end the backend while it is compiled for the first time.
            page = {
              command = pkgs.writeShellApplication {
                name = "page-is-there";
                runtimeInputs = [ pkgs.curl ];
                text = ''
                  echo "The first build takes a quarter of an hour or more, later ones less than a minute."
                  until curl --silent --fail --output /dev/null --max-time 2 http://127.0.0.1:3000/health/ready; do
                    sleep 1
                  done
                  echo "Open http://127.0.0.1:3000/dashboard in a browser. Ctrl-C stops everything."
                '';
              };
              depends_on.web.condition = "process_completed_successfully";
              availability.restart = "no";
            };
          };
        };
      };
    };
}
