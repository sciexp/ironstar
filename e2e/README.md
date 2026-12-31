# Browser tests

The five files here drive a running ironstar through a real browser with [Playwright](https://playwright.dev).
They are the only tests of what the Rust tests cannot see: that the Datastar attributes in the HTML, the browser script and the server-sent event stream work together in a page.

## Running the tests

As a check, with nothing to prepare (put `aarch64-darwin` on a Mac with Apple silicon):

```sh
nix build -L .#checks.x86_64-linux.ironstar-e2e
```

The check (`../modules/web/e2e.nix`) starts the program that Nix built, with a new database in a temporary directory and a free port, and sets `CI`.
Before that, it admits the table `days` into that database with the example `first_table`, so the server has one dataset that may be used.
With `CI` set, only Chromium runs, with two workers, and a failed test is tried twice more; by Playwright's rule a test that passes on a later try does not fail the run.
The check keeps no report: its output is an empty file, and the log is all there is.

In the development shell:

```sh
(cd crates/ironstar/web && bun install --frozen-lockfile && bun run build)
export IRONSTAR_DATA_DIR=data/tables
cargo run --example first_table you@example.org
just bun install
just e2e test
just e2e test smoke.spec.ts --project chromium
just e2e test --project chromium -g "add todo via data-on-submit command"
just e2e test --project controls --no-deps
just e2e ui
```

The first line builds the web files, which Cargo does not do.
The next two admit the table `days` and name the folder of tables for the server that Playwright starts; without them the tests of the chart and of Start fail.
Arguments after `test` go to Playwright: a file, `--project`, and `-g` with the title of one test.
Without `CI` all files but `controls.spec.ts` run in Chromium, Firefox and WebKit, with no retries; `controls.spec.ts` always runs in Chromium alone, in the project `controls`, which is why `--project chromium` runs none of it.
Playwright starts the program with `just rust serve`, the debug build, and waits up to three minutes for `/health/ready`, which a first compilation can exceed; let that command compile once before.
If something already answers on port 3000, Playwright uses that and starts nothing, so the tests then write their to-do entries into whatever database that server has.

After a local run the HTML report is in `playwright-report/`, and screenshots and videos of failed tests are in `test-results/`; a trace is kept only for a retried test, so not locally.
Entries collect in `./data/ironstar.db` from run to run, while the check starts from an empty database.
When a test is red here and green in the check, or the reverse, run `just platform reset`, which deletes the database and both report folders, and try again.

The browsers come from the flake, not from a download, so the npm packages of Playwright must have the version of the flake input `playwright-web-flake`; `just bun playwright-check` says whether they do.

## Test coverage

| File | Covers |
|---|---|
| `smoke.spec.ts` | the three health endpoints; that `/todos` loads without an error in the console, and `/charts/days` loads; that `/dashboard` is reached from the start page and draws all its figures, and `/dashboard/pairs` and `/dashboard/disturbed` from there; that the feed of the to-do list accepts a connection |
| `arriving.spec.ts` | that an open `/dashboard` whose dataset is held back says so, and shows its figures without a click when the dataset is there; the test starts an ironstar of its own, whose folder of tables cannot be written at first |
| `datastar-hypermedia.spec.ts` | adding, completing and deleting an entry through the Datastar attributes; that the list changes through the event stream and the footer shows a count and "Clear completed", without comparing the number; several commands in quick succession |
| `sse-lifecycle.spec.ts` | the event stream of the to-do list: it opens and delivers, and after the connection is cut (through a TCP relay inside the test) the page asks again and shows the whole list; behind a proxy inside the test, that the pages `/todos` and `/runs` come back after many breaks, after 502 and 503 and after an orderly end, and stop asking after 401 |
| `controls.spec.ts` | the controls of the to-do page, each pressed and its effect looked at on the page and again after a reload; Add when the answer of the server is lost, where Datastar's repetition goes out under the same idempotency key and one entry is stored, and a second text sent before the first is answered, where both are stored; Start on `/runs` when the answer is lost, which asks for one run, and twice in a row with another number, which asks for two; the chart of the table `days` as the server gives it, and its one bar, clicked; the notices for a refusal, a server error, a lost sign-in and a lost connection; the contrast of the chart's text in the light and the dark scheme |

What they do not cover:

- The page `/data`, beyond a link from the start page leading to it, and of `/runs` everything but its stream and the request that is sent again. Datasets, the course of a run and analysis programs are tested in Rust only.
- Sign-in. The server runs with `--local`, without sign-in, so every request is the single local user.
- A chart of real data, beyond that the chart of `days` is drawn without an error. The other chart tests answer the chart's request themselves with `page.route`.
- The server's answers in the notice tests: status 401, 500 and the lost connection are produced by `page.route`, not by ironstar. The lost answer of Add and of Start is produced there too, after ironstar has stored the entry or the run.

## Adding a test

All tests of a run share one server and one database.
All files but `controls.spec.ts` run in parallel, test by test; `controls.spec.ts` runs its tests one after the other.
Give every entry a text of its own, as `uid()` and `unique()` in the files do, and look for that text, not for the total number of entries.

`controls.spec.ts` is a Playwright project of its own that starts when all others have finished, because "Clear completed" removes the completed entries of every test.
A test in another file must not press it.

Its first test collects the distinct labels of the links, buttons and inputs of the to-do page and compares them with a fixed list.
A control with a new label fails it until the label is added, and the file's rule is that the control is then pressed in a test too.

Nothing formats, lints or type-checks these files: the lists of Biome in `../modules/formatting.nix` do not name `e2e/`, and no check runs `tsc` over them.
