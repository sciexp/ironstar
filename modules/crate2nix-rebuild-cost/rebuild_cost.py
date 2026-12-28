"""Show what a change costs in a Rust workspace that crate2nix builds.

  crate2nix-rebuild-cost again [--dry-run]
      delete the builds of our own crates and of all that is made from them,
      build them again, time it
  crate2nix-rebuild-cost changed
      build the checks as the files are now, and say what was built and what
      was there already

Both build the flake's checks for this system. Run it in the directory of
Cargo.toml and flake.nix. What follows `--` is given to nix when it reads the
flake, such as `-- --override-input name path:../name`.
"""

import json
import os
import re
import shutil
import subprocess
import sys
import time
import tomllib
from collections import Counter
from pathlib import Path

KINDS = {
    "": "the crate",
    "-clippy": "its lints",
    "-test": "its test programs",
    "-test-clippy": "the lints of its tests",
    "-tests": "the run of its tests",
}
# Another evaluator may answer to `nix` and not write what it evaluates to the
# store, which everything here reads.
NIX = shutil.which("nix-stock") or "nix"


def run(*command, stdin=None):
    done = subprocess.run(command, input=stdin, text=True, stdout=subprocess.PIPE)
    if done.returncode:
        sys.exit(f"failed: {' '.join(command[:4])}")
    return done.stdout


# What Cargo.toml says


def members(root):
    """Our crates: name -> (directory, names it uses, names only its tests use)."""
    found = {}
    for pattern in tomllib.loads((root / "Cargo.toml").read_text())["workspace"]["members"]:
        for directory in sorted(root.glob(pattern)):
            manifest = tomllib.loads((directory / "Cargo.toml").read_text())
            tables = [manifest, *manifest.get("target", {}).values()]

            def names(*kinds):
                return {
                    given.get("package", name) if isinstance(given, dict) else name
                    for table in tables
                    for kind in kinds
                    for name, given in table.get(kind, {}).items()
                }

            found[manifest["package"]["name"]] = (
                directory.relative_to(root),
                names("dependencies", "build-dependencies"),
                names("dev-dependencies"),
            )
    return found


def reached(crates, changed):
    """The crates that a change in `changed` reaches: those, their users, and
    whoever has one of them in its tests."""
    hit = set(changed)
    while more := {name for name, (_, uses, _) in crates.items() if uses & hit} - hit:
        hit |= more
    return hit | {name for name, (_, _, tests) in crates.items() if tests & hit}


# What Nix would build


def crate_of(drv, crates):
    """(crate, kind) of a build of one of our crates, else None."""
    name = re.sub(r"^.*/[0-9a-z]{32}-|\.drv$", "", drv)
    if match := re.fullmatch(r"rust_(.+?)-\d+\.\d+\.\d+[^-]*(-.*)?", name):
        if match[1] in crates:
            return match[1], KINDS.get(match[2] or "", (match[2] or "").strip("-"))
    return None


def is_crate(drv):
    return re.match(r"^.*/[0-9a-z]{32}-rust_", drv) is not None


def derivations(shown, store):
    """drv -> (outputs by name, inputs: drv -> names of outputs)."""
    full = lambda path: path if path.startswith("/") else f"{store}/{path}"
    graph = {}
    for drv, given in shown.get("derivations", shown).items():
        inputs = given["inputs"]["drvs"] if "inputs" in given else given["inputDrvs"]
        graph[full(drv)] = (
            {name: full(out["path"]) for name, out in given["outputs"].items() if out.get("path")},
            {full(name): (i["outputs"] if isinstance(i, dict) else i) for name, i in inputs.items()},
        )
    return graph


def made_from(graph, own):
    """Every derivation that is in `own` or needs one that is."""
    known = {}

    def needs(drv):
        if drv not in known:
            known[drv] = drv in own or any([needs(i) for i in graph.get(drv, ({}, {}))[1]])
        return known[drv]

    sys.setrecursionlimit(10_000)
    return {drv for drv in graph if needs(drv)}


def look(crates, options):
    began = time.monotonic()
    system = run(NIX, "eval", "--raw", "--impure", "--expr", "builtins.currentSystem")
    checks = json.loads(
        run(NIX, "eval", "--json", f".#checks.{system}", *options, "--apply", "builtins.mapAttrs (_: c: c.drvPath)")
    )
    store = os.path.dirname(next(iter(checks.values())))
    shown = run(NIX, "derivation", "show", "--recursive", "--stdin", stdin="\n".join(checks.values()))
    print(f"looked at {len(checks)} checks in {time.monotonic() - began:.0f} s")
    return checks, derivations(json.loads(shown), store)


