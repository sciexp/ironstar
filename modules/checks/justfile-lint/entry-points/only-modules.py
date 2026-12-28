"""Says which lines of a project's root justfile are more than an entry page.

Allowed are comments, attributes, settings, variables, `import`, `mod`, and the
one private recipe that lists the modules.
"""

import re
import sys

LINE = re.compile(r"\s*$|#|\[|set |import |mod |[A-Za-z_][\w-]*\s*:=")
HELP = re.compile(r"(help|default|list):$")


def findings(text):
    in_help = False
    for number, line in enumerate(text.splitlines(), start=1):
        if HELP.match(line):
            in_help = True
        elif line[:1] in (" ", "\t"):
            if not in_help:
                yield number, line
        elif not LINE.match(line):
            in_help = False
            yield number, line
        elif line.strip():
            in_help = False


def main():
    # What it must find, before it is believed.
    planted = "import 'a'\nmod b 'b'\nhelp:\n    @just --list\nrun:\n    cargo run\n"
    if [number for number, _ in findings(planted)] != [5, 6]:
        sys.exit("only-modules.py does not find the planted recipe")
    with open(sys.argv[1]) as file:
        for number, line in findings(file.read()):
            print(f"justfile:{number}: a recipe belongs in a module: {line.strip()}")


if __name__ == "__main__":
    main()
