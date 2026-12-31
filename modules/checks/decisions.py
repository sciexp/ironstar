"""Says where docs/decisions.md, docs/reference/dependencies.md and Cargo.toml disagree.

It compares lists with lists; whether a crate uses what it lists is for
cargo-machete, which decisions.nix runs after it. Not read: packages for one
target only, and packages taken under another name.

Usage: decisions.py <record> <credits> <workspace Cargo.toml> <Cargo.toml of a crate>...
"""

import re
import sys
import tomllib

TABLES = {"What is used": 1, "What is not used": 0}

# Crates that a Rust program of this kind is expected to have. They get no credit
# in docs/reference/dependencies.md; every other one does.
STANDARD = {
    "async-trait",
    "axum",
    "axum-extra",
    "base64",
    "chrono",
    "cookie",
    "futures",
    "http",
    "mime_guess",
    "rand",
    "reqwest",
    "semver",
    "serde",
    "serde_json",
    "sha2",
    "thiserror",
    "tokio",
    "tower",
    "tower-http",
    "tracing",
    "tracing-subscriber",
    "url",
    "uuid",
}


def named(record, title):
    section = record.split(f"\n## {title}\n", 1)[1].split("\n## ", 1)[0]
    rows = [line.split("|")[1:-1] for line in section.splitlines() if line[:1] == "|"]
    return [name for row in rows[2:] for name in re.findall(r"`([^`]+)`", row[TABLES[title]])]


def from_outside(dependencies):
    return {
        name for name, value in dependencies.items() if not (isinstance(value, dict) and "path" in value)
    }


def uncredited(credits, standard, workspace, crates):
    own = workspace["workspace"]["dependencies"]
    taken = from_outside(own)
    for crate in crates:
        for table in ("dependencies", "dev-dependencies", "build-dependencies"):
            taken |= {name for name in from_outside(crate.get(table, {})) if name not in own}
    credited = re.findall(r"^\| \[`([^`]+)`\]\(https://[^)]+\) \| [^|]+ \| [^|]+ \|$", credits, re.MULTILINE)
    for name in sorted(taken - set(credited) - standard):
        yield f"{name} is in a Cargo.toml, has no line in docs/reference/dependencies.md and is not in STANDARD"
    for name in sorted(set(credited) - taken):
        yield f"{name} is in docs/reference/dependencies.md and in no Cargo.toml"
    for name in sorted(standard - taken):
        yield f"{name} is in STANDARD and in no Cargo.toml"
    for name in sorted(set(credited) & standard):
        yield f"{name} is in docs/reference/dependencies.md and in STANDARD"


def disagreements(record, workspace, crates):
    used, unused = named(record, "What is used"), named(record, "What is not used")
    declared = from_outside(workspace["workspace"]["dependencies"])
    taken = set()
    for crate in crates:
        name = crate["package"]["name"]
        for table in ("dependencies", "dev-dependencies", "build-dependencies"):
            for package, value in crate.get(table, {}).items():
                taken.add(package)
                if not (isinstance(value, dict) and value.get("workspace")):
                    yield f"{name}: {package} is not taken from the workspace"
    for name in sorted(declared - set(used)):
        yield f"{name} is in Cargo.toml and has no line in docs/decisions.md"
    for name in sorted(set(used) - declared):
        yield f"{name} is in docs/decisions.md and not in Cargo.toml"
    for name in sorted(declared - taken):
        yield f"{name} is in the workspace and no crate takes it"
    for name in sorted(set(unused) & (declared | taken)):
        yield f"{name} is recorded as not used and is in Cargo.toml"
    for name in sorted({n for n in used if used.count(n) > 1}):
        yield f"{name} stands in docs/decisions.md twice"


def main():
    record_path, credits_path, workspace_path, *crate_paths = sys.argv[1:]
    planted = list(
        disagreements(
            "\n## What is used\n\n|||\n|-|-|\n|a|`kept`, `gone`|\n\n## What is not used\n\n||\n|-|\n|`back`|\n",
            {"workspace": {"dependencies": {"kept": "1", "new": "1", "back": "1", "own": {"path": "x"}}}},
            [{"package": {"name": "c"}, "dependencies": {"kept": {"workspace": True}, "back": "1"}}],
        )
    )
    if len(planted) != 6:
        sys.exit(f"decisions.py self-test failed, it found in its test data: {planted}")
    planted = list(
        uncredited(
            "| [`gone`](https://a.example) | x | MIT |\n| [`both`](https://a.example) | x | MIT |\n",
            {"both", "left"},
            {"workspace": {"dependencies": {"new": "1", "both": "1", "own": {"path": "x"}}}},
            [{"dev-dependencies": {"alone": "1", "own": {"workspace": True}}}],
        )
    )
    if len(planted) != 5:
        sys.exit(f"decisions.py self-test failed, it found in its test credits: {planted}")
    with open(record_path) as file:
        record = file.read()
    with open(credits_path) as file:
        credits = file.read()
    tomls = []
    for path in [workspace_path, *crate_paths]:
        with open(path, "rb") as file:
            tomls.append(tomllib.load(file))
    found = list(disagreements(record, tomls[0], tomls[1:]))
    found += uncredited(credits, STANDARD, tomls[0], tomls[1:])
    print("\n".join(found))
    sys.exit(1 if found else 0)


if __name__ == "__main__":
    main()