# Building


class Watch:
    """Reads nix's log and keeps what was built, and for how long."""

    def __init__(self, crates):
        self.crates, self.open, self.built, self.errors = crates, {}, {}, []

    def line(self, text, now):
        if not text.startswith("@nix "):
            return
        event = json.loads(text[5:])
        if event["action"] == "start" and event.get("type") == 105:
            self.open[event["id"]] = (event["fields"][0], now)
        elif event["action"] == "stop" and event["id"] in self.open:
            drv, began = self.open.pop(event["id"])
            self.built[drv] = now - began
            print(f"  {now - began:6.1f} s  {self.called(drv)}", flush=True)
        elif event["action"] == "msg" and event.get("level") == 0:
            self.errors.append(event["msg"])

    def called(self, drv):
        if ours := crate_of(drv, self.crates):
            return f"{ours[0]}: {ours[1]}"
        return re.sub(r"^.*/[0-9a-z]{32}-|\.drv$", "", drv)


def build(wanted, crates, *options):
    watch, began = Watch(crates), time.monotonic()
    command = [NIX, "build", "--no-link", "--keep-going", "-v", "--log-format", "internal-json", *options, "--stdin"]
    with subprocess.Popen(command, stdin=subprocess.PIPE, stderr=subprocess.PIPE, text=True, errors="replace") as nix:
        nix.stdin.write("\n".join(wanted))
        nix.stdin.close()
        for text in nix.stderr:
            watch.line(text, time.monotonic())
    for error in dict.fromkeys(watch.errors):
        print(error, file=sys.stderr)
    return watch.built, time.monotonic() - began, nix.returncode


def report(built, crates, graph):
    ours = {drv: crate_of(drv, crates) for drv in built}
    own = Counter(crate for crate, _ in filter(None, ours.values()))
    foreign = [drv for drv in built if is_crate(drv) and not ours[drv]]
    of_foreign = sum(1 for drv in graph if is_crate(drv) and not crate_of(drv, crates))
    of_own = sum(1 for drv in graph if crate_of(drv, crates))
    print(f"\ndependencies built: {len(foreign)} of {of_foreign}")
    print(f"builds of our crates: {sum(own.values())} of {of_own}, for {len(own)} of {len(crates)} crates")
    print(f"other builds: {len(built) - len(foreign) - sum(own.values())}")
    return set(own), len(foreign), sum(own.values()) == of_own


def verdict(edited, stray, may, got, foreign):
    """What a build that succeeded shows about an edit."""
    show = lambda names: ", ".join(sorted(names))
    if stray:
        return f"no conclusion: files outside the crates are edited too: {', '.join(stray)}"
    if not edited:
        return "no conclusion: no crate is edited"
    wrong = []
    if foreign:
        wrong.append(f"{foreign} dependencies were built")
    if got - may:
        wrong.append(f"crates were built that do not use the edited ones: {show(got - may)}")
    if wrong:
        return f"NOT AS IT SHOULD BE, unless this is the first build here: {'; '.join(wrong)}"
    if not got:
        return "no crate was built: this edit was built before, or no build reads it"
    if may - got:
        return f"no dependency, and no other crate; there already, from an earlier build: {show(may - got)}"
    return "no dependency, and of our crates exactly the edited ones and their users"


# The two commands


def ask(question, paths):
    """The lines nix-store answers, asked in parts: a command line has a limit."""
    paths = sorted(paths)
    parts = [paths[i : i + 500] for i in range(0, len(paths), 500)]
    return {line for part in parts for line in run("nix-store", *question, *part).splitlines()}


def valid(paths):
    return set(paths) - ask(["--check-validity", "--print-invalid"], paths)


def delete(paths, links):
    """Deletes them, and puts back each link whose result is still there."""
    targets = {link: os.readlink(link) for link in links}
    try:
        for link in links:
            link.unlink()
        if paths:
            # Its list of paths matters only when something goes wrong.
            command = [NIX, "store", "delete", "--stdin"]
            done = subprocess.run(command, input="\n".join(sorted(paths)), text=True, capture_output=True)
            if done.returncode:
                sys.exit(done.stderr)
    finally:
        left = valid(paths)
        for link, target in targets.items():
            if target in left:
                link.symlink_to(target)
    if left:
        sys.exit(f"{len(left)} results are still there: nothing is built or timed")


