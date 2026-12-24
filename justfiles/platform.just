set working-directory := '..'

import 'common.just'

[default]
[private]
list:
    @just --list platform

# One control socket for each checkout, so that `down` reaches this checkout's
# platform and no other. In /tmp, because a socket's path must be short.
export PC_SOCKET_PATH := "/tmp/ironstar-" + sha256(justfile_directory()) + ".sock"

[doc('Start everything and show the logs')]
up:
    exec nix run .#dev-platform -- up -t=false

[doc('Start everything in the terminal interface of process-compose')]
tui:
    exec nix run .#dev-platform

[doc("Stop this checkout's platform with everything it started")]
down:
    nix run .#dev-platform -- down

[doc('Show what holds the ports of ironstar (3000), Prometheus (9090) and Grafana (3001); it stops nothing, since a process may belong to somebody else')]
ports:
    -@lsof -nP -iTCP:3000 -iTCP:9090 -iTCP:3001 -sTCP:LISTEN

[doc('Delete the event store, the measurements and the test results of this checkout')]
reset:
    rm -rf data test-results playwright-report
    mkdir -p data
