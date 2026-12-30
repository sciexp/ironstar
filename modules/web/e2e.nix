{ inputs, ... }:
{
  perSystem =
    {
      config,
      pkgs,
      self',
      system,
      ...
    }:
    let
      bun2nix = inputs.bun2nix.packages.${system}.default;
      nodejs-slim = pkgs.nodejs-slim;
    in
    {
      checks."ironstar-e2e" = pkgs.stdenv.mkDerivation {
        name = "ironstar-e2e";

        src = pkgs.lib.fileset.toSource {
          root = ../..;
          fileset = pkgs.lib.fileset.unions [
            ../../playwright.config.ts
            ../../e2e
            ../../package.json
            ../../bun.lock
            ../../tsconfig.json
          ];
        };

        nativeBuildInputs = [
          bun2nix.hook
          nodejs-slim
        ];

        bunDeps = bun2nix.fetchBunDeps {
          bunNix = ../../bun.nix;
        };
        prePatch = import ./_bun-nix-fits.nix {
          inherit bun2nix;
          inherit (pkgs) lib nixfmt;
          bunNix = ../../bun.nix;
        };

        dontUseBunBuild = true;
        dontUseBunInstall = true;
        dontRunLifecycleScripts = true;
        __darwinAllowLocalNetworking = true;

        env = {
          CI = "true";
          PLAYWRIGHT_BROWSERS_PATH = "${self'.packages.playwright-browsers-nixpkgs}";
          PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD = "1";
          PLAYWRIGHT_SKIP_VALIDATE_HOST_REQUIREMENTS = "true";
          IRONSTAR_ENABLE_ZENOH = "true";
        };

        buildPhase = ''
          runHook preBuild

          export HOME=$TMPDIR
          export PATH="$PWD/node_modules/.bin:$PATH"

          # Server env: writable database in sandbox tmpdir
          export IRONSTAR_DATABASE="$TMPDIR/ironstar.db"
          export IRONSTAR_BINARY="${self'.packages.ironstar}/bin/ironstar --local"

          # A table for the pages of data, charts and runs: the example admits
          # `days` into the database before the server opens it, as a program
          # of one's own would.
          export IRONSTAR_DATA_DIR="$TMPDIR/tables"
          ${config.ironstar.examples}/examples/first_table e2e@example.org

          # On macOS the build shares the machine's ports, and 3000 is taken
          # while somebody runs ironstar.
          export IRONSTAR_PORT=$(${nodejs-slim}/bin/node -e '
            const server = require("node:net").createServer();
            server.listen(0, "127.0.0.1", () => {
              console.log(server.address().port);
              server.close();
            });
          ')

          # Run Playwright via node, because the IPC of bun's fork() is
          # incompatible with Playwright's worker model.
          ${nodejs-slim}/bin/node node_modules/@playwright/test/cli.js test

          runHook postBuild
        '';

        installPhase = ''
          touch $out
        '';

        meta = {
          description = "Playwright E2E tests for ironstar application";
        };
      };
    };
}
