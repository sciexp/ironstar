# The app `crate2nix-regen` writes Cargo.nix, and the sums of the files it was made
# from to cargo-nix.sum. The check of the same name compares the sums: a changed
# feature changes no version and would otherwise go unnoticed, and so would a
# Cargo.nix that git put together from two branches. A member of the workspace that
# is new, and so not in the list, changes Cargo.lock, which is.
#
# crate2nix has a check that makes the file again. With a dependency from git it
# needs a build during evaluation, and it does not allow the file to be formatted.
{
  config,
  flake-parts-lib,
  inputs,
  lib,
  ...
}:
let
  inherit (lib) mkOption types;
  cfg = config.crate2nix-regen;
  crates = cfg.root + "/${cfg.crates}";
  # What Cargo finds in a crate by its place, so that no manifest changes with it:
  # the README, the build script, the programs, tests, examples and benchmarks.
  # The paths are joined with +, since a path in a string is copied to the store.
  found =
    crate:
    let
      list =
        below:
        if builtins.pathExists (crate + "/${below}") then builtins.readDir (crate + "/${below}") else { };
      programs =
        below:
        lib.concatLists (
          lib.mapAttrsToList (
            name: kind:
            if kind == "directory" then
              lib.optional (builtins.pathExists (crate + "/${below}/${name}/main.rs")) "${below}/${name}/main.rs"
            else
              lib.optional (lib.hasSuffix ".rs" name) "${below}/${name}"
          ) (list below)
        );
    in
    lib.filter (file: builtins.pathExists (crate + "/${file}")) [
      "README.md"
      "README.txt"
      "README"
      "build.rs"
      "src/lib.rs"
      "src/main.rs"
    ]
    ++ lib.concatMap programs [
      "src/bin"
      "tests"
      "examples"
      "benches"
    ];
  places = shown: crate: map (file: "place  ${shown}/${file}") (found crate);

  own = lib.concatMap (crate: places "${cfg.crates}/${crate}" (crates + "/${crate}")) (
    lib.filter (crate: builtins.pathExists (crates + "/${crate}/Cargo.toml")) (
      lib.attrNames (builtins.readDir crates)
    )
  );

  # The crates that Cargo.lock names without saying where they are from.
  nearby = map (package: package.name) (
    lib.filter (package: !(package ? source)) (lib.importTOML (cfg.root + "/Cargo.lock")).package
  );
  # The sums as sha256sum writes them. The app writes this list down and the check
  # compares it, so the two cannot choose different crates; crate2nix leaves Cargo.lock as
  # it is, so the list is still right after it ran. The files are read here, so
  # that the check is not built again for every other change beside it.
  more =
    own
    ++ lib.concatLists (
      lib.mapAttrsToList (
        path: other:
        assert lib.assertMsg (lib.hasPrefix "../" path)
          "crate2nix-regen.besides: ${path} does not begin with ../; a workspace below the root is no other workspace";
        let
          manifest = crate: "${other.crates}/${crate}/Cargo.toml";
          used = lib.filter (
            crate:
            builtins.pathExists "${other.source}/${manifest crate}"
            && lib.elem (lib.importTOML "${other.source}/${manifest crate}").package.name nearby
          ) (lib.attrNames (builtins.readDir "${other.source}/${other.crates}"));
        in
        map (file: "${builtins.hashFile "sha256" "${other.source}/${file}"}  ${path}/${file}") (
          [ "Cargo.toml" ] ++ map manifest used
        )
        ++ lib.concatMap (
          crate: places "${path}/${other.crates}/${crate}" "${other.source}/${other.crates}/${crate}"
        ) used
      ) cfg.besides
    );

  # The first of these files that lies in the root, as the flake sees it.
  firstOf = files: lib.findFirst builtins.pathExists null (map (file: cfg.root + "/${file}") files);
  # The names under which crate2nix looks for its settings.
  settingsNames = [
    "crate2nix-generate.json"
    "crate2nix.json"
  ];
  settings =
    let
      file = firstOf settingsNames;
      sources = (lib.importJSON file).sources or { };
      withCode = lib.attrNames (lib.filterAttrs (_: source: source.type or null == "Nix") sources);
    in
    if file == null then
      null
    else
      assert lib.assertMsg (withCode == [ ])
        "crate2nix-regen: ${baseNameOf file} names Nix code (${toString withCode}), which would be taken from the directory that the app is started in";
      file;
