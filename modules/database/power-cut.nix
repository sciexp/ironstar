# Whatever ironstar has answered is there after the power went at any moment, and every version of a
# dataset that its log names has its rows.
#
# dm-log-writes notes a write only once a flush that came after it has ended, or when the write itself
# waited for the disk. So a write that a disk has taken and could still lose from its cache is not in
# the log yet. If ironstar has already answered, the mark of that answer stands in the log before the
# write. A cut is a disk with everything up to one entry of that log and nothing after.
#
# It needs a machine with KVM, which our build of every change does not have:
#   nix build .#legacyPackages.x86_64-linux.power-cut
#
# Run it when the version of Turso or Lance changes, or a line of ironstar-database,
# ironstar-event-store or ironstar-analytics-infra, and say in modules/README.md which state it has
# seen.
_: {
  perSystem =
    {
      config,
      lib,
      pkgs,
      self',
      ...
    }:
    let
      # An ironstar that does not wait for the disk before it answers.
      hasty = config.ironstar.withCrates {
        ironstar-database.src = pkgs.runCommand "hasty-database" { } ''
          cp -r ${../../crates/ironstar-database} $out
          chmod -R u+w $out
          substituteInPlace $out/src/lib.rs --replace-fail \
            'connection.pragma_update("foreign_keys", "ON").await?;' \
            'connection.pragma_update("foreign_keys", "ON").await?;
             connection.pragma_update("synchronous", "NORMAL").await?;'
        '';
      };
      # The publisher, with an ironstar that writes something as Lance does by itself.
      hastyPublisher =
        waits: doesNot:
        let
          crates = config.ironstar.withCrates {
            ironstar-analytics-infra.src = pkgs.runCommand "hasty-tables" { } ''
              cp -r ${../../crates/ironstar-analytics-infra} $out
              chmod -R u+w $out
              substituteInPlace $out/src/tables.rs --replace-fail \
                ${lib.escapeShellArg waits} ${lib.escapeShellArg doesNot} --replace-fail \
                "flush_folder(changed).await?;" "let _ = changed;"
            '';
          };
        in
        "${crates.workspaceMembers.ironstar.examplesBuild}/${publisher}";
      hastyRows = hastyPublisher "with_static_options(waiting())" "with_static_options(HashMap::new())";
      hastyList = hastyPublisher ".storage_options(waiting())" "";
      publisher = "examples/power_cut";
    in
    lib.mkIf pkgs.stdenv.hostPlatform.isLinux {
      legacyPackages.power-cut = pkgs.testers.runNixOSTest {
        name = "ironstar-power-cut";
        globalTimeout = 2700;
        nodes.machine = {
          virtualisation.emptyDiskImages = [
            512
            4096
            512
          ];
          virtualisation.memorySize = 2048;
          virtualisation.cores = 2;
          boot.kernelModules = [ "dm_log_writes" ];
          environment.systemPackages = [
            self'.packages.ironstar
            pkgs.sqlite
            pkgs.lvm2.bin
            pkgs.curl
            (pkgs.writeShellScriptBin "replay-log" ''exec ${pkgs.xfstests}/lib/xfstests/src/log-writes/replay-log "$@"'')
          ];
          environment.etc."disk.sh".text = ''
            # The disk that is written down, at /mnt/at.
            begin() { # <mount options>
              wipefs -af /dev/vdb /dev/vdc >/dev/null; dd if=/dev/zero of=/dev/vdc bs=1M count=8 status=none
              dmsetup create logw --table "0 $(blockdev --getsz /dev/vdb) log-writes /dev/vdb /dev/vdc"
              mkfs.ext4 -q /dev/mapper/logw
              mkdir -p /mnt/at; mount -o "$1" /dev/mapper/logw /mnt/at
            }
            end() {
              umount /mnt/at; dmsetup remove logw
              # What udev read from the log's disk before dm-log-writes wrote there may still be in memory.
              blockdev --flushbufs /dev/vdc
            }
          '';
          environment.etc."work.sh".source = pkgs.writeShellScript "work" ''
            # work.sh <todos> <mount options> <ironstar>: every answered command gets a mark. The
            # datasets that come with ironstar are brought in meanwhile.
            set -eu
            . /etc/disk.sh
            many=$1 ironstar=$3
            begin "$2"
            export IRONSTAR_DATABASE=/mnt/at/log.db IRONSTAR_ENABLE_ZENOH=false
            $ironstar --local >/tmp/ironstar.log 2>&1 & server=$!
            for n in $(seq 150); do curl -sf localhost:3000/health >/dev/null && break; sleep 0.2; done
            curl -sf localhost:3000/health >/dev/null || { cat /tmp/ironstar.log; exit 1; }
            for n in $(seq $many); do
              curl -sf -H 'content-type: application/json' -d "{\"text\":\"$n\"}" localhost:3000/todos/api >/dev/null
              dmsetup message logw 0 mark ack-$n
              if [ $n = $((many / 2)) ]; then $ironstar copy /mnt/at/copy.db; dmsetup message logw 0 mark copied; fi
            done
            kill -9 $server; wait $server || true
            end
          '';
          environment.etc."publish.sh".source = pkgs.writeShellScript "publish" ''
            # publish.sh <versions> <publisher>: every published version of a dataset gets a mark.
            set -eu
            . /etc/disk.sh
            begin barrier=1
            mkdir /mnt/at/tables
            export IRONSTAR_DATABASE=/mnt/at/log.db IRONSTAR_DATA_DIR=/mnt/at/tables
            $2 publish $1 dmsetup message logw 0 mark
            end
          '';
          environment.etc."cut.sh".source = pkgs.writeShellScript "cut" ''
            # cut.sh <entry> <answered> <copied 0|1> <published>: prints how many are there, or what is
            # wrong.
            set -eu
            blkdiscard -f -z /dev/vdd
            replay-log --log /dev/vdc --replay /dev/vdd --limit $1 >/dev/null
            mkdir -p /mnt/cut; mount /dev/vdd /mnt/cut
            trap 'umount /mnt/cut' EXIT
            rm -f /tmp/c.db*
            if [ ! -e /mnt/cut/log.db ]; then
              [ $(($2 + $4)) = 0 ] || { echo "cut $1: $(($2 + $4)) were answered, 0 are there"; exit 1; }
              echo "cut $1: 0 answered, 0 there"; exit 0
            fi
            IRONSTAR_DATABASE=/mnt/cut/log.db ironstar copy /tmp/c.db >/tmp/copy.log 2>&1 || { tail -2 /tmp/copy.log; echo "cut $1: cannot be opened"; exit 1; }
            [ "$(sqlite3 /tmp/c.db 'pragma integrity_check')" = ok ] || { echo "cut $1: damaged"; exit 1; }
            # A cut can take the table of the events as well.
            there=0
            if [ "$(sqlite3 /tmp/c.db "select count(*) from sqlite_schema where name='events'")" = 1 ]; then
              there=$(sqlite3 /tmp/c.db "select count(*) from events where aggregate_type='Todo'")
            fi
            [ $there -ge $2 ] || { echo "cut $1: $2 were answered, $there are there"; exit 1; }
            [ $there -le $(($2 + 1)) ] || { echo "cut $1: $2 were answered, $there are there, too many"; exit 1; }
            if [ $3 = 1 ]; then
              cp /mnt/cut/copy.db /tmp/d.db && [ "$(sqlite3 /tmp/d.db 'pragma integrity_check')" = ok ] || { echo "cut $1: the copy is not whole"; exit 1; }
            fi
            mkdir -p /mnt/cut/tables
            said=$(IRONSTAR_DATABASE=/tmp/c.db IRONSTAR_DATA_DIR=/mnt/cut/tables \
              ${config.ironstar.examples}/${publisher} check 2>/tmp/check.log) || { echo "cut $1: $(tail -1 /tmp/check.log)"; exit 1; }
            versions=''${said%% *}
            [ $versions -ge $4 ] || { echo "cut $1: $4 were published, $versions are there"; exit 1; }
            [ $versions -le $(($4 + 1)) ] || { echo "cut $1: $4 were published, $versions are there, too many"; exit 1; }
            echo "cut $1: $2 answered, $there there; $4 published, $said"
          '';
        };
        testScript = ''
          import re
          machine.wait_for_unit("multi-user.target")

          def entry(mark):
              out = machine.succeed(f"replay-log --log /dev/vdc --find --end-mark {mark} 2>&1")
              return int(re.findall(r"\d+", out)[0])

          def cuts(mark, many, tries, copied=float("inf")):
              marks = [entry(f"{mark}-{n}") for n in range(1, many + 1)]
              first, last = marks[0], marks[-1]
              print("marks", marks[:5], "...", last, "copied", copied)
              bad = []
              between = 0
              for k in range(tries):
                  at = first + (last - first) * k // (tries - 1)
                  done = sum(1 for m in marks if m <= at)
                  answered, published = (done, 0) if mark == "ack" else (0, done)
                  between += at not in marks
                  code, out = machine.execute(f"/etc/cut.sh {at} {answered} {int(copied <= at)} {published} 2>&1")
                  print(out.strip())
                  if code != 0:
                      bad.append(out.strip())
              print(f"{tries} cuts, {between} of them between two marks, {len(bad)} bad")
              return bad

          def notices(bad, tries, loss):
              # Only what a cut has lost counts here, and no failure of the test itself.
              lost = sum(bool(re.search(rf"^cut \d+: ({loss})", out, re.M)) for out in bad)
              assert lost >= tries / 2, f"only {lost} of {tries} cuts have lost something"

          of_the_log = r"\d+ were answered, \d+ are there$|damaged$|cannot be opened$"

          with subtest("whatever was answered is there after the power went"):
              machine.succeed("/etc/work.sh 120 barrier=1 ironstar >&2")
              bad = cuts("ack", 120, 100, entry("copied"))
              assert not bad, bad

          with subtest("and the test notices when nothing waits for the disk"):
              machine.succeed("/etc/work.sh 40 barrier=0 ironstar >&2")
              notices(cuts("ack", 40, 20), 20, of_the_log)

          with subtest("and when ironstar answers before the disk has it"):
              machine.succeed("/etc/work.sh 40 barrier=1 ${hasty.workspaceMembers.ironstar.build}/bin/ironstar >&2")
              notices(cuts("ack", 40, 20), 20, of_the_log)

          with subtest("every version that the log names has its rows after the power went"):
              machine.succeed("/etc/publish.sh 40 ${config.ironstar.examples}/${publisher} >&2")
              bad = cuts("version", 40, 100)
              assert not bad, bad

          with subtest("and the test notices when the rows do not wait for the disk"):
              machine.succeed("/etc/publish.sh 40 ${hastyRows} >&2")
              notices(cuts("version", 40, 20), 20, "lost: ")

          with subtest("and when only the list of the tables does not"):
              machine.succeed("/etc/publish.sh 40 ${hastyList} >&2")
              notices(cuts("version", 40, 20), 20, "lost: ")
        '';
      };
    };
}
