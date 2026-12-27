{ inputs, lib, ... }:
{
  imports = [
    inputs.treefmt-nix.flakeModule
    inputs.git-hooks.flakeModule
  ];

  perSystem =
    { config, pkgs, ... }:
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
                "crates/ironstar/web/bindings/**"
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
          entry = "${pkgs.gitleaks}/bin/gitleaks protect --staged --verbose --redact";
          args = [ ];
          language = "system";
          pass_filenames = false;
        };
      };
    };
}