in
{
  options.crate2nix-regen = {
    root = mkOption {
      type = types.path;
      description = "The directory of Cargo.toml, Cargo.lock, Cargo.nix and cargo-nix.sum.";
    };
    crates = mkOption {
      type = types.str;
      default = "crates";
      description = "The directory below the root with one directory for each member of the workspace.";
    };
    command = mkOption {
      type = types.str;
      default = "nix run .#crate2nix-regen";
      example = "just nix cargo-nix";
      description = "How the project calls the app; the check names it when it fails.";
    };
    besides = mkOption {
      type = types.attrsOf (
        types.submodule {
          options = {
            source = mkOption {
              type = types.path;
              description = "The same files as the flake sees them.";
            };
            crates = mkOption {
              type = types.str;
              default = "crates";
              description = "The directory below it with one directory for each crate.";
            };
          };
        }
      );
      default = { };
      example = lib.literalExpression "{ \"../library\".source = inputs.library; }";
      description = "Workspaces beside this one whose crates are used from there, by their path from the root, which begins with `../`. That path is what Cargo.nix names; the files are taken from `source`. The manifests of the crates that Cargo.lock names are summed too.";
    };
    cargoConfig = mkOption {
      type = types.nullOr types.path;
      default = firstOf [
        ".cargo/config"
        ".cargo/config.toml"
      ];
      defaultText = lib.literalMD "the project's own `.cargo/config` or `.cargo/config.toml`, if it has one";
      example = lib.literalExpression "./cargo/local.toml";
      description = "A Cargo configuration to run with. The app installs it as `.cargo/config.toml` in its copy of the root, so relative paths in it begin at the root. It takes the file from the flake it was built from, and none from the directory it is started in.";
    };
    place = mkOption {
      type = types.nullOr types.str;
      default = null;
      example = "projects/program";
      description = "Where the root lies, from the top of a git repository. By default it is the top itself, or, with `besides`, where it lies in the repository that the app runs in. Cargo.nix names the directories above the root, so a project with `besides` that lies in two repositories sets this to get the same file in both.";
    };
  };

  options.perSystem = flake-parts-lib.mkPerSystemOption (
    {
      config,
      options,
      pkgs,
      system,
      ...
    }:
    {
      options.crate2nix-regen = {
        crate2nix = mkOption {
          type = types.package;
          default =
            (inputs.crate2nix
              or (throw "crate2nix-regen needs the input `crate2nix`, or `perSystem.crate2nix-regen.crate2nix`")
            ).packages.${system}.default;
          defaultText = lib.literalExpression "inputs.crate2nix.packages.\${system}.default";
          description = "The crate2nix that writes the file.";
        };
        rustToolchain = mkOption {
          type = types.package;
          default = pkgs.cargo;
          defaultText = lib.literalExpression "pkgs.cargo";
          description = "The cargo that crate2nix asks.";
        };
        treefmt = mkOption {
          type = types.nullOr types.package;
          default = if options ? treefmt then config.treefmt.build.wrapper else null;
          defaultText = lib.literalMD "treefmt-nix's program where the project imports it";
          description = "Formats the new Cargo.nix, before its sum is taken.";
        };
      };

      config =
        let
          its = config.crate2nix-regen;
        in
        {
          apps.crate2nix-regen = {
            type = "app";
            meta.description = "Write Cargo.nix and cargo-nix.sum again, from the manifests and Cargo.lock";
            program = lib.getExe (
              pkgs.writeShellApplication {
                name = "crate2nix-regen";
                runtimeInputs = [
                  its.crate2nix
                  its.rustToolchain
                  pkgs.coreutils
                  pkgs.git
                  pkgs.gnutar
                  pkgs.findutils
                ]
                ++ lib.optional (its.treefmt != null) its.treefmt;
                text = ''
                  if [ ! -e Cargo.lock ] || [ ! -e Cargo.toml ]; then
                    echo "run this in the directory of Cargo.lock" >&2
                    exit 1
                  fi
                  # Each would be written wherever the link leads.
                  for file in Cargo.nix cargo-nix.sum crate-hashes.json registry-hashes.json; do
                    if [ -L "$file" ]; then
                      echo "$file is a link; nothing was written" >&2
                      exit 1
                    fi
                  done
                  # Cargo looks for a .cargo, which can name programs to run, in every folder above the
                  # copy too. Another account could put one into a shared folder for temporary files, and
                  # into cargo's own folder it can write nothing.
                  home=''${CARGO_HOME:-$HOME/.cargo}
                  mkdir -p "$home"
                  copy=$(mktemp -d "$(realpath "$home")/crate2nix-regen.XXXXXX")
                  trap 'rm -rf "$copy"' EXIT
                  # crate2nix writes down every directory up to the root of the
                  # repository, so it runs on a copy that is a root itself.
                  mkdir "$copy/.git"
                  # A file that was deleted is still among those git names.
                  there() { while IFS= read -r -d "" file; do [ ! -e "$file" ] || printf '%s\0' "$file"; done; }
                  at=$copy/${
                    if cfg.place != null then
                      lib.escapeShellArg cfg.place
                    else if cfg.besides == { } then
                      ""
                    else
                      "$(git rev-parse --show-prefix)"
                  }
                  mkdir -p "$at"
                  git ls-files -z | there | tar -c --null -T - | tar -x -C "$at"
                  # The files may come from somebody else, so the settings that can name code to run come
                  # from the flake that this app was built from.
                  (cd "$at" && rm -rf .cargo ${lib.escapeShellArgs settingsNames})
                ''
                + lib.concatStrings (
                  lib.mapAttrsToList (path: other: ''
                    mkdir -p "$at"/${lib.escapeShellArg path}
                    cp -R --no-preserve=mode,ownership ${other.source}/. "$at"/${lib.escapeShellArg path}
                  '') cfg.besides
                )
                + lib.optionalString (cfg.cargoConfig != null) ''
                  mkdir -p "$at/.cargo"
                  cp --no-preserve=mode ${cfg.cargoConfig} "$at/.cargo/config.toml"
                ''
                + lib.optionalString (settings != null) ''
                  cp --no-preserve=mode ${settings} "$at"/${baseNameOf settings}
                ''
                + ''
                  (cd "$at" && crate2nix generate)
                  rm -f crate-hashes.json
                  cp "$at/Cargo.nix" .
                  [ ! -e "$at/crate-hashes.json" ] || cp "$at/crate-hashes.json" .
                ''
                + lib.optionalString (its.treefmt != null) ''
                  treefmt Cargo.nix
                ''
                + ''
                  # Else the machine's language decides the order of the crates.
                  export LC_ALL=C
                  sha256sum Cargo.nix Cargo.lock Cargo.toml ${lib.escapeShellArg cfg.crates}/*/Cargo.toml > cargo-nix.sum
                ''
                + ''
                  printf '%s' ${lib.escapeShellArg (lib.concatLines more)} >> cargo-nix.sum
                '';
              }
            );
          };

          checks.crate2nix-regen =
            pkgs.runCommand "crate2nix-regen"
              {
                src = lib.fileset.toSource {
                  inherit (cfg) root;
                  fileset = lib.fileset.unions (
                    map (file: cfg.root + "/${file}") [
                      "Cargo.lock"
                      "Cargo.nix"
                      "Cargo.toml"
                      "cargo-nix.sum"
                    ]
                    ++ [ (lib.fileset.fileFilter (file: file.name == "Cargo.toml") crates) ]
                  );
                };
              }
              ''
                cd $src
                again() { echo "$1; run "${lib.escapeShellArg "`${cfg.command}`"} >&2; exit 1; }
                theirs='^place  |  \.\./'
                grep -vE "$theirs" cargo-nix.sum | sha256sum --check --quiet || again "Cargo.nix is not what these files give"
                diff <(grep -E "$theirs" cargo-nix.sum) <(printf '%s' ${lib.escapeShellArg (lib.concatLines more)}) ||
                  again "Cargo.nix was made when other files were there, or from other manifests of the crates beside it"
                touch $out
              '';
        };
    }
  );
}
