"""Lay out ironstar's README and docs/ as the source of an mdBook.

    pages.py <directory of ironstar> <directory to write>

The README becomes the front page. A link to a page of the book stays a link in
the book, a picture from elsewhere comes along, and any other file is linked
where it stands on GitHub.
"""

import posixpath
import re
import sys
from pathlib import Path

GITHUB = "https://github.com/sciexp/ironstar"
CONTENTS = "docs/SUMMARY.md"
PICTURES = (".png", ".svg")
LINK = re.compile(r'(\]\(|\bsrc="|\bsrcset=")([^)"\s]+)')
ELSEWHERE = re.compile(r"[a-z]+:|#")


def in_book(file: str) -> str:
    """Where a file of the repository stands in the book."""
    if file == "README.md":
        return "index.md"
    return file.removeprefix("docs/") if file.startswith("docs/") else f"files/{file}"


def write(path: Path, content: bytes) -> None:
    """A file that is as it should be is left alone, so that nothing is built again."""
    if not path.exists() or path.read_bytes() != content:
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(content)


def target_of(page: str, link: str) -> str:
    return posixpath.normpath(posixpath.join(posixpath.dirname(page), link))


def lay_out(root: Path, out: Path) -> None:
    contents = (root / CONTENTS).read_text()
    listed = [target_of(CONTENTS, link) for _, link in LINK.findall(contents)]
    there = {"README.md"} | {
        path.relative_to(root).as_posix() for path in (root / "docs").rglob("*.md")
    }
    there = {page for page in there if page != CONTENTS and not page.startswith("docs/notes/")}
    faults = [f"{page} is not in {CONTENTS}" for page in sorted(there - set(listed))]
    faults += [f"{CONTENTS} names {page}, which is not there" for page in listed if page not in there]
    if faults:
        sys.exit("\n".join(faults))

    def lead(page: str, link: str) -> str:
        if ELSEWHERE.match(link):
            return link
        path, mark, heading = link.partition("#")
        target = target_of(page, path)
        if target.endswith(PICTURES):
            write(out / in_book(target), (root / target).read_bytes())
        elif target not in there:
            kind = "tree" if path.endswith("/") else "blob"
            return f"{GITHUB}/{kind}/main/{target}{mark}{heading}"
        start = posixpath.dirname(in_book(page)) or "."
        return posixpath.relpath(in_book(target), start) + mark + heading

    for page in [CONTENTS, *listed]:
        lines = []
        fenced = False
        for line in (root / page).read_text().splitlines(keepends=True):
            if line.lstrip().startswith("```"):
                fenced = not fenced
            elif not fenced:
                line = LINK.sub(lambda found: found[1] + lead(page, found[2]), line)
            lines.append(line)
        write(out / in_book(page), "".join(lines).encode())


lay_out(Path(sys.argv[1]), Path(sys.argv[2]))
