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
      rustToolchainVersion = "1.94.1";

      # Rust toolchain via rust-overlay (replaces rust-flake config.rust-project.toolchain)
      rustToolchainFor =
        p:
        p.rust-bin.stable.${rustToolchainVersion}.default.override {
          extensions = [
            "rust-src"
            "rust-analyzer"
            "clippy"
            "rustfmt"
            "llvm-tools-preview"
          ];
        };

      rustToolchain = rustToolchainFor pkgs;

      # Cargo source filter: directories, `.rs`/`.toml` files, `Cargo.lock`, and
      # `.cargo/config`, plus the `.sql` allowlist this repo adds for include_str!
      # macros. Keeping all `.toml` files retains the cargo/nextest/clippy/taplo/
      # gitleaks configs the workspace build reads.
      cargoSourceFilter =
        path: type:
        type == "directory"
        || lib.hasSuffix ".rs" path
        || lib.hasSuffix ".toml" path
        || lib.hasSuffix ".sql" path
        || baseNameOf path == "Cargo.lock"
        || (baseNameOf (dirOf path) == ".cargo" && baseNameOf path == "config");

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
        version = "0.1.0";
        src = webComponentsSrc;

        nativeBuildInputs = [
          pkgs.nodejs
          pkgs.pnpmConfigHook
          pkgs.pnpm
        ];

        pnpmDeps = pkgs.fetchPnpmDeps {
          inherit (finalAttrs) pname version src;
          fetcherVersion = 5;
          hash = "sha256-9OtRN/eloBIjgjcT1Ejv/VPYYwcmKMaV0zGWxjx7Fdc=";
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

      # Per-member derived source trees re-establishing the parent layout that the
      # two rust-embed reads require. Under crate2nix each local member's src is its
      # own crates/<name> subdir, so the `$CARGO_MANIFEST_DIR/../../` reads in
      # assets.rs and embedded_catalogs.rs would resolve above an isolated member
      # tree and silently embed nothing. These derived trees place the member at
      # $out/crates/<name> and re-materialize the sibling asset dirs two levels up.
      #
      # Fixed derivation names keep these content-addressed: a no-op commit must not
      # rebuild them (the name="ironstar-src" stability discipline).
      ironstarMemberSrc = builtins.path {
        path = inputs.self + "/crates/ironstar";
        name = "ironstar-member-source";
        filter = cargoSourceFilter;
      };
      ironstarAnalyticsInfraMemberSrc = builtins.path {
        path = inputs.self + "/crates/ironstar-analytics-infra";
        name = "ironstar-analytics-infra-member-source";
        filter = cargoSourceFilter;
      };

      # Empty ducklake-catalogs tree: the .db files are gitignored, so
      # ironstar-analytics-infra embeds an empty catalog. rust-embed silently
      # embeds nothing when the folder is absent, so an empty directory is
      # required to materialize the intended empty embed rather than a missing one.
      ducklakeCatalogsSrc = pkgs.runCommand "ironstar-ducklake-catalogs" { } ''
        mkdir -p $out
      '';

      # ironstar member tree: crate at $out/crates/ironstar, with $out/static/dist
      # (the built frontendAssets) two levels up so
      # `#[folder = "$CARGO_MANIFEST_DIR/../../static/dist"]` resolves. The migrations
      # dir (crates/ironstar/migrations, include_str!) travels inside the member tree.
      ironstarSrcInjected = pkgs.runCommand "ironstar-c2n-member-src" { } ''
        mkdir -p $out/crates $out/static
        cp -r ${ironstarMemberSrc} $out/crates/ironstar
        chmod -R u+w $out/crates/ironstar
        rm -rf $out/crates/ironstar/migrations
        cp -r ${migrationsSrc} $out/crates/ironstar/migrations
        cp -r ${frontendAssets} $out/static/dist
      '';

      # ironstar-analytics-infra member tree: crate at $out/crates/<name>, with
      # $out/assets/ducklake-catalogs two levels up so
      # `#[folder = "$CARGO_MANIFEST_DIR/../../assets/ducklake-catalogs"]` resolves.
      ironstarAnalyticsInfraSrcInjected = pkgs.runCommand "ironstar-analytics-infra-c2n-member-src" { } ''
        mkdir -p $out/crates $out/assets
        cp -r ${ironstarAnalyticsInfraMemberSrc} $out/crates/ironstar-analytics-infra
        cp -r ${ducklakeCatalogsSrc} $out/assets/ducklake-catalogs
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
            # DuckDB writes extensions below HOME.
            test.run."*".preRun = "export HOME=$TMPDIR";
          };

          crates = {
            libduckdb-sys = {
              env.HOME = "/tmp";
              # libc++ 22 compares these iterators with ==. DuckDB defines it from
              # 1.5.0 on (duckdb/duckdb fccde6aa19); from then on this can go.
              preConfigure = ''
                tar xzf duckdb.tar.gz
                substituteInPlace duckdb/third_party/thrift/thrift/Thrift.h \
                  --replace-fail "  std::pair<int, const char*> operator*() const" \
                    "  bool operator==(const TEnumIterator& end) { return !(*this != end); }
                  std::pair<int, const char*> operator*() const"
                tar czf duckdb.tar.gz --sort=name --mtime=@0 --owner=0 --group=0 duckdb
                rm -r duckdb
              '';
            };
            aws-lc-sys.nativeBuildInputs = [
              pkgs.cmake
              pkgs.perl
            ];
            ring.nativeBuildInputs = [ pkgs.perl ];
            ironstar = {
              src = ironstarSrcInjected;
              workspaceMember = "crates/ironstar";
            };
            ironstar-analytics-infra = {
              src = ironstarAnalyticsInfraSrcInjected;
              workspaceMember = "crates/ironstar-analytics-infra";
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
      dev = importCargoNix { cargoProfile = "dev"; };
      optimized = importCargoNix { cargoProfile = "release"; };

      # ironstar-core with one fault that only a lint of Cargo.toml finds.
      faulty = importCargoNix {
        cargoProfile = "dev";
        crates.ironstar-core.src = pkgs.runCommand "faulty-crate" { } ''
          mkdir -p $out/src
          echo 'pub fn planted(x: Option<u8>) -> u8 { x.unwrap() }' > $out/src/lib.rs
        '';
      };

      ofEachMember =
        name: suffixes:
        pkgs.linkFarm "ironstar-${name}" (
          lib.concatMap (
            member:
            map (suffix: {
              name = "${member}-${suffix}";
              path = dev.checks."${member}-${suffix}";
            }) suffixes
          ) memberNames
        );
    in
    {
      options.ironstar.rustToolchain = lib.mkOption {
        type = lib.types.package;
        description = "Rust toolchain package for use by other modules";
      };

      config = {
        ironstar.rustToolchain = rustToolchain;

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

          workspace-clippy = ofEachMember "workspace-clippy" [
            "clippy"
            "clippyTests"
          ];
          workspace-test = ofEachMember "workspace-test" [ "tests" ];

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
        # Doctests are off; examples live as integration tests in crates/*/tests/.
        // dev.checks;
      };
    };
}
