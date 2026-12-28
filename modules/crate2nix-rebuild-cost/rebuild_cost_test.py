import contextlib
import io
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import rebuild_cost

HASH = "0" * 32


def drv(name):
    return f"/nix/store/{HASH}-{name}.drv"


class Workspace(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        (self.root / "Cargo.toml").write_text('[workspace]\nmembers = ["crates/*"]\n')
        for name, rest in {
            "low": "",
            "middle": "[dependencies]\nlow.workspace = true\nserde = '1'",
            "top": "[dependencies]\nm = { package = 'middle', path = '../middle' }",
            "tested": "[dev-dependencies]\nlow.workspace = true",
            "beyond": "[target.'cfg(unix)'.dependencies]\ntested.workspace = true",
        }.items():
            (self.root / "crates" / name).mkdir(parents=True)
            (self.root / "crates" / name / "Cargo.toml").write_text(f'[package]\nname = "{name}"\n{rest}\n')
        self.crates = rebuild_cost.members(self.root)

    def test_a_change_reaches_users_near_and_far(self):
        # `tested` has low in its tests only, so its own user is not reached.
        self.assertEqual(rebuild_cost.reached(self.crates, {"low"}), {"low", "middle", "top", "tested"})

    def test_a_change_at_the_top_reaches_nobody_else(self):
        self.assertEqual(rebuild_cost.reached(self.crates, {"top"}), {"top"})

    def test_a_dependency_of_one_system_counts(self):
        self.assertEqual(rebuild_cost.reached(self.crates, {"tested"}), {"tested", "beyond"})

    def test_a_build_is_told_by_its_whole_name(self):
        self.assertEqual(rebuild_cost.crate_of(drv("rust_low-0.1.0"), self.crates), ("low", "the crate"))
        self.assertEqual(rebuild_cost.crate_of(drv("rust_low-0.1.0-test-clippy"), self.crates), ("low", "the lints of its tests"))
        self.assertIsNone(rebuild_cost.crate_of(drv("rust_low-level-0.1.0"), self.crates))
        self.assertIsNone(rebuild_cost.crate_of(drv("low-0.1.0"), self.crates))


class Graph(unittest.TestCase):
    def test_both_forms_that_nix_writes(self):
        old = {drv("b"): {"outputs": {"out": {"path": "/nix/store/b"}}, "inputDrvs": {drv("a"): ["lib"]}}}
        short = {
            "derivations": {
                f"{HASH}-b.drv": {
                    "outputs": {"out": {"path": "b"}},
                    "inputs": {"drvs": {f"{HASH}-a.drv": {"outputs": ["lib"], "dynamicOutputs": {}}}},
                }
            }
        }
        expected = {drv("b"): ({"out": "/nix/store/b"}, {drv("a"): ["lib"]})}
        self.assertEqual(rebuild_cost.derivations(old, "/nix/store"), expected)
        self.assertEqual(rebuild_cost.derivations(short, "/nix/store"), expected)

    def test_what_is_made_from_ours(self):
        graph = {"own": ({}, {"other": []}), "check": ({}, {"other": [], "own": []}), "other": ({}, {}), "far": ({}, {"check": []})}
        self.assertEqual(rebuild_cost.made_from(graph, {"own"}), {"own", "check", "far"})


class Log(unittest.TestCase):
    def test_only_builds_are_counted(self):
        watch = rebuild_cost.Watch({"low": None})
        lines = [
            (1.0, f'@nix {{"action":"start","id":1,"type":105,"fields":["{drv("rust_low-0.1.0")}","",1,1]}}'),
            (1.5, '@nix {"action":"start","id":2,"type":100,"fields":["/nix/store/x","a","b"]}'),
            (2.0, '@nix {"action":"stop","id":2}'),
            (3.0, "a line that is not nix's"),
            (4.0, '@nix {"action":"stop","id":1}'),
        ]
        with contextlib.redirect_stdout(io.StringIO()):
            for now, line in lines:
                watch.line(line, now)
        self.assertEqual(watch.built, {drv("rust_low-0.1.0"): 3.0})


class Verdict(unittest.TestCase):
    def says(self, words, *, stray=(), got, foreign=0):
        self.assertIn(words, rebuild_cost.verdict({"low"}, list(stray), {"low", "top"}, set(got), foreign))

    def test_each_outcome_has_its_own_words(self):
        self.says("exactly the edited ones and their users", got=["low", "top"])
        self.says("there already, from an earlier build: top", got=["low"])
        self.says("was built before", got=[])

    def test_a_dependency_or_another_crate_is_never_passed_over(self):
        self.says("40 dependencies were built", got=["low", "top"], foreign=40)
        self.says("do not use the edited ones: other", got=["low", "top", "other"])

    def test_no_conclusion_with_other_files_edited(self):
        self.says("no conclusion", stray=["Cargo.lock"], got=["low", "top"])


class Deleting(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.links = [Path(folder.name) / name for name in ("a", "b")]
        for link in self.links:
            link.symlink_to(f"/nix/store/{link.name}")

    def nix(self, status):
        return mock.Mock(run=mock.Mock(return_value=mock.Mock(returncode=status, stderr="refused")))

    def test_a_link_comes_back_when_its_result_is_still_there(self):
        with mock.patch.multiple(rebuild_cost, subprocess=self.nix(1), valid=lambda _: {"/nix/store/b"}):
            with self.assertRaises(SystemExit):
                rebuild_cost.delete({"/nix/store/a", "/nix/store/b"}, self.links)
        self.assertEqual([link.is_symlink() for link in self.links], [False, True])

    def test_nothing_goes_on_when_something_is_left(self):
        with mock.patch.multiple(rebuild_cost, subprocess=self.nix(0), valid=lambda _: {"/nix/store/b"}):
            with self.assertRaises(SystemExit):
                rebuild_cost.delete({"/nix/store/b"}, [])


if __name__ == "__main__":
    unittest.main()
