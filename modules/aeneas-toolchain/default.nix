# The tools that translate Rust to Lean, and with them the one Rust nightly and
# the one Lean that a project may use: Charon and Aeneas, as their makers bundle
# them, work with no other.
#
# It needs the flake input `rust-overlay`.
{
  config,
  flake-parts-lib,
  inputs,
  lib,
  ...
}:
let
  inherit (lib) mkOption types;
  cfg = config.aeneas-toolchain;
  pin = lib.importJSON ./pin.json;

  rustChannel = (lib.importTOML (cfg.root + "/rust-toolchain.toml")).toolchain.channel;
  leanToolchain = lib.trim (builtins.readFile (cfg.root + "/${cfg.leanToolchain}"));
in
{
  imports = [
    ./aeneas.nix
    ./charon.nix
    ./lean.nix
  ];

  options.perSystem = flake-parts-lib.mkPerSystemOption {
    options.aeneas-toolchain = {
      assets = mkOption {
        type = types.lazyAttrsOf (types.lazyAttrsOf types.package);
        internal = true;
        description = "What pin.json names, by its entry there and the system it is for.";
      };
      rustToolchain = mkOption {
        type = types.package;
        internal = true;
        description = "What charon-driver is linked against and what charon calls.";
      };
    };
  };

  options.aeneas-toolchain = {
    root = mkOption {
      type = types.path;
      description = "The project's directory, which holds rust-toolchain.toml.";
    };
    leanToolchain = mkOption {
      type = types.str;
      default = "spec/lean-toolchain";
      description = "The project's file that names its Lean.";
    };
    crates = mkOption {
      type = types.listOf types.str;
      example = [ "crates" ];
      description = "Directories below the root with the project's own crates, which switch on nothing that only a nightly has. The settings of cargo and rustfmt at the root are read as well.";
    };
    unstable = mkOption {
      default = [ ];
      description = "Unstable features, flags and options that a crate needs all the same, as the check names them, with the reason.";
      type = types.listOf (
        types.submodule {
          options = {
            file = mkOption { type = types.str; };
            feature = mkOption { type = types.str; };
            reason = mkOption { type = types.str; };
          };
        }
      );
    };
  };

  config.perSystem =
    {
      pkgs,
      self',
      system,
      ...
    }:
    let
      assets =
        {
          version,
          urlTemplate,
          platforms,
          hashes,
        }:
        lib.mapAttrs (
          system: platform:
          let
            url = lib.replaceStrings [ "{version}" "{platform}" ] [ version platform ] urlTemplate;
          in
          pkgs.fetchurl {
            inherit url;
            # Nix looks for a download by name and hash alone. With the version in
            # the name, one that moved without its hash is not taken from the store.
            name = "${version}-${baseNameOf url}";
            hash = hashes.${system};
          }
        ) platforms;
      bundles = assets pin.aeneas;

      rustToolchain =
        (
          (inputs.rust-overlay
            or (throw "aeneas-toolchain needs the input `rust-overlay`, from which it takes the Rust nightly that charon runs with")
          ).lib.mkRustBin
            { }
            pkgs
        ).nightly.${lib.removePrefix "nightly-" rustChannel}.minimal.override
        {
          extensions = [
            "llvm-tools-preview"
            "miri"
            "rust-src"
            "rustc-dev"
          ];
        };

      # A wrong nightly would show on a Mac only when charon is started, so the
      # files are compared, and the bundles of all systems at once.
      parity =
        {
          name,
          ours,
          file,
          marker,
          read,
        }:
        ''
          for bundle in ${toString (lib.attrValues bundles)}; do
            tar -xzOf $bundle ${marker} > marker || {
              echo "${name}: no ${marker} in $bundle; its makers have laid it out anew" >&2
              exit 1
            }
            theirs=$(${read} marker)
            if [ "$theirs" != ${lib.escapeShellArg ours} ]; then
              echo "${name}: the two differ" >&2
              echo "  ${file}: "${lib.escapeShellArg ours} >&2
              echo "  ${marker} in $bundle: $theirs" >&2
              echo "the bundle decides: write into ${file} what it says" >&2
              exit 1
            fi
          done
        '';
    in
    {
      aeneas-toolchain = {
        inherit rustToolchain;
        assets = {
          aeneas = bundles;
          lean = assets pin.lean;
        };
      };

      checks = {
        aeneas-toolchain-rust-parity = pkgs.runCommand "aeneas-toolchain-rust-parity" { } ''
          ${parity {
            name = "aeneas-toolchain-rust-parity";
            ours = rustChannel;
            file = "rust-toolchain.toml";
            marker = "rust-toolchain";
            read = ''sed -n 's/^channel = "\(.*\)"$/\1/p' '';
          }}
          touch $out
        '';

        aeneas-toolchain-unstable-features =
          let
            source = lib.fileset.toSource {
              inherit (cfg) root;
              fileset = lib.fileset.unions (
                # The settings of a workspace lie above its crates.
                map (file: lib.fileset.maybeMissing (cfg.root + "/${file}")) [
                  ".cargo"
                  ".rustfmt.toml"
                  "Cargo.toml"
                  "rustfmt.toml"
                ]
                ++ map (
                  directory:
                  lib.fileset.fileFilter (
                    file:
                    file.hasExt "rs"
                    || lib.elem file.name [
                      ".rustfmt.toml"
                      "Cargo.toml"
                      "config"
                      "config.toml"
                      "rustfmt.toml"
                    ]
                  ) (cfg.root + "/${directory}")
                ) cfg.crates
              );
            };
            allowed = pkgs.writeText "aeneas-toolchain-unstable-features-allowed" (
              lib.concatMapStrings (entry: "${entry.file}: ${entry.feature}\n") cfg.unstable
            );
          in
          pkgs.runCommand "aeneas-toolchain-unstable-features" { nativeBuildInputs = [ pkgs.python3 ]; } ''
            mkdir -p planted/.cargo
            cat > planted/lib.rs <<'EOF'
            //! #![feature(in_a_comment)]
            #![cfg_attr(
                any(test, target_os = "macos"),
                feature(second, third)
            )]
            const GLOB: &str = "src/*"; const TEXT: &str = "#![feature(in_a_text)]";
            #![feature(first)] // */
            #![cfg(feature = "ours")]
            EOF
            cat > planted/build.rs <<'EOF'
            fn main() { println!("cargo::rustc-env=RUSTC_BOOTSTRAP=1"); }
            EOF
            echo 'cargo-features = ["fourth"]' > planted/Cargo.toml
            cat > planted/.cargo/config.toml <<'EOF'
            # RUSTC_BOOTSTRAP
            [unstable]
            build-std = ["core"]
            [build]
            rustflags = ["-Z", "threads=8", "-C", "debuginfo=0"]
            [target.x86_64-unknown-linux-gnu]
            rustflags = "-Zshare-generics=y"
            [env]
            RUSTC_BOOTSTRAP = "1"
            EOF
            echo 'group_imports = "One"' > planted/rustfmt.toml
            printf 'max_width = 90\nwrap_comments = true\n' > planted/.rustfmt.toml
            cat > expected <<'EOF'
            .cargo/config.toml: RUSTC_BOOTSTRAP
            .cargo/config.toml: build-std
            .cargo/config.toml: share-generics
            .cargo/config.toml: threads
            .rustfmt.toml: wrap_comments
            Cargo.toml: fourth
            build.rs: RUSTC_BOOTSTRAP
            lib.rs: first
            lib.rs: second
            lib.rs: third
            rustfmt.toml: group_imports
            EOF
            python3 ${./unstable.py} planted | diff -u expected - || {
              echo "aeneas-toolchain-unstable-features: the planted features are not found as expected" >&2
              exit 1
            }
            python3 ${./unstable.py} ${source} > found
            LC_ALL=C sort ${allowed} | diff -u - found || {
              echo "aeneas-toolchain-unstable-features: a line with + is something that only a nightly has; do without it, or give the reason in aeneas-toolchain.unstable" >&2
              echo "a line with - is an exception that nothing needs any more" >&2
              exit 1
            }
            touch $out
          '';
      }
      // lib.optionalAttrs (bundles ? ${system}) {
        # Each starts its programs once.
        aeneas-toolchain-aeneas = self'.packages.aeneas-toolchain-aeneas;
        aeneas-toolchain-charon = self'.packages.aeneas-toolchain-charon;

        aeneas-toolchain-lean-parity =
          pkgs.runCommand "aeneas-toolchain-lean-parity"
            { nativeBuildInputs = [ self'.packages.aeneas-toolchain-lean ]; }
            ''
              ${parity {
                name = "aeneas-toolchain-lean-parity";
                ours = leanToolchain;
                file = cfg.leanToolchain;
                marker = "backends/lean/lean-toolchain";
                read = "cat";
              }}
              lean --version | grep -F ${lib.escapeShellArg "version ${lib.removePrefix "leanprover/lean4:v" leanToolchain},"} || {
                echo "aeneas-toolchain-lean-parity: pin.json has $(lean --version)" >&2
                echo "give it the version in ${cfg.leanToolchain} and that version's hashes" >&2
                exit 1
              }
              touch $out
            '';
      };
    };
}
