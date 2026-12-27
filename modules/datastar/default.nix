# Keeps the vendored browser file of Datastar at the release that datastar.json
# pins, and the release, the Rust crate and the pages' requests in agreement.
#
# The original is kit/datastar in the repository this comes from. A project
# that has to build alone holds a copy and sets `datastar` in a file of its own
# beside it; the copy itself is not edited.
{ config, lib, ... }:
let
  cfg = config.datastar;
  pin = lib.importJSON (cfg.root + "/datastar.json");
  crate = lib.findFirst (
    package: package.name == "datastar"
  ) (throw "no datastar in ${toString cfg.cargoLock}") (lib.importTOML cfg.cargoLock).package;
  below = path: cfg.root + "/${path}";
  source = lib.fileset.toSource {
    inherit (cfg) root;
    fileset = lib.fileset.unions (
      map below (
        [
          "datastar.json"
          pin.license
        ]
        ++ pin.copies
        ++ map (glob: lib.removeSuffix "/" (lib.head (lib.splitString "*" glob))) pin.pages
      )
    );
  };
in
{
  options.datastar = {
    root = lib.mkOption {
      type = lib.types.path;
      description = "The project's directory, which holds datastar.json.";
    };
    cargoLock = lib.mkOption {
      type = lib.types.path;
      description = "The lock that names the version of the crate `datastar`.";
    };
  };

  config.perSystem =
    { pkgs, ... }:
    let
      datastar = pkgs.writeShellApplication {
        name = "datastar";
        runtimeInputs = [ pkgs.python3 ];
        text = ''exec python3 ${./datastar.py} "$@"'';
      };
    in
    {
      apps.datastar = {
        type = "app";
        meta.description = "Write the copies of Datastar's browser file, and move the release they follow";
        program = lib.getExe datastar;
      };
      checks.datastar =
        let
          crateSource = pkgs.fetchurl {
            url = "https://static.crates.io/crates/datastar/datastar-${crate.version}.crate";
            sha256 = crate.checksum;
          };
        in
        pkgs.runCommand "datastar" { nativeBuildInputs = [ datastar ]; } ''
          mkdir crate
          tar -xzf ${crateSource} -C crate --strip-components=1

          # A renamed option and a changed copy, which the check has to find.
          cp -r ${source} planted
          chmod -R u+w planted
          echo "@get('/', {{retry: 'never', noSuchOption: {{retry: 1}}}})" > planted/page
          echo >> planted/${lib.escapeShellArg (lib.head pin.copies)}
          ${lib.getExe pkgs.jq} '.pages = ["page"]' ${source}/datastar.json > planted/datastar.json
          if (cd planted && datastar check) 2> found; then echo "nothing planted is found"; exit 1; fi
          [ "$(wc -l < found)" = 2 ] && grep -q noSuchOption found && grep -q 'is not the file' found || {
            echo "found instead of what is planted:"; cat found; exit 1
          }

          cd ${source}
          datastar check "$NIX_BUILD_TOP/crate"
          touch $out
        '';
    };
}
