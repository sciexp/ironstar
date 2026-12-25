{
  inputs,
  self,
  flake-parts-lib,
  ...
}:
{
  # Inject nixpkgs module into perSystem via mkPerSystemOption.
  # This pattern (from hercules-ci/flake-parts#74) enables the nixpkgs.overlays
  # and nixpkgs.hostPlatform options inside perSystem, which rust-flake previously provided.
  options.perSystem = flake-parts-lib.mkPerSystemOption (
    { system, ... }:
    {
      imports = [
        "${inputs.nixpkgs}/nixos/modules/misc/nixpkgs.nix"
      ];
      nixpkgs = {
        hostPlatform = system;
        overlays = [
          (import inputs.rust-overlay)
        ];
      };
    }
  );

  config.perSystem =
    {
      config,
      self',
      pkgs,
      lib,
      system,
      ...
    }:
    let
      rustToolchainFor = p: p.rust-bin.fromRustupToolchainFile ../rust-toolchain.toml;

      rustToolchain = rustToolchainFor pkgs;

      # Content-addressed source paths for derivation hash stability.
      # builtins.path produces store paths that only change when actual
      # content changes, preventing full rebuilds on unrelated commits.
      webComponentsSrc = builtins.path {
        path = inputs.self + "/web-components";
        name = "web-components-source";
      };
      migrationsSrc = builtins.path {
        path = inputs.self + "/crates/ironstar/migrations";
        name = "ironstar-migrations";
      };

      # Frontend assets built from web-components/ via Rolldown.
      # Produces static/dist/ contents for rust-embed at compile time.
      frontendAssets = pkgs.stdenvNoCC.mkDerivation (finalAttrs: {
        pname = "ironstar-frontend";
        version = "0.0.0";
        src = webComponentsSrc;

        nativeBuildInputs = [
          pkgs.nodejs
          pkgs.pnpmConfigHook
          pkgs.pnpm
        ];

        pnpmDeps = pkgs.fetchPnpmDeps {
          inherit (finalAttrs) pname version src;
          fetcherVersion = 5;
          hash = "sha256-Fu42rcaEBjAQnhue0IPk+BtQBZCeNBtkdLgZtXvamew=";
        };

        buildPhase = ''
          runHook preBuild
          # Rolldown outputs to ../static/dist relative to web-components/
          mkdir -p ../static
          pnpm build
          runHook postBuild
        '';

        installPhase = ''
          runHook preInstall
          cp -r ../static/dist $out
          runHook postInstall
        '';
      });

      # The source of the ironstar member with the parent layout that its rust-embed
      # read needs. crate2nix takes a member's own crates/<name> as its src, so the
      # `$CARGO_MANIFEST_DIR/../../` in assets.rs would lead above it. The assets
      # would then be missing from the program without an error. So the member is
      # placed at $out/crates/ironstar here, with the assets two levels up.
      #
      # Fixed derivation names keep these content-addressed: a no-op commit must not
      # rebuild them (the name="ironstar-src" stability discipline).
      ironstarMemberSrc = builtins.path {
        path = inputs.self + "/crates/ironstar";
        name = "ironstar-member-source";
        filter = path: _: !lib.hasSuffix ".md" path;
      };

      # ironstar member tree: crate at $out/crates/ironstar, with $out/static/dist
      # (the built frontendAssets) two levels up so
      # `#[folder = "$CARGO_MANIFEST_DIR/../../static/dist"]` resolves. The migrations
      # dir (crates/ironstar/migrations, include_str!) is copied into the member tree.
      ironstarSrcInjected = pkgs.runCommand "ironstar-c2n-member-src" { } ''
        mkdir -p $out/crates $out/static
        cp -r ${ironstarMemberSrc} $out/crates/ironstar
        chmod -R u+w $out/crates/ironstar
        rm -rf $out/crates/ironstar/migrations
        cp -r ${migrationsSrc} $out/crates/ironstar/migrations
        cp -r ${frontendAssets} $out/static/dist
      '';

      memberNames = map baseNameOf (lib.importTOML ../Cargo.toml).workspace.members;

      # The committed ../Cargo.nix gives one derivation for each crate. A
      # setting under `localCrates` reaches our crates only, so it never
      # rebuilds a dependency; one under `allCrates`, the toolchain, or an
      # entry for a dependency does.
      crateSettings =
        { lib, ... }:
        {
          toolchain.package = rustToolchainFor;
          # Clippy as a check of each crate needs crate2nix's own builder.
          buildRustCrateForPkgs = inputs.crate2nix.lib.buildRustCrateForPkgs;

          # Builds as cargo does, with the profiles and lints of Cargo.toml, and
          # resolves one set of features for all members. Resolved for each
          # member, a dependency is built once for every different set.
          baseConfig = "0.16";
          # .cargo/config.toml is for cargo in the working tree.
          dotCargoConfig = false;

          localCratesFileset = { src, ... }: lib.fileset.fileFilter (file: !file.hasExt "md") src;

          localCrates = {
            # A member's source does not hold the workspace's clippy.toml.
            env.CLIPPY_CONF_DIR = "${lib.fileset.toSource {
              root = ../.;
              fileset = ../clippy.toml;
            }}";
            checks = {
              clippy = {
                enable = true;
                tests = true;
              };
            };

            # While a build is set up, crate2nix starts two `ln` and up to two
            # `cat` for each dependency, near or far. Bash's own `ln` and a
            # `cat` within the shell do the same without a process. They know
            # only the calls that the check crate2nix-configure-calls lists.
            preConfigure = ''
              if [ -e "''${BASH%/bin/*}/lib/bash/ln" ]; then
                enable -f "''${BASH%/bin/*}/lib/bash/ln" ln
                lnBuiltin=1
              fi
              cat() {
                if (( $# == 0 )); then
                  command cat
                  return
                fi
                local file lines
                for file; do
                  mapfile lines < "$file" || return
                  printf '%s' "''${lines[@]}"
                done
              }
            '';
            postConfigure = ''
              unset -f cat
              if [ -n "''${lnBuiltin-}" ]; then
                enable -d ln
              fi
            '';
          };

          crates = {
            aws-lc-sys.nativeBuildInputs = [
              pkgs.cmake
              pkgs.perl
            ];
            ring.nativeBuildInputs = [ pkgs.perl ];
            # We use its Rust alone. It would also build itself as a library for
            # C, and on macOS that fails in the fixup of its debug information.
            turso_sdk_kit.overrideBuildRustCrateArgs = _: { type = [ "lib" ]; };
            # duroxide's own tests of a store. Those named in `timed` allow a
            # call half a second or less, a limit that is written into them. On a
            # machine that is fully loaded one fails now and then. Of these
            # alone, one that failed runs again by itself, twice at most, and the
            # last line names those that did.
            ironstar-workflow.test.run.integration.duroxide.runner =
              {
                name,
                testBinaries,
                pkgs,
                ...
              }:
              pkgs.runCommand name
                {
                  timed = map (test: "tests::test_sqlite_${test}") [
                    "ack_updates_session_last_activity"
                    "fetch_respects_timeout_upper_bound"
                    "renew_work_item_updates_session_last_activity"
                    "session_lock_renewal_extends_past_original_timeout"
                    "worker_delayed_visibility_skips_future_items"
                  ];
                }
                ''
                  set -o pipefail # else `tee` would answer for the tests
                  tests=$(echo ${testBinaries}/tests/duroxide-*)
                  again=()
                  if ! "$tests" --test-threads=2 2>&1 | tee output; then
                    mapfile -t again < <(sed -n 's/^test \(.*\) \.\.\. FAILED$/\1/p' output)
                    if (( ''${#again[@]} == 0 )); then
                      echo "the tests ended without naming one that failed"
                      exit 1
                    fi
                    for test in "''${again[@]}"; do
                      if [[ " $timed " != *" $test "* ]]; then
                        echo "failed: $test"
                        exit 1
                      fi
                    done
                    for test in "''${again[@]}"; do
                      "$tests" --exact "$test" || {
                        echo "a third try: $test"
                        "$tests" --exact "$test"
                      }
                    done
                  fi
                  echo "run again: ''${#again[@]} ''${again[*]}" | tee $out
                '';
            # Its test makes such a client too, see below.
            ironstar-door.test.run."*".inputs = [ pkgs.cacert ];
            ironstar = {
              src = ironstarSrcInjected;
              workspaceMember = "crates/ironstar";
              # The tests' HTTP clients check certificates with the system's
              # verifier, and the sandbox on Linux has no system.
              test.run."*".inputs = [ pkgs.cacert ];
              # Apple's table for unwinding has 24 bits for a place in
              # __eh_frame, too few for a program of this size. The usual linker
              # cuts off what does not fit, and then a panic can end the program
              # with a segmentation fault. This one says "search" instead.
              extraRustcOpts = lib.optionals pkgs.stdenv.hostPlatform.isDarwin [
                "-Clink-arg=-fuse-ld=${pkgs.lld}/bin/ld64.lld"
              ];
            };
          };
        };

      importCargoNix =
        settings:
        import ../Cargo.nix {
          inherit pkgs;
          crate2nixLib = inputs.crate2nix.lib;
          crate2nixConfig = [
            crateSettings
            settings
          ];
        };
      dev = importCargoNix {
        cargoProfile = "dev";
        # Of our crates only, so no dependency is built again. A debugger does
        # not show variables. On macOS rustc runs dsymutil after every link if it
        # is not told otherwise. Without dsymutil a trace there names our functions
        # and not their lines; a panic's own message still has its line.
        # `test` has to say the same, or the tests build each crate again.
        cargoProfiles = lib.genAttrs [ "dev" "test" ] (_: {
          package = lib.genAttrs memberNames (
            _:
            {
              debug = "line-tables-only";
            }
            // lib.optionalAttrs pkgs.stdenv.hostPlatform.isDarwin { split-debuginfo = "unpacked"; }
          );
        });
      };
      optimized = importCargoNix { cargoProfile = "release"; };

      # ironstar-core with one fault that only a lint of Cargo.toml finds.
      faulty = importCargoNix {
        cargoProfile = "dev";
        crates.ironstar-core.src = pkgs.runCommand "faulty-crate" { } ''
          mkdir -p $out/src
          echo 'pub fn planted(x: Option<u8>) -> u8 { x.unwrap() }' > $out/src/lib.rs
        '';
      };

    in
    {
      options.ironstar.rustToolchain = lib.mkOption {
        type = lib.types.package;
        description = "Rust toolchain package for use by other modules";
      };
      options.ironstar.crateInputs = lib.mkOption {
        type = lib.types.package;
        description = "What our crates and those they use need to be built, for the shell.";
      };

      options.ironstar.withCrates = lib.mkOption {
        type = lib.types.functionTo lib.types.raw;
        description = "Our crates, with other settings for some: for a test that needs a fault.";
      };

      config = {
        ironstar.rustToolchain = rustToolchain;
        ironstar.withCrates =
          crates:
          importCargoNix {
            cargoProfile = "dev";
            inherit crates;
          };
        ironstar.crateInputs = dev.allWorkspaceMembersDevInputs;

        # Manual wiring: packages
        packages = {
          default = self'.packages.ironstar;

          ironstar = dev.workspaceMembers.ironstar.build;
          ironstar-release = optimized.workspaceMembers.ironstar.build;
          inherit frontendAssets;
        };

        # Manual wiring: checks
        # Workspace-level checks run by `nix flake check`.
        checks = {
          inherit (self'.packages) ironstar ironstar-docs;
          "dev-platform" = self'.packages.dev-platform;

          # Passes only while the lint checks refuse the faulty crate: a wrong
          # setting can silence clippy without a sign.
          lints-refuse =
            pkgs.runCommand "ironstar-lints-refuse"
              {
                refusals = map pkgs.testers.testBuildFailure [
                  faulty.workspaceMembers.ironstar-core.checks.clippy
                  faulty.workspaceMembers.ironstar-core.checks.clippyTests
                ];
              }
              ''
                for refusal in $refusals; do
                  grep -F 'clippy::unwrap' $refusal/testBuildFailure.log
                done
                touch $out
              '';
        }
        # Doctests are off; examples are integration tests in crates/*/tests/.
        // dev.checks;
      };
    };
}
