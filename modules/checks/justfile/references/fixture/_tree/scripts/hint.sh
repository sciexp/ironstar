echo "   just indented-in-a-string"
echo "Next. Run: just after-run"
echo "Next. Run just after-run-too"
  @just quiet-line
nix develop --command just after-command
test -e x || just after-or
if true; then just after-then; fi
exec just after-exec
just docs::missing
just docs::build
