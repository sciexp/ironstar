"""Says where docs/decisions.md and Cargo.toml disagree.

It compares lists with lists; whether a crate uses what it lists is for
cargo-machete, which decisions.nix runs after it. Not read: packages for one
target only, and packages taken under another name.

Usage: decisions.py <record> <workspace Cargo.toml> <Cargo.toml of a crate>...
"""

import re
import sys
import tomllib

TABLES = {"What is used": 1, "What is not used": 0}


def named(record, title):
    section = record.split(f"\n## {title}\n", 1)[1].split("\n## ", 1)[0]
    rows = [line.split("|")[1:-1] for line in section.splitlines() if line[:1] == "|"]
    return [name for row in rows[2:] for name in re.findall(r"`([^`]+)`", row[TABLES[title]])]


def disagreements(record, workspace, crates):
    used, unused = named(record, "What is used"), named(record, "What is not used")
    declared = {
        name
        for name, value in workspace["workspace"]["dependencies"].items()
        if not (isinstance(value, dict) and "path" in value)
    }
    taken = set()
    for crate in crates:
        name = crate["package"]["name"]
        for table in ("dependencies", "dev-dependencies", "build-dependencies"):
            for package, value in crate.get(table, {}).items():
                taken.add(package)
                if not (isinstance(value, dict) and value.get("workspace")):
                    yield f"{name}: {package} is not taken from the workspace"
    for name in sorted(declared - set(used)):
        yield f"{name} is in Cargo.toml and has no line in the record"
    for name in sorted(set(used) - declared):
        yield f"{name} is in the record and not in Cargo.toml"
    for name in sorted(declared - taken):
        yield f"{name} is in the workspace and no crate takes it"
    for name in sorted(set(unused) & (declared | taken)):
        yield f"{name} is recorded as not used and is in Cargo.toml"
    for name in sorted({n for n in used if used.count(n) > 1}):
        yield f"{name} stands in the record twice"


def main():
    record_path, workspace_path, *crate_paths = sys.argv[1:]
    planted = list(
        disagreements(
            "\n## What is used\n\n|||\n|-|-|\n|a|`kept`, `gone`|\n\n## What is not used\n\n||\n|-|\n|`back`|\n",
            {"workspace": {"dependencies": {"kept": "1", "new": "1", "back": "1", "own": {"path": "x"}}}},
            [{"package": {"name": "c"}, "dependencies": {"kept": {"workspace": True}, "back": "1"}}],
        )
    )
    if len(planted) != 6:
        sys.exit(f"decisions.py does not find what is planted: {planted}")
    with open(record_path) as file:
        record = file.read()
    tomls = []
    for path in [workspace_path, *crate_paths]:
        with open(path, "rb") as file:
            tomls.append(tomllib.load(file))
    found = list(disagreements(record, tomls[0], tomls[1:]))
    print("\n".join(found))
    sys.exit(1 if found else 0)


if __name__ == "__main__":
    main()
