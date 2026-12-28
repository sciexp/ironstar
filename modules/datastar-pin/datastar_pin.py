"""Keep the copies of Datastar's browser file at one release.

  datastar-pin fetch [<version>]   write the copies; with a version, or
                                   `latest`, move the pin to that release first
  datastar-pin check [<crate>]     compare the copies and the pages with the pin,
                                   and the pin with the source of the Rust crate

`datastar.json`, in the directory where this runs, holds the pin and says where
the copies, the license and the pages are. A copy is the built file of the
release without its last line, which names a source map that is not served.
"""

import base64
import hashlib
import json
import re
import sys
import urllib.request
from pathlib import Path

PIN = Path("datastar.json")
SOURCE_MAP = b"\n//# sourceMappingURL=datastar.js.map"
FILE = "https://raw.githubusercontent.com/starfederation/datastar/v{}/bundles/datastar.js"
LATEST = "https://github.com/starfederation/datastar/releases/latest"
REQUEST = re.compile(r"@(?:get|post|put|patch|delete|query)\(")


def digest(data):
    return "sha256-" + base64.b64encode(hashlib.sha256(data).digest()).decode()


def option_names(text, start):
    """The names at the first level of the object whose brace is at `start`."""
    names, depth, quote, i = set(), 0, None, start
    while i < len(text):
        char = text[i]
        if quote:
            if char == "\\":
                i += 1
            elif char == quote:
                quote = None
        elif char in "'`\"":
            quote = char
        elif char == "/" and text[i - 1] == "=":
            i = text.index("/", i + 1)
        elif char in "{([":
            depth += 1
        elif char in "})]":
            depth -= 1
            if depth == 0:
                return names
        if depth == 1 and not quote and char in "{,":
            name = re.match(r"\s*['\"]?(\w+)['\"]?\s*[:,}=]", text[i + 1 :])
            if name:
                names.add(name[1])
        i += 1
    raise ValueError("an object without its end")


def known_options(bundle):
    """The names the file takes from the options of a request."""
    at, depth = bundle.index("requestCancellation:"), 0
    while depth >= 0:
        at -= 1
        depth += {"}": 1, "{": -1}.get(bundle[at], 0)
    return option_names(bundle, at)


def used_options(page):
    """The line and the options of each request a page writes."""
    for call in REQUEST.finditer(page):
        quote, depth, i = None, 1, call.end()
        while i < len(page) and depth:
            char = page[i]
            if quote:
                quote = None if char == quote else quote
            elif char in "'`":
                quote = char
            elif char == "{":
                # Rust's format strings write a brace twice.
                doubled = page[i + 1] == "{"
                rest = page[i:]
                if doubled:
                    rest = rest.replace("{{", "{").replace("}}", "}")
                yield page.count("\n", 0, i) + 1, option_names(rest, 0)
                break
            depth += {"(": 1, ")": -1}.get(char, 0)
            i += 1


def fetch(pin, version):
    if version == "latest":
        with urllib.request.urlopen(LATEST) as answer:
            version = answer.url.rsplit("/v", 1)[1]
    moved = version is not None and version != pin["version"]
    if moved:
        pin["version"] = version
    with urllib.request.urlopen(FILE.format(pin["version"])) as answer:
        data = answer.read()
    if moved:
        pin["hash"] = digest(data)
    elif digest(data) != pin["hash"]:
        sys.exit(f"{pin['version']} has the hash {digest(data)}, not the pinned one")
    if not data.rstrip(b"\n").endswith(SOURCE_MAP):
        sys.exit(f"{pin['version']} does not end with the line of its source map")
    copy = data.rstrip(b"\n").removesuffix(SOURCE_MAP) + b"\n"
    for path in pin["copies"]:
        Path(path).write_bytes(copy)
    PIN.write_text(json.dumps(pin, indent=2) + "\n")
    print(f"Datastar {pin['version']}: {', '.join(pin['copies'])}")


def check(pin, crate):
    faults = []
    for path in pin["copies"]:
        copy = Path(path).read_bytes()
        whole = copy.removesuffix(b"\n") + SOURCE_MAP
        if pin["hash"] not in (digest(whole), digest(whole + b"\n")):
            faults.append(f"{path} is not the file of {pin['version']}; `datastar-pin fetch` writes it")
    if "Copyright © Star Federation" not in Path(pin["license"]).read_text():
        faults.append(f"{pin['license']} does not hold Datastar's license")
    if crate:
        named = re.search(r"Datastar\s+(\d+)\.(\d+)\.(\d+)", (Path(crate) / "src/lib.rs").read_text())
        if not named:
            faults.append("the crate's src/lib.rs names no release of Datastar any more")
        else:
            asked = tuple(map(int, named.groups()))
            have = tuple(map(int, pin["version"].split(".")))
            if have[:2] != asked[:2] or have < asked:
                faults.append(f"the crate is made for {'.'.join(named.groups())}, the page loads {pin['version']}")
    known = known_options(Path(pin["copies"][0]).read_text())
    pages = sorted({page for glob in pin["pages"] for page in Path().glob(glob)})
    calls = 0
    for page in pages:
        for line, names in used_options(page.read_text()):
            calls += 1
            for name in sorted(names - known):
                faults.append(f"{page}:{line}: {pin['version']} knows no option `{name}`")
    if not calls:
        faults.append(f"no request with options in {', '.join(pin['pages'])}; is `pages` still right?")
    if faults:
        sys.exit("\n".join(faults))
    print(f"Datastar {pin['version']}: {len(pin['copies'])} copies, {calls} requests with options")


if __name__ == "__main__":
    match sys.argv[1:]:
        case ["fetch"]:
            fetch(json.loads(PIN.read_text()), None)
        case ["fetch", version]:
            fetch(json.loads(PIN.read_text()), version.removeprefix("v"))
        case ["check", *crate] if len(crate) < 2:
            check(json.loads(PIN.read_text()), *(crate or [None]))
        case _:
            sys.exit(__doc__)