def again(crates, options, dry):
    checks, graph = look(crates, options)
    own = {drv for drv in graph if crate_of(drv, crates)}
    if {crate_of(drv, crates)[0] for drv in own} != set(crates):
        sys.exit("some crate of Cargo.toml has no build among the checks: nothing deleted")
    ours = made_from(graph, own)
    outputs = {path for drv in ours for path in graph[drv][0].values()}
    there = valid(outputs)
    # A build of an earlier state can hold on to one of these.
    gone = ask(["--query", "--referrers-closure"], there)

    # The evaluator iets keeps what it built by a link here, for whoever ran it.
    cache = Path(os.environ.get("XDG_CACHE_HOME") or Path.home() / ".cache") / "iets/roots"
    links = sorted(link for link in cache.iterdir() if link.is_symlink() and os.readlink(link) in gone) if cache.is_dir() else []
    ignored = {str(link) for link in links} | {str(cache.resolve() / link.name) for link in links}
    held = sorted(line for line in ask(["--query", "--roots"], gone) if line.rsplit(" -> ", 1)[0] not in ignored)

    print(f"to delete: {len(there)} results of our {len(crates)} crates and of what is made from them,")
    print(f"           {len(gone - there)} results of earlier states that need one of those,")
    print(f"           {len(links)} links in {cache} that keep some of them:")
    for link in links:
        print(f"             {link.name} -> {os.readlink(link)}")
    print(f"to keep:   every dependency, {sum(1 for drv in graph if is_crate(drv) and drv not in own)} crates among them")
    if held:
        print("in use, so nothing can be deleted:", *held, sep="\n  ")
        return 0 if dry else 1
    if dry:
        return 0

    # Whatever they need has to be there, so that the time is theirs alone.
    needed = {}
    for drv in ours:
        for source, names in graph[drv][1].items():
            if source not in ours:
                needed.setdefault(source, set()).update(names)
    paths = {graph[drv][0][name]: f"{drv}^{name}" for drv, names in needed.items() for name in names if name in graph[drv][0]}
    if missing := [paths[path] for path in set(paths) - valid(paths)]:
        print(f"\nfirst, {len(missing)} dependencies that are not there:")
        if build(missing, crates)[2]:
            return 1
    delete(gone, links)
    print("\ndeleted; now building, and fetching nothing:")
    wanted = [f"{drv}^*" for drv in checks.values() if drv in ours]
    built, seconds, status = build(wanted, crates, "--option", "substitute", "false")
    _, foreign, whole = report(built, crates, graph)
    if status or foreign or not whole:
        print("NO TIME: a build failed, or not exactly our own crates were built")
        return status or 1
    print(f"all of our own crates, and no dependency, in {seconds:.0f} s")
    return 0


def changed(crates, options):
    files = run("git", "status", "--porcelain", "--untracked-files=no", "--no-renames", "--", ".").splitlines()
    prefix = run("git", "rev-parse", "--show-prefix").strip()
    files = [line[3:].removeprefix(prefix) for line in files]
    home = {f: name for f in files for name, (where, _, _) in crates.items() if f.startswith(f"{where}/")}
    edited, stray = set(home.values()), [f for f in files if f not in home]
    may = reached(crates, edited)
    print("edited, and not committed:", ", ".join(files) or "nothing")
    checks, graph = look(crates, options)
    print("building:")
    built, seconds, status = build([f"{drv}^*" for drv in checks.values()], crates)
    got, foreign, _ = report(built, crates, graph)
    if status:
        print("the build FAILED, so it shows nothing about the edit")
        return status
    show = lambda names: ", ".join(sorted(names)) or "none"
    print(f"\nedited crates:                      {show(edited)}")
    print(f"they and their users in Cargo.toml: {show(may)}")
    print(f"crates that were built:             {show(got)}")
    print(verdict(edited, stray, may, got, foreign))
    print(f"took {seconds:.0f} s")
    return 0


def main(arguments):
    root = Path.cwd()
    if not (root / "Cargo.toml").exists() or not (root / "flake.nix").exists():
        sys.exit("run this in the directory of Cargo.toml and flake.nix")
    options = []
    if "--" in arguments:
        at = arguments.index("--")
        arguments, options = arguments[:at], arguments[at + 1 :]
    match arguments:
        case ["again"]:
            return again(members(root), options, dry=False)
        case ["again", "--dry-run"]:
            return again(members(root), options, dry=True)
        case ["changed"]:
            return changed(members(root), options)
    sys.exit(__doc__)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
