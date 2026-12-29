{ inputs, lib, ... }:
{
  imports = [
    inputs.treefmt-nix.flakeModule
    inputs.git-hooks.flakeModule
  ];

  perSystem =
    { config, pkgs, ... }:
    let
      # gitleaks passes over lock files and others by their names, and it cuts a long
      # input anywhere. So it gets the added lines once more, without a name, in
      # pieces that overlap.
      staged-secrets = pkgs.writeShellApplication {
        name = "staged-secrets";
        runtimeInputs = [
          pkgs.coreutils
          pkgs.git
          pkgs.gitleaks
          pkgs.gnused
        ];
        text = ''
          cd "$(git rev-parse --show-toplevel)"
          gitleaks protect --staged --verbose --redact
          lines=$(mktemp)
          trap 'rm -f "$lines"' EXIT
          git diff --cached --no-renames --no-ext-diff --text --unified=0 | sed -n 's/^+//p' | tr -d '\0' >"$lines"
          size=$(wc -c <"$lines")
          for ((at = 1; at <= size; at += 80000)); do
            # In this order neither program ends before the other has written all;
            # the one that still wrote would fail, and the commit with it.
            head -c "$((at + 89999))" "$lines" | tail -c "+$at" >"$lines.part"
            gitleaks stdin --redact --no-banner --config .gitleaks.toml <"$lines.part" || {
              rm -f "$lines.part"
              echo "a secret is among the added lines, perhaps in a lock file" >&2
              exit 1
            }
          done
          rm -f "$lines.part"
        '';
      };
    in
    {
      treefmt = {
        projectRootFile = "flake.nix";
        projectRoot = lib.fileset.toSource {
          root = ../.;
          fileset = ../.;
        };

        # Nix formatting
        programs.nixfmt.enable = true;

        # TOML formatting
        programs.taplo.enable = true;

        # Rust formatting, with rustfmt from the project toolchain (rust-toolchain.toml),
        # so that treefmt and cargo fmt use the same version.
        # NOTE: edition must match workspace.package.edition in Cargo.toml, because
        # treefmt-nix always passes --edition and does not read it from there.
        programs.rustfmt = {
          enable = true;
          package = config.ironstar.rustToolchain;
          edition = "2024";
        };

        # TypeScript/JavaScript/JSON via biome
        programs.biome = {
          enable = true;
          includes = [
            # packages: TS/JS/JSON/Astro source
            "packages/**/*.ts"
            "packages/**/*.tsx"
            "packages/**/*.js"
            "packages/**/*.jsx"
            "packages/**/*.json"
            "packages/**/*.astro"
            # the web pages: TS/JS/JSON source
            "crates/ironstar/web/**/*.ts"
            "crates/ironstar/web/**/*.js"
            "crates/ironstar/web/**/*.json"
            # root and CI config
            "package.json"
            ".github/**/*.json"
          ];
          excludes = [
            ".github/renovate.json"
            "crates/ironstar/web/vendor/*"
          ];

          # Biome 2.4.9 gets schema 2.1.2 as the fallback of treefmt-nix's version mapping.
          # Validation against that schema fails wrongly, because the config has the format
          # of 2.3+.
          validate.enable = false;

          # Full biome configuration as nix attrset (replaces committed biome.json).
          # The generated config is passed to biome via --config-path by treefmt-nix,
          # and symlinked to the project root via shellHook for IDE integration.
          settings = {
            files = {
              ignoreUnknown = false;
              includes = [
                "packages/*/src/**"
                "packages/*/e2e/**"
                "packages/*/tests/**"
                "packages/*/*.config.mjs"
                "packages/*/*.config.ts"
                "packages/*/package.json"
                "crates/ironstar/web/components/**"
                "crates/ironstar/web/__tests__/**"
                "crates/ironstar/web/*.ts"
                "crates/ironstar/web/package.json"
                "crates/ironstar/web/tsconfig.json"
                "package.json"
                ".github/**/*.json"
              ];
            };
            formatter = {
              enabled = true;
              indentStyle = "space";
              indentWidth = 2;
              lineWidth = 120;
            };
            assist = {
              actions = {
                source = {
                  organizeImports = {
                    level = "on";
                  };
                };
              };
            };
            linter = {
              enabled = true;
              rules = {
                recommended = true;
                correctness = {
                  useExhaustiveDependencies = "info";
                };
                style = {
                  useImportType = "off";
                  noParameterAssign = "error";
                  useAsConstAssertion = "error";
                  useDefaultParameterLast = "error";
                  useEnumInitializers = "error";
                  useSelfClosingElements = "error";
                  useSingleVarDeclarator = "error";
                  noUnusedTemplateLiteral = "error";
                  useNumberNamespace = "error";
                  noInferrableTypes = "error";
                  noUselessElse = "error";
                };
              };
            };
            overrides = [
              {
                includes = [ "**/*.astro" ];
                linter = {
                  rules = {
                    correctness = {
                      noUnusedVariables = "off";
                    };
                  };
                };
              }
            ];
          };
        };
      };

      # Keep the local hooks, but do not add checks.pre-commit to nix flake check. treefmt
      # and gitleaks already run there as individual checks, so each is cached by itself.
      pre-commit.check.enable = false;

      pre-commit.settings = {
        package = pkgs.prek;
        hooks.treefmt.enable = true;
        hooks.gitleaks = {
          enable = true;
          name = "gitleaks";
          # The entry is the whole command; git-hooks would append arguments of its own.
          entry = lib.getExe staged-secrets;
          args = [ ];
          language = "system";
          pass_filenames = false;
        };
      };

      # A large commit passes, and a token in it is found wherever the cuts fall. The
      # name of the file is one that gitleaks itself passes over.
      checks.staged-secrets =
        pkgs.runCommand "staged-secrets-check"
          {
            nativeBuildInputs = [
              pkgs.git
              staged-secrets
            ];
          }
          ''
            export HOME=$PWD
            git init -q repository
            cd repository
            cp ${../.gitleaks.toml} .gitleaks.toml
            git add .gitleaks.toml
            token=ghp_$(echo planted | sha256sum | tr -d ' -' | cut -c 1-36)
            # stage <byte> <text>: a file of 400,000 bytes with the text at that byte.
            stage() {
              yes 'some text' | head -c "$1" >package-lock.json || true
              printf '\n%s\n' "$2" >>package-lock.json
              yes 'some text' | head -c "$((400000 - $1))" >>package-lock.json || true
              git add package-lock.json
            }
            stage 85000 harmless
            if ! staged-secrets >said 2>&1; then
              cat said >&2
              echo "a harmless commit of 400,000 bytes is refused" >&2
              exit 1
            fi
            for at in 100 79960 79990 85000 89940 89960 89980 350000; do
              stage "$at" "token = \"$token\""
              if staged-secrets >said 2>&1 || ! grep -q 'a secret is among the added lines' said; then
                cat said >&2
                echo "a token at byte $at of a lock file is not found" >&2
                exit 1
              fi
            done
            touch $out
          '';
    };
}
