{
  inputs,
  ...
}:
{
  perSystem =
    {
      config,
      pkgs,
      lib,
      system,
      ...
    }:
    let
      # Playwright driver from versioned flake (synced with package.json)
      playwrightDriver = inputs.playwright-web-flake.packages.${system}.playwright-driver;

      # bun2nix CLI for regenerating bun.nix from bun.lock
      bun2nix = inputs.bun2nix.packages.${system}.default;

      # Git environment setup script (integrated from git-env.nix)
      set-git-env = pkgs.writeShellApplication {
        name = "set-git-env";
        runtimeInputs = with pkgs; [
          git
          coreutils
          gnused
          gnugrep
        ];
        text = ''
          #!/usr/bin/env bash

          set -euo pipefail

          update_or_append() {
              local var_name=$1
              local var_value=$2
              local file=".env"

              if [ ! -f "$file" ]; then
                  touch "$file"
              fi

              if [ -s "$file" ] && [ "$(tail -c1 "$file"; echo x)" != $'\nx' ]; then
                  echo >> "$file"
              fi

              if grep -q "^$var_name=" "$file"; then
                  # Use sed with backup extension for compatibility
                  sed -i.bak "s/^$var_name=.*/$var_name=$var_value/" "$file"
                  # Remove backup file
                  rm -f "$file.bak"
              else
                  echo "$var_name=$var_value" >> "$file"
              fi
          }

          GIT_REPO_NAME=$(basename -s .git "$(git config --get remote.origin.url 2>/dev/null || echo "unknown-repo")")
          update_or_append "GIT_REPO_NAME" "$GIT_REPO_NAME"

          GIT_REF=$(git symbolic-ref -q --short HEAD 2>/dev/null || git rev-parse HEAD 2>/dev/null || echo "unknown-ref")
          update_or_append "GIT_REF" "$GIT_REF"

          GIT_SHA=$(git rev-parse HEAD 2>/dev/null || echo "unknown-sha")
          update_or_append "GIT_SHA" "$GIT_SHA"

          GIT_SHA_SHORT=$(git rev-parse --short HEAD 2>/dev/null || echo "unknown")
          update_or_append "GIT_SHA_SHORT" "$GIT_SHA_SHORT"
        '';
      };

      # Typst with pre-fetched packages for reproducible builds
      # typst.withPackages does not resolve transitive deps, so they must be listed explicitly
      typstWithPackages = pkgs.typst.withPackages (
        ps: with ps; [
          oxifmt_0_2_1 # required by cetz 0.3.4
          fletcher # diagrams with nodes and arrows (pulls cetz)
          chronos # sequence diagrams
          polylux # presentations
        ]
      );

      # Generate biome.json from nix-declarative config for IDE integration
      # (mirrors how git-hooks/pre-commit generates .pre-commit-config.yaml)
      json = pkgs.formats.json { };
      biomeConfig = json.generate "biome.json" config.treefmt.programs.biome.settings;
    in
    {
      devShells = {
        default = pkgs.mkShell {
          name = "ironstar-dev";
          inputsFrom = [ config.ironstar.crateInputs ];
          nativeBuildInputs = config.pre-commit.settings.enabledPackages ++ [
            config.pre-commit.settings.package
          ];
          packages =
            config.ironstar.lean
            ++ (with pkgs; [
              # Rust toolchain (version defined in rust/workspace.nix)
              config.ironstar.rustToolchain
              cargo-edit
              cargo-nextest
              cargo-outdated

              # Core development tools
              bun
              bun2nix
              nodejs
              just
              jq
              git

              # Secrets management
              age
              sops
              ssh-to-age
              gitleaks

              # CI/CD tools
              gh
              act
              cachix
              nix-fast-build

              # Process orchestration
              process-compose

              # Diagrams
              d2

              # SVG rendering and PNG optimization
              resvg
              oxipng

              # E2E testing browsers from playwright-web-flake (version in flake.nix)

              # Git environment setup
              set-git-env

              # Document typesetting
              typstWithPackages
            ]);

          # Make fonts available to typst for consistent rendering across environments
          TYPST_FONT_PATHS = pkgs.lib.concatStringsSep ":" [
            "${pkgs.inter}/share/fonts/truetype"
            "${pkgs.lmodern}/share/fonts"
            "${pkgs.newcomputermodern}/share/fonts"
          ];

          # The same linker for cargo as rust/workspace.nix has for Nix, and for its reason.
          CARGO_TARGET_AARCH64_APPLE_DARWIN_RUSTFLAGS = pkgs.lib.optionalString pkgs.stdenv.hostPlatform.isDarwin "-Clink-arg=-fuse-ld=${pkgs.lld}/bin/ld64.lld";

          shellHook = ''
            # Not git's top level: in a monorepo that is another project's directory.
            REPO_ROOT=$PWD
            while [[ $REPO_ROOT != / && ! -d $REPO_ROOT/crates/ironstar ]]; do
              REPO_ROOT=$(dirname "$REPO_ROOT")
            done
            export REPO_ROOT
            if [[ $REPO_ROOT != / ]]; then
              (cd "$REPO_ROOT" && set-git-env)
              # Generate biome.json symlink for IDE integration (mirrors pre-commit pattern)
              ln -sfn ${biomeConfig} "$REPO_ROOT/biome.json"
            fi

            # Hooks belong to a whole repository. Where this project is a directory
            # of a larger one, that one sets its own.
            if top=$(git rev-parse --show-toplevel 2>/dev/null) && [[ -d $top/crates/ironstar ]]; then
              ${config.pre-commit.settings.installationScript}
            fi
            unset top

            # Playwright browser configuration (version-locked via flake input)
            export PLAYWRIGHT_BROWSERS_PATH="${playwrightDriver.browsers}"
            export PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD=1
            export PLAYWRIGHT_SKIP_VALIDATE_HOST_REQUIREMENTS=true
          '';
        };
      };
    };
}
