<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="crates/ironstar/web/mark/name.dark.svg">
  <img alt="ironstar" src="crates/ironstar/web/mark/name.light.svg" width="320">
</picture>

[Getting started](docs/guides/getting-started.md) • [Architecture](docs/concepts/architecture.md#specification-and-implementation) • [Decisions](docs/decisions.md) • [Status](docs/reference/status.md)

</div>

---

## Overview

ironstar provides a unified approach to type-safe, functional, hypermedia-based web applications and data engineering.[^northstar]

Data applications often fail between their parts, each of which may be correct by itself: a unit is lost at ingestion, the query written to fetch the data for a figure runs by accident against a different version of the data than it was written against, nobody can state the provenance of a result, a job dies halfway and its request is lost, or a job is run again and again although the hashes of everything it depends on are unchanged, wasting computation and storage [[1]](#references).
ironstar puts the parts under one formal model: a single set of domain types for the user's commands, the recorded events and the description of each stored dataset. The program and its stored data are checked against it by test vectors exported from the model and by validation at ingestion.

Today ironstar is a reference implementation, to run, to read and to fork.
Its example application is a data dashboard.
It is applied first to published time series of interacting species, the kind of system that Lotka-Volterra equations describe, and any other public dataset can pass through the same ingestion; datasets about two further kinds of phenomena are to be added, to exercise every part of the workflow.
The first dataset is algae and rotifers counted about daily in ten chemostats [[2]](#references): it is ingested with its units and provenance, stored as versioned tables, queried in SQL, and shown as figures and tables on one page.
Two more have passed through the same ingestion, each with a page of its own: green algae competing in pairs [[3]](#references), and bacteria and their predator under disturbance [[4]](#references), whose published file ironstar refuses until a label in it is corrected; [Datasets](docs/reference/datasets.md) lists them with their primary sources and terms.

The architecture is systematic so that an application can grow without being rebuilt.
The rules are pure functions that know nothing of storage, so the tables can move to other storage without changing the rules, and so can the recorded events together with the state of long-running jobs, which share one database.
The model holds the parts together: where one rule is implemented in several places, such as the program, an SQL query and a storage format, each can be tested against it, its expected answers do not come from the code under test, and invariants can be proved about it for every input.
[Specification and implementation](docs/concepts/architecture.md#specification-and-implementation) shows the modules of the model and the crates of the program side by side, with the check that joins each pair.

## Quick start

```sh
nix run github:sciexp/ironstar -- --local
```

It needs [Nix](https://nixos.org) with flakes, on x86_64 Linux or a Mac with Apple silicon.
Without Nix yet, install it first, from a clone:

```sh
git clone https://github.com/sciexp/ironstar && cd ironstar
bash scripts/bootstrap.sh
```

The script says what it will change and asks before it does; then run the command above in a new terminal.
On a Mac, FileVault does not protect `/nix`, where Nix keeps everything, so keep nothing secret there.

Once ironstar runs, open <http://127.0.0.1:3000/dashboard>.
It shows the bundled predator-prey data as small figures, time series and prey against predator, with labeled axes and units, and a table, each the result of an SQL query that the page shows.
Below them is the dataset's provenance: source, license, SHA-256 of each file, and the meaning of each column.
On first start the dataset is validated and ingested by the same schema and metadata checks that any other dataset ingested by a system like this should be required to pass, so that its provenance can be stated, a result can be reproduced from a named version, and no value is shown without its unit.

`--local` disables sign-in, so use it on your own machine only.
Accept the binary caches of the flake when Nix asks; Nix uses them only if its daemon trusts your account, as it does after a yes to the script's first question, and without them the first run builds from source, about half an hour on a four-core Linux machine ([Running ironstar](docs/running-ironstar.md)).

[Getting started](docs/guides/getting-started.md) follows the bundled dataset through the code, from ingestion to a figure.
To begin an application of your own, fork the repository.

## Principles

Each principle comes first and the tool that serves it at present second; a tool may be exchanged for another that serves the same principle, and [Decisions](docs/decisions.md) records each choice.

**Begin with an event model [[5]](#references).**
Before any code, you lay out on a timeline each screen, the command a user gives from it, the event that is recorded, and the read model that the next screen shows.
The event model guides the design of each page, is the specification that the code implements, and documents the application.
It is written in Lean 4, which type-checks it and generates its timeline diagrams.
[Event model](docs/concepts/event-model.md)

**Write the domain as algebraic data types and pure functions [[6,7]](#references).**
Alternatives are sum types (tagged unions), and a rule is a pure function.
The unit of a column, for example, has three variants: a named unit, explicitly no unit, and not stated; validation rejects a dataset with the third.
A pattern that supports what is called functional event sourcing uses a decider [[8]](#references) to put the rules for one stream of events together in three parts: `decide` takes a command and the current state and answers with new events or a refusal, `evolve` takes the state and an event and gives the next state, and `initial` is the state before any event.

<details>
<summary>An example: the decider for the versions of a dataset, state by state</summary>

One decider in ironstar, for example, governs which table becomes the next version of a dataset, and its state is the number of versions so far:

| State | Command | `decide` answers | State after `evolve` |
|---|---|---|---|
| 0 | publish version 1 | event: version 1 published | 1 |
| 1 | publish version 1 again | no new event, it is published already | 1 |
| 1 | publish version 3 | refusal: the next version is 2 | 1 |

Neither a database nor a clock takes part, so each row is a deterministic test, and the current state can be rebuilt at any time by folding the recorded events.

</details>

[Domain types](docs/concepts/domain-types.md)

**Write the rules twice, and test one against the other.**
You write the rules of the application as a model in a dependently typed functional language (Lean 4 at present), and then translate them by hand into a program in a systems programming language that supports a functional style, for performance and for its ecosystem (Rust at present).
The model exports test vectors that the Rust test suite replays, and invariants are proved on the model; neither side is generated from the other, so their agreement is evidence.
[Model and program](docs/concepts/model-and-program.md) has a worked example.

**Refine stored data as code is refined [[9,10,11]](#references).**
To refine a specification is to write something more concrete that keeps what it promises.
A storage format refines a type when every value of the type round-trips through it and each operation on the stored form gives the result that it gives on the values.
A nullable text column that is null whenever there is no unit, for example, loses one of the three variants: a reader of the table cannot tell "no unit" from "not stated".
Through this approach to data refinement, data engineering is brought under the same algebraic, type-safe, functional umbrella as domain modeling.
Where the program or a store disagrees with the model, you decide which side is wrong, correct it, and add a check that would have caught the difference; we call this refinement-driven development.
The model is then a contract, and each of its types and rules is to have a check bound to it that can show a violation; we call this regulated contract refinement, after the concept of a regulator in control theory (historically "cybernetics").
[Refinement](docs/concepts/refinement.md)

**Derive state from an append-only event log.**
This is the storage half of event sourcing, and the decider above is its other half: the application appends each event that a decider returns and folds the log into the current state with `evolve`.
The log records decisions, and of a dataset never its rows: the event that the decider for a dataset's versions returns holds the dataset's description, the checksums of its source files, and the name and version of its table.
So the log grows with what users and programs do, not with the amount of data: a version with a billion rows needs the same one event as a version with three.

<details>
<summary>Where the log is stored: one Turso database file today, and what a PostgreSQL server would take</summary>

It is a table in one database file (here [Turso](https://github.com/tursodatabase/turso), embedded, in SQLite's file format; a PostgreSQL server could take this role when several servers have to share one log, which would need a store written for it, and for the workflows below, whose state is in the same database).

</details>

**Store bulk data in immutable, versioned, columnar tables behind a catalog.**
Ingestion validates a dataset's schema and provenance (the unit and meaning of every column; the source, license and SHA-256 of every file) and either accepts the whole dataset as a new version or rejects it with the reason.
The published table of the bacteria and their predator [[4]](#references), for example, is rejected as it stands: 18 of its keys occur twice.
A catalog maps the name of each table to its files and schema, and the log decides which versions may be used: a user's query cannot read a table that no event has released.
The tables are [Lance](https://github.com/lance-format/lance) tables in a [Lance directory catalog](https://lance.org/format/catalog/dir/), queried in SQL through [DataFusion](https://datafusion.apache.org).
[Log and catalog](docs/concepts/log-and-catalog.md)

**Make long-running work durable.**
A workflow checkpoints after each step and resumes after a restart of the server, and its start is committed in the same transaction as the event that requests it.
The engine is [duroxide](https://github.com/microsoft/duroxide), with its state in the same database file as the log.
[Durability](docs/reference/durability.md)

**Serve hypermedia.**
Pages are server-rendered HTML, updated over server-sent events with [Datastar](https://data-star.dev).

**Design data presentation according to what is known about human perception [[12,13,14]](#references).**
A figure, a table or a whole page should show the comparison that matters at a glance: small multiples on shared scales, labeled axes with units, and little ink that shows no data.

<details>
<summary>Rendering: Apache ECharts today, what could take its place, and the intention for the GPU</summary>

The dashboard renders SQL query results with [Apache ECharts](https://echarts.apache.org) inside a web component; a declarative grammar such as [Vega-Lite](https://vega.github.io/vega-lite/) or linked views such as those of [Mosaic](https://github.com/uwdata/mosaic) could take its place or stand beside it.
The intention is to render on the GPU, with shaders in [WGSL](https://www.w3.org/TR/WGSL/) through [wgpu](https://github.com/gfx-rs/wgpu) or an approach of similar speed and flexibility, possibly inside web components written with [Lit](https://lit.dev) or with [Rocket](https://data-star.dev/reference/rocket), Datastar's component API.

</details>

[Data presentation](docs/concepts/data-presentation.md)

## Status

ironstar is at an early stage: it has no release, its interfaces change without notice, and its crates have not been tried as a dependency of another repository.
The server is one process on one machine, and an analysis program runs beside it as a process of its own.
Not there yet: the HTML pages are not checked against the event model; of the stored types only the description of a dataset is checked all the way from the model to the table, and some of those checks are missing; ingestion cannot set single faulty records aside and accept the rest; and a user cannot arrange a dashboard.
The catalog is a folder on that machine; the same catalog in object storage ([Cloudflare R2](https://developers.cloudflare.com/r2/) first) is intended, so that the tables can outgrow one machine.
Beside ingested datasets, ironstar stores tables computed by analysis programs. With each it records the dataset version it was computed from and the SHA-256 of the program, but it does not yet recognize a computation that has been done: the same analysis requested twice runs twice.
[Status](docs/reference/status.md) lists what works and the known limits; [the crates' README](crates/README.md) says for each check what it covers and whether it is a proof, a test or open.

## Documentation

**Start here:**
[Getting started](docs/guides/getting-started.md) • [Running ironstar](docs/running-ironstar.md)

**Concepts:**
[Event model](docs/concepts/event-model.md) • [Domain types](docs/concepts/domain-types.md) • [Model and program](docs/concepts/model-and-program.md) • [Refinement](docs/concepts/refinement.md) • [Example: the dataset description](docs/concepts/one-contract.md) • [Log and catalog](docs/concepts/log-and-catalog.md) • [Data presentation](docs/concepts/data-presentation.md) • [Architecture](docs/concepts/architecture.md)

**Guides:**
[Loading a table](docs/guides/loading-a-table.md) • [Adding a command](docs/guides/adding-a-command.md) • [Analysis programs](docs/guides/analysis-programs.md)

**Reference:**
[Status](docs/reference/status.md) • [Datasets](docs/reference/datasets.md) • [Durability](docs/reference/durability.md) • [Decisions](docs/decisions.md)

**Repository:**
[`spec/`](spec/README.md), the Lean 4 model • [`crates/`](crates/README.md), the Rust workspace • [`modules/`](modules/README.md), Nix flake modules and checks • [`DESIGN.md`](DESIGN.md), the pages and their design

## References

1. Mokhov A, Mitchell N, Peyton Jones S. Build systems à la carte: Theory and practice. *Journal of Functional Programming*. 2020;30:e11. <https://doi.org/10.1017/S0956796820000088>
2. Blasius B, Rudolf L, Weithoff G, Gaedke U, Fussmann GF. Long-term cyclic persistence in an experimental predator–prey system. *Nature*. 2020;577(7789):226–230. <https://doi.org/10.1038/s41586-019-1857-0>. Data: <https://doi.org/10.6084/m9.figshare.10045976>, CC BY 4.0.
3. Narwani A, Bentlage B, Alexandrou MA, Fritschie KJ, Delwiche C, Oakley TH, Cardinale BJ. Ecological interactions and coexistence are predicted by gene expression similarity in freshwater green algae. *Journal of Ecology*. 2017;105(3):580–591. <https://doi.org/10.1111/1365-2745.12759>. Data: <https://doi.org/10.5061/dryad.2959s>, CC0 1.0.
4. Karakoç C, Singer A, Johst K, Harms H, Chatzinotas A. Transient recovery dynamics of a predator–prey system under press and pulse disturbances. *BMC Ecology*. 2017;17. <https://doi.org/10.1186/s12898-017-0123-2>. Data: <https://doi.org/10.5061/dryad.1gq66>, CC0 1.0.
5. Dymitruk A. Event Modeling: What is it? 2019. <https://eventmodeling.org/posts/what-is-event-modeling/>
6. Wlaschin S. *Domain Modeling Made Functional: Tackle Software Complexity with Domain-Driven Design and F#*. Pragmatic Bookshelf; 2018. ISBN 9781680502541.
7. Ghosh D. *Functional and Reactive Domain Modeling*. Manning; 2016. ISBN 9781617292248.
8. Chassaing J. Functional Event Sourcing Decider. 2021. <https://thinkbeforecoding.com/post/2021/12/17/functional-event-sourcing-decider>
9. Hoare CAR. Proof of correctness of data representations. *Acta Informatica*. 1972;1(4):271–281. <https://doi.org/10.1007/BF00289507>
10. Oliveira JN. Transforming Data by Calculation. In: *Generative and Transformational Techniques in Software Engineering II*. Lecture Notes in Computer Science, vol 5235. Springer; 2008:134–195. <https://doi.org/10.1007/978-3-540-88643-3_4>
11. Jones CB. *Systematic Software Development Using VDM*. Prentice Hall; 1986; 2nd ed. 1990.
12. Tufte ER. *The Visual Display of Quantitative Information*. 2nd ed. Graphics Press; 2001.
13. Ware C. *Information Visualization: Perception for Design*. 4th ed. Morgan Kaufmann; 2019. ISBN 9780128128756.
14. Schloss KB. Perceptual and Cognitive Foundations of Information Visualization. *Annual Review of Vision Science*. 2025;11:303–330. <https://doi.org/10.1146/annurev-vision-110323-110009>

[^northstar]: ironstar is an extended counterpart to [Northstar](https://github.com/zangster300/northstar), a Go template for applications built with [Datastar](https://data-star.dev).

## License

[Apache-2.0](LICENSE). [THIRD-PARTY.md](THIRD-PARTY.md) names the code and data taken from other projects.

## Credits

[Dependencies](docs/reference/dependencies.md) lists the Rust crates beyond the standard ones that ironstar is built on.
