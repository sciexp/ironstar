# Holds a project's justfile to one form: the justfile only imports and names
# modules, each recipe is a call and not a program, and every `just` command
# named in the project's texts exists.
#
# A copy of this directory inside another project is not edited there.
{ config, lib, ... }:
let
  cfg = config.justfile-lint;
  types = lib.types;
in
{
  options.justfile-lint = {
    root = lib.mkOption {
      type = types.path;
      description = "The project's directory, which holds its justfile.";
    };
    scan = lib.mkOption {
      type = types.listOf types.str;
      description = "Directories and files below the root, beside the justfiles themselves, whose `just` and `make` commands must exist.";
    };
    exceptions = lib.mkOption {
      default = [ ];
      description = "Recipes that are more than a call, each with the hash of its body, which the check prints, and the reason.";
      type = types.listOf (
        types.submodule {
          options = {
            recipe = lib.mkOption { type = types.str; };
            bodySha256 = lib.mkOption { type = types.str; };
            reason = lib.mkOption { type = types.str; };
          };
        }
      );
    };
    allowances = lib.mkOption {
      default = [ ];
      description = "Commands in the scanned texts that name no recipe on purpose, with the reason.";
      type = types.listOf (
        types.submodule {
          options = {
            file = lib.mkOption { type = types.str; };
            name = lib.mkOption { type = types.str; };
            reason = lib.mkOption { type = types.str; };
          };
        }
      );
    };
  };

  config.perSystem =
    { pkgs, ... }:
    let
      python = pkgs.python3.interpreter;
      json = name: value: pkgs.writeText "justfile-lint-${name}.json" (builtins.toJSON value);
      files = map (lib.path.append cfg.root);
      existing = map lib.fileset.maybeMissing;
      source = lib.fileset.toSource {
        inherit (cfg) root;
        fileset = lib.fileset.difference (lib.fileset.unions (
          existing (files [
            "justfile"
            "justfiles"
            "Makefile"
          ])
          ++ files cfg.scan
        )) (lib.fileset.intersection cfg.root ./.);
      };
      # Rule names: a name opening a line, a colon not starting an assignment, no special targets.
      targets = ''
        targets() { if [ -e "$1" ]; then grep -E '^[A-Za-z0-9_.-]+(:|::)([^:=]|$)' "$1" | sed 's/:.*//' | grep -v '^\.'; fi; }
      '';
      # Beside fixture/tree. As files they would be Nix that a loader imports.
      planted = {
        "modules/apps/caller.nix" = ''
          runtimeInputs = [
            pkgs.coreutils
            pkgs.just
          ];
        '';
        "pkgs/by-name/clean/package.nix" = ''
          # just is not listed here
          runtimeInputs = [
            coreutils
            justfile-tools
          ];
        '';
        "pkgs/by-name/excepted/package.nix" = ''
          runtimeInputs = [
            just
            coreutils
          ];
        '';
        "pkgs/by-name/stale/package.nix" = ''
          runtimeInputs = [ coreutils ];
        '';
      };
      # Each judge first has to find what is planted in its fixture.
      check =
        name: script:
        pkgs.runCommand name { nativeBuildInputs = [ pkgs.just ]; } ''
          export HOME=$TMPDIR
          ${targets}
          judged() { # findings, what is expected
            diff -u "$2" "$1" || { echo "${name}: $3" >&2; exit 1; }
          }
          ${script}
          touch $out
        '';
    in
    {
      checks.justfile-lint-recipes = check "justfile-lint-recipes" ''
        fixture=${./entry-points/fixture}
        just --justfile $fixture/justfile --dump --dump-format json > fixture.json
        ${python} ${./entry-points/judge.py} --dump fixture.json \
          --exceptions $fixture/exceptions.json --source-root $fixture > planted.txt
        judged planted.txt $fixture/expected.txt "a planted fault is not found as expected"
        just --justfile ${source}/justfile --dump --dump-format json > tree.json
        ${python} ${./entry-points/judge.py} --dump tree.json --exceptions ${
          json "exceptions" (
            lib.listToAttrs (map (entry: lib.nameValuePair entry.recipe entry.bodySha256) cfg.exceptions)
          )
        } --source-root ${source} > findings.txt
        ${python} ${./entry-points/only-modules.py} ${source}/justfile >> findings.txt
        judged findings.txt /dev/null "the lines with + have to go"
      '';
      checks.justfile-lint-references = check "justfile-lint-references" ''
        fixture=${./references/fixture}
        cp -r --no-preserve=mode $fixture/tree tree
        ${lib.concatStrings (
          lib.mapAttrsToList (path: text: ''
            install -Dm644 ${pkgs.writeText (baseNameOf path) text} tree/${path}
          '') planted
        )}
        targets $fixture/Makefile > planted-targets.txt
        just --justfile $fixture/justfile --dump --dump-format json > fixture.json
        ${python} ${./references/judge.py} --dump fixture.json --root tree --scan . \
          --allowances $fixture/allowances.json --exceptions $fixture/exceptions.json \
          --make-targets planted-targets.txt > planted.txt
        judged planted.txt $fixture/expected.txt "a planted fault is not found as expected"
        targets ${source}/Makefile > targets.txt
        just --justfile ${source}/justfile --dump --dump-format json > tree.json
        ${python} ${./references/judge.py} --dump tree.json --root ${source} \
          --scan justfile justfiles ${lib.escapeShellArgs cfg.scan} --allowances ${
            json "allowances" (map (entry: { inherit (entry) file name; }) cfg.allowances)
          } --exceptions ${json "none" [ ]} --make-targets targets.txt > findings.txt
        judged findings.txt /dev/null "the lines with + have to go"
      '';
    };
}
