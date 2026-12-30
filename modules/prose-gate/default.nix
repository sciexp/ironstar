# Refuses a commit whose message, or whose new or changed Markdown or comments,
# break one of the project's rules for writing: the commit hooks `prose-gate`
# and `prose-gate-message`, the package `prose-gate`, and a check that tests it.
#
# What is particular to the project stands in its .gitattributes, for paths that
# are not judged, in .prose-rules and in .prose-exceptions. A copy of this
# directory inside another project is not edited there, the list of rules included.
{ config, lib, ... }:
let
  inherit (lib) mkOption types;
  cfg = config.prose-gate;
in
{
  imports = [
    ./gate.nix
    ./uncomment.nix
  ];

  options.prose-gate = {
    hooks = mkOption {
      type = types.bool;
      default = true;
      description = "Whether the gate judges each commit, which needs the flake module of git-hooks.nix. Without the hooks the project has the program alone.";
    };
    projectHas = mkOption {
      type = types.nullOr types.str;
      default = null;
      example = "crates/server";
      description = "A path that only the project's top directory holds. Inside a larger repository the gate then judges the project's files and no others.";
    };
  };

  config.perSystem =
    { options, self', ... }:
    let
      inherit (self'.packages) prose-gate;
    in
    # Within mkMerge, since a module may not ask for the options before it is one.
    lib.mkMerge [
      { checks.prose-gate = prose-gate.tests.self-test; }
      (
        if !cfg.hooks then
          { }
        else if !(options ? pre-commit) then
          throw "prose-gate sets commit hooks and needs the flake module of git-hooks.nix: name it as an input and add its `flakeModule` to `imports`"
        else
          {
            # No filter for files here: the gate names what it does not judge.
            pre-commit.settings.hooks.prose-gate = {
              enable = true;
              name = "prose-gate";
              entry = "${lib.getExe prose-gate} --hook";
              pass_filenames = true;
              verbose = true;
            };
            pre-commit.settings.hooks.prose-gate-message = {
              enable = true;
              name = "prose-gate-message";
              entry = "${lib.getExe prose-gate} --message";
              stages = [ "commit-msg" ];
            };
          }
      )
    ];
}
