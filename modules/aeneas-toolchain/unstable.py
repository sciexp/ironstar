"""Names what the Rust files and settings of a tree switch on that only a nightly has.

One sorted line each, `<file>: <name>`:

  *.rs                          what `#![feature(...)]` names, by itself or
                                inside `#![cfg_attr(...)]`
  Cargo.toml                    what `cargo-features` lists
  .cargo/config.toml            what `[unstable]` sets, build-std for instance
  Cargo.toml, .cargo/config.toml  each flag `-Z`, in rustflags or elsewhere
  rustfmt.toml, .rustfmt.toml   options that a stable rustfmt does not take
  all but the last              RUSTC_BOOTSTRAP, which lets a stable compiler
                                take unstable features

Comments are passed over, and in Rust texts between quotes, save for RUSTC_BOOTSTRAP.
"""

import pathlib
import re
import sys
import tomllib

QUOTED = r'\br(?P<hashes>#*)".*?"(?P=hashes)|"(?:\\.|[^"\\])*"|' + r"'(?:\\.|[^'\\])'"
PASSED_OVER = re.compile(rf"(?P<comment>//[^\n]*|/\*.*?\*/)|{QUOTED}", re.DOTALL)
ATTRIBUTE = re.compile(r"#\s*!\s*\[([^\]]*)\]")
FEATURES = re.compile(r"\bfeature\s*\(([^)]*)\)")
BOOTSTRAP = "RUSTC_BOOTSTRAP"

# What `rustfmt --help=config` lists. An option that becomes stable later is
# refused until it is added here.
STABLE_FORMAT = set(
    """
    array_width attr_fn_like_width chain_width disable_all_formatting edition
    fn_call_width fn_params_layout force_explicit_abi hard_tabs hex_literal_case
    match_arm_leading_pipes match_block_trailing_comma max_width merge_derives
    newline_style print_misformatted_file_names remove_nested_parens
    reorder_imports reorder_modules short_array_element_width_threshold
    single_line_if_else_max_width single_line_let_else_max_width
    struct_lit_width struct_variant_width style_edition tab_spaces
    use_field_init_shorthand use_small_heuristics use_try_shorthand
    """.split()
)


def of_source(text):
    without_comments = PASSED_OVER.sub(lambda m: " " if m["comment"] else m[0], text)
    if BOOTSTRAP in without_comments:
        yield BOOTSTRAP
    for attribute in ATTRIBUTE.findall(PASSED_OVER.sub(" ", text)):
        for names in FEATURES.findall(attribute):
            yield from (name.strip() for name in names.split(",") if name.strip())


def words(value):
    """The keys and the words of all texts, in their order."""
    if isinstance(value, dict):
        for key, inner in value.items():
            yield key
            yield from words(inner)
    elif isinstance(value, list):
        for inner in value:
            yield from words(inner)
    elif isinstance(value, str):
        yield from value.split()


def of_settings(settings):
    before = ""
    for word in words(settings):
        if BOOTSTRAP in word:
            yield BOOTSTRAP
        flag = word if before == "-Z" else word.removeprefix("-Z") if word.startswith("-Z") else ""
        if flag:
            yield flag.split("=")[0]
        before = word


def of_file(path):
    if path.suffix == ".rs":
        yield from of_source(path.read_text())
    elif path.name == "Cargo.toml":
        manifest = tomllib.loads(path.read_text())
        yield from manifest.get("cargo-features", [])
        yield from of_settings(manifest)
    elif path.parent.name == ".cargo" and path.name in ("config.toml", "config"):
        settings = tomllib.loads(path.read_text())
        yield from settings.get("unstable", {})
        yield from of_settings(settings)
    elif path.name in ("rustfmt.toml", ".rustfmt.toml"):
        yield from tomllib.loads(path.read_text()).keys() - STABLE_FORMAT


tree = pathlib.Path(sys.argv[1])
files = (path for path in tree.rglob("*") if path.is_file())
found = {f"{path.relative_to(tree)}: {name}" for path in files for name in of_file(path)}
for line in sorted(found):
    print(line)
