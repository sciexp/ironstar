# Datasets

The example application shows published time series of interacting species: a predator and its prey, or two competitors.
Three datasets are bundled today, and the two of hare and lynx you fetch yourself.
The server brings the bundled ones in while it already answers: always with `--local`, and beside sign-in with the setting `IRONSTAR_BUNDLED_DATASETS` ([how](../concepts/log-and-catalog.md#the-datasets-that-come-with-ironstar)).
They are chosen for what they demand of ingestion as much as for what they show, and all pass through the same `accept` ([Loading a table](../guides/loading-a-table.md)).
The terms quoted below were read on the publishers' pages on 28 December 2026; they are quotations, and no legal advice.

| Dataset | In the repository | Terms of the data | Size | What it exercises at ingestion |
|---|---|---|---|---|
| Algae and rotifers in ten chemostats [[1]](#references) | bundled, ingested after the first start | "CC BY 4.0" | 10 files, 1,953 rows, 76,874 bytes | densities in three units, a concentration and a ratio; missing values with two different reasons |
| Green algae alone and in 28 pairs [[2]](#references) | bundled, ingested after the first start | "Creative Commons Zero v1.0 Universal" | 2 files, 2,616 rows, 17,613 bytes | zeros written as 1; missing values; unit in another file; repeated column names |
| Bacteria and their predator under disturbance [[3]](#references) | bundled, ingested after the first start | "Creative Commons Zero v1.0 Universal" | 1 file, 660 rows, 31,696 bytes | duplicate keys, and a correction that is stated; decimal commas |
| Hare and lynx, 1845–1935 [[4,5]](#references) | never; you fetch it | none stated | 91 rows, 1,606 bytes | provenance over four steps; no header |
| Hare and lynx, 1900–1920 [[6]](#references) | never; you fetch it | none stated | 21 rows, 470 bytes | a second published version that disagrees with the first |

## Algae and rotifers

Algae and the rotifers that eat them were counted about daily in ten chemostats, for 85 to 374 days [[1]](#references).
The ten files are in [`crates/ironstar/datasets/chemostat/`](../../crates/ironstar/datasets/chemostat/README.md), unchanged, with the SHA-256 of each in [`chemostat.rs`](../../crates/ironstar/src/application/chemostat.rs), which also holds the description and the parser.
The data stay under CC BY 4.0 and do not come under the license of the code; [`THIRD-PARTY.md`](../../THIRD-PARTY.md) names them.

They become one table, `chemostat`, with the key `experiment` and `day`:

| Column | Unit | What the description says of it |
|---|---|---|
| `experiment` | none, stated | the chemostat, by the name of its file |
| `day` | days | time since the first sample |
| `algae` | 10⁶ cells/ml | density of the prey, a single-celled alga |
| `rotifers` | animals/ml | density of the predator, a rotifer |
| `egg_ratio` | eggs/animal | eggs for each rotifer |
| `eggs` | eggs/ml | density of the rotifers' eggs |
| `dead` | animals/ml | density of dead rotifers |
| `nitrogen` | µmol N/l | nitrogen in the medium that flows in |

What the files leave open, and what ingestion does about it:

- **`NaN` has two meanings.** In C8 the egg ratio is missing on the 15 days without rotifers, where a ratio cannot exist; in C5 all rotifer columns are missing on 12 days, where nothing was counted. The parser makes both a missing value, and the table does not keep the reason.
- **A unit is not in the file.** The header names no unit for the egg ratio. The description has to state one or state that there is none; it cannot leave the field empty.
- **Time is uneven.** Most files have fractions of days, and C1 has no sample between days 342 and 347. Nothing is filled in.
- **Two columns disagree.** Eggs should equal rotifers times egg ratio, and do, except on 10 days in C6 and 9 in C7. ironstar has no rule that finds this.
- **The dilution rate is not in the files,** though it was changed during C10.

## Green algae in pairs

Eight species of green algae grew for 46 days, each alone and with each of the seven others, in three bottles each [[2]](#references).
The two files are in [`crates/ironstar/datasets/algae_pairs/`](../../crates/ironstar/datasets/algae_pairs/README.md), unchanged; [`algae_pairs.rs`](../../crates/ironstar/src/application/algae_pairs.rs) holds the description, the checksums and the parser, and the page `/dashboard/pairs` draws them.

They become one table, `algae_pairs`, with a row for each count and the key `species`, `bottle` and `day`:

| Column | Unit | What the description says of it, shortened |
|---|---|---|
| `species` | none, stated | the alga that was counted, by genus |
| `partner` | none, stated | the other alga in the same bottle; missing where the counted one grew alone |
| `bottle` | none, stated | 1 to 24 hold one species, 25 to 108 two |
| `day` | days | the day of the experiment |
| `cells` | cells/ml | density of the counted species; 0 where none was found in the sample |

What the files leave open, and what ingestion does about it:

- **Who and where follows from the place of a column.** The header has `chl` 24 times and names neither pair nor bottle. The parser requires the whole header as it expects it, and refuses the file otherwise.
- **The table of pairs has every number one too high.** The parser takes the one off. No text of the authors says this; the README beside the files gives the two calculations that show it.
- **A 1 in the table of pairs is a zero.** It stands there 27 times, and becomes a 0: none was found in the sample. That it is not a missing count is inferred, because the other species in the same bottle has a count on each of these days.
- **The table of single species has 6 empty places,** without a reason. They become missing values.
- **The unit is not in the table.** It stands in the authors' scripts and workbooks.
- **Some bottles were contaminated.** The authors say so of *Tetraedron* alone, and no file says from which day. The table keeps the counts.

## Bacteria and their predator

Bacteria grew with a single-celled animal that eats them, undisturbed and under two kinds of disturbance, for 31 or 38 days, in three flasks each [[3]](#references).
The file is in [`crates/ironstar/datasets/disturbances/`](../../crates/ironstar/datasets/disturbances/README.md), unchanged; [`disturbances.rs`](../../crates/ironstar/src/application/disturbances.rs) holds the description, the checksum, the correction and the parser, and the page `/dashboard/disturbed` draws the counts.

It is the true case of a refusal.
With treatment, trophic level, day and replicate as the key, 18 keys occur twice: in the pulse treatment two flasks carry the label `r2` on days 0 to 8.
[`labeled_twice.rs`](../../crates/ironstar/tests/all/labeled_twice.rs) requires that `accept` refuses the file as it was published and names the 18 keys.
The reader that ironstar uses states a correction, that the second of them is `r3`, and with it the file is accepted.
The correction stands in the code with its reason, in the meaning of the column `replicate`, which goes into the log and the table, and on the page.

They become one table, `disturbances`, with the key `treatment`, `level`, `replicate` and `day`:

| Column | Unit | What the description says of it, shortened |
|---|---|---|
| `treatment` | none, stated | `control`, `press` or `pulse` |
| `level` | none, stated | `prey`, the bacterium, or `predator` |
| `replicate` | none, stated | 1, 2 or 3 of the three flasks; one label is corrected |
| `sample` | none, stated | the name of the sample in the file |
| `day` | days | the day of the experiment |
| `dilution` | none, stated | how many times the culture was diluted on this day; missing for the community that a flask began with |
| `cells` | cells/ml | density; missing where the file has `NA` |

What the file leaves open, and what ingestion does about it:

- **Some numbers occur twice.** The README beside the file lists them. The archive and the paper do not mention it, and the reason is not known here. The table keeps them.
- **The paper and the file disagree by a day** on each side about how long the stronger dilution lasted. The table has the days of the file.
- **Control and press share their counts** on days 0 to 22, because the flasks were divided only then.
- **`NA` stands in 9 places** without a reason, and becomes a missing value.

Nothing in ironstar compares two datasets.

## Hare and lynx, which you fetch yourself

The pelts of snowshoe hare and Canada lynx traded by the Hudson's Bay Company are the best-known series of this kind, and two files of it circulate with widely used tutorials.
Neither states terms for the numbers, and neither comes from a primary publication directly: the longer one was read from a graph in a textbook that takes it from a monograph of 1937 [[4,5]](#references); the shorter one was copied from lecture notes, and its origin is probably the same monograph, which we could not confirm [[6]](#references).
So the repository holds no copy.
It names an address pinned to a commit, and the SHA-256 that the file must have:

```sh
curl -fsSLO https://raw.githubusercontent.com/pyro-ppl/datasets/40fb5134e7febf7c9ba82efd9df5b9b4503e9397/LynxHare.txt
# 47d957b8eb72d772d87a514e9afc8be03586eb314c49a8ae0a4adcbe58b2164f
curl -fsSLO https://raw.githubusercontent.com/stan-dev/example-models/e5b7d9e2e9ecc375805c7e49e4a4d4c1882b5e3b/knitr/lotka-volterra/hudson-bay-lynx-hare.csv
# 66d3b24d30221a5654ab48cc461ea1d3f725f8f5719016f702cfb56610b4ee63
```

ironstar has no command that downloads.
You fetch the file, and a program of yours passes it to `accept` with the checksum above; a file with another checksum is refused as not the one described.
For the license the description says that none is stated, which is a valid answer: ironstar requires that the question is answered, and does not stop you from using data without a license.

The two files are two datasets, not two versions of one.
They share the years 1900 to 1920 and differ in every one of them, for both species: for 1900 one has 30.0 thousand hares and the other 12.82.
Ingested side by side, they are a lesson in provenance that the chemostat data cannot give.

## References

1. Blasius B, Rudolf L, Weithoff G, Gaedke U, Fussmann GF. Long-term cyclic persistence in an experimental predator–prey system. *Nature*. 2020;577(7789):226–230. <https://doi.org/10.1038/s41586-019-1857-0>. Data: <https://doi.org/10.6084/m9.figshare.10045976>, CC BY 4.0.
2. Narwani A, Bentlage B, Alexandrou MA, Fritschie KJ, Delwiche C, Oakley TH, Cardinale BJ. Ecological interactions and coexistence are predicted by gene expression similarity in freshwater green algae. *Journal of Ecology*. 2017;105(3):580–591. <https://doi.org/10.1111/1365-2745.12759>. Data: <https://doi.org/10.5061/dryad.2959s>, CC0 1.0.
3. Karakoç C, Singer A, Johst K, Harms H, Chatzinotas A. Transient recovery dynamics of a predator–prey system under press and pulse disturbances. *BMC Ecology*. 2017;17. <https://doi.org/10.1186/s12898-017-0123-2>. Data: <https://doi.org/10.5061/dryad.1gq66>, CC0 1.0.
4. MacLulich DA. *Fluctuations in the Numbers of the Varying Hare (Lepus americanus)*. University of Toronto Studies, Biological Series 43. University of Toronto Press; 1937. <https://doi.org/10.3138/9781487583064>
5. Hundley D. The Famous Canadian Lynx-Hare Data. Course page M250, Whitman College; 2003. <http://people.whitman.edu/~hundledr/courses/M250F03/M250.html>. Read from a graph in Odum, *Fundamentals of Ecology*, p. 191. No terms stated.
6. Carpenter B. Predator-Prey Population Dynamics: the Lotka-Volterra model in Stan. 2018. <https://mc-stan.org/learn-stan/case-studies/lotka-volterra-predator-prey.html>. No terms stated for the data.
