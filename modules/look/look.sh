# Starts ironstar without signing in, with data of its own in the reader's home, so that looking
# at it leaves nothing in a checkout.
port=${IRONSTAR_PORT:-3000}
page=http://127.0.0.1:$port/dashboard
state=${XDG_STATE_HOME:-$HOME/.local/state}/ironstar/look

case ${IRONSTAR_HOST:-127.0.0.1} in
  127.0.0.1 | localhost | ::1) ;;
  *)
    echo "IRONSTAR_HOST is $IRONSTAR_HOST. This starts ironstar without signing in, so it answers only on this machine." >&2
    echo "Unset IRONSTAR_HOST, or start 'ironstar' itself with the settings for signing in." >&2
    exit 1
    ;;
esac
if curl --silent --output /dev/null --max-time 2 "http://127.0.0.1:$port/"; then
  echo "Something answers at port $port already. If it is ironstar, open $page." >&2
  echo "To start another one beside it, choose another port: IRONSTAR_PORT=3001 just look" >&2
  exit 1
fi

if set=$(env | grep '^IRONSTAR_' | cut -d= -f1); then
  echo "These settings of your shell count here too:" $set
fi
export IRONSTAR_HOST=127.0.0.1
export RUST_LOG=${RUST_LOG:-error}
if [ -n "${IRONSTAR_DATABASE:-}" ]; then
  echo "DATA: $IRONSTAR_DATABASE, which your shell names in IRONSTAR_DATABASE, and not the data of its own."
else
  export IRONSTAR_DATABASE=$state/ironstar.db
  echo "Data: $state"
fi
echo "Starting ..."

ironstar=$$
(
  while kill -0 "$ironstar" 2>/dev/null; do
    if curl --silent --fail --output /dev/null --max-time 2 "http://127.0.0.1:$port/health/ready"; then
      echo "Open $page in a browser. Ctrl-C stops ironstar."
      break
    fi
    sleep 0.3
  done
) &
exec ironstar --local
