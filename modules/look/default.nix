{
  perSystem =
    { pkgs, self', ... }:
    {
      packages.look = pkgs.writeShellApplication {
        name = "look";
        meta.description = "Start ironstar without signing in, with data of its own in the home directory";
        runtimeInputs = [
          pkgs.coreutils
          pkgs.curl
          pkgs.gnugrep
          self'.packages.ironstar
        ];
        # SC2086: the names of the settings, on one line.
        excludeShellChecks = [ "SC2086" ];
        text = builtins.readFile ./look.sh;
      };

      checks.look =
        pkgs.runCommand "look-check"
          {
            nativeBuildInputs = [ self'.packages.look ];
            __darwinAllowLocalNetworking = true;
          }
          ''
            export HOME=$PWD IRONSTAR_PORT=3967
            if IRONSTAR_HOST=0.0.0.0 look 2>refused; then
              echo "look let other machines in" >&2
              exit 1
            fi
            grep -q "answers only on this machine" refused

            look >said 2>&1 &
            for _ in $(seq 300); do
              grep -q "^Open http" said && break
              sleep 0.2
            done
            cat said
            grep -q "^Open http://127.0.0.1:3967/dashboard" said
            test -e .local/state/ironstar/look/ironstar.db
            if look 2>second; then exit 1; fi
            grep -q "port 3967 already" second
            kill $!
            touch $out
          '';
    };
}
