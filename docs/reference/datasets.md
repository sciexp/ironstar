# Example datasets

The example application shows published time series of interacting species: a predator and its prey, or two competitors.
Three datasets are bundled today; the two hare and lynx datasets you download yourself.
The server ingests the bundled datasets in the background while it already serves requests: always with `--local`, and with sign-in only if `IRONSTAR_BUNDLED_DATASETS` is set ([Bundled datasets](../concepts/data-storage.md#bundled-datasets)).
They were chosen as test cases for ingestion as much as for their content, and all are validated by the same function `accept` ([Loading data](../guides/loading-data.md)).
The license terms quoted below were read on the publishers' pages on 28 December 2026; they are quotations, not legal advice.

| Dataset | In the repository | License terms of the data | Size | What it tests at ingestion |
|---|---|---|---|---|
| Algae and rotifers in ten chemostats [[1]](#references) | bundled, ingested after the first start | "CC BY 4.0" | 10 files, 1,953 rows, 76,874 bytes | densities in three units, a concentration and a ratio; missing values with two different reasons |
| Green algae alone and in 28 pairs [[2]](#references) | bundled, ingested after the first start | "Creative Commons Zero v1.0 Universal" | 2 files, 2,616 rows, 17,613 bytes | zeros written as 1; missing values; unit in another file; repeated column names |
| Bacteria and their predator under disturbance [[3]](#references) | bundled, ingested after the first start | "Creative Commons Zero v1.0 Universal" | 1 file, 660 rows, 31,696 bytes | duplicate keys, and a documented correction; decimal commas |
| Hare and lynx, 1845–1935 [[4,5]](#references) | not included; you download it | none stated | 91 rows, 1,606 bytes | provenance over four steps; no header |
| Hare and lynx, 1900–1920 [[6]](#references) | not included; you download it | none stated | 21 rows, 470 bytes | a second published version that disagrees with the first |

## Algae and rotifers

Algae and the rotifers that eat them were counted about daily in ten chemostats, for 85 to 374 days [[1]](#references).
The ten files are in [`crates/ironstar/datasets/chemostat/`](../../crates/ironstar/datasets/chemostat/README.md), unchanged, with the SHA-256 of each in [`chemostat.rs`](../../crates/ironstar/src/application/chemostat.rs), which also contains the description and the parser.
The data remain under CC BY 4.0 and are not covered by the license of the code; [`THIRD-PARTY.md`](../../THIRD-PARTY.md) lists them.

They become one table, `chemostat`, with the key `experiment` and `day`:

| Column | Unit | Meaning in the description |
|---|---|---|
| `experiment` | explicitly none | the chemostat, by the name of its file |
| `day` | days | time since the first sample |
| `algae` | 10⁶ cells/ml | density of the prey, a single-celled alga |
| `rotifers` | animals/ml | density of the predator, a rotifer |
| `egg_ratio` | eggs/animal | eggs for each rotifer |
| `eggs` | eggs/ml | density of the rotifers' eggs |
| `dead` | animals/ml | density of dead rotifers |
| `nitrogen` | µmol N/l | nitrogen in the medium that flows in |

Gaps and ambiguities in the files, and how ingestion handles them:

- **`NaN` has two meanings.** In C8 the egg ratio is missing on the 15 days without rotifers, where the ratio is undefined; in C5 all rotifer columns are missing on 12 days, where nothing was counted. The parser turns both into a missing value, and the table does not record the reason.
- **A unit is not in the file.** The header names no unit for the egg ratio. The description has to state one or state that there is none; it cannot leave the field empty.
- **Sampling is irregular.** Most files have fractional days, and C1 has no sample between days 342 and 347. No values are interpolated.
- **Two columns are inconsistent.** Eggs should equal rotifers times egg ratio, and do, except on 10 days in C6 and 9 in C7. ironstar has no validation rule that detects this.
- **The dilution rate is not in the files,** although it was changed during C10.

## Green algae in pairs

Eight species of green algae grew for 46 days, each in monoculture and in a biculture with each of the seven others, with three replicate bottles each [[2]](#references).
The two files are in [`crates/ironstar/datasets/algae_pairs/`](../../crates/ironstar/datasets/algae_pairs/README.md), unchanged; [`algae_pairs.rs`](../../crates/ironstar/src/application/algae_pairs.rs) contains the description, the checksums and the parser, and the page `/dashboard/pairs` plots them.

They become one table, `algae_pairs`, with a row for each count and the key `species`, `bottle` and `day`:

| Column | Unit | Meaning in the description, shortened |
|---|---|---|
| `species` | explicitly none | the alga that was counted, by genus |
| `partner` | explicitly none | the other alga in the same bottle; missing for a monoculture |
| `bottle` | explicitly none | the bottle number: 1 to 24 are monocultures, 25 to 108 bicultures |
| `day` | days | the day of the experiment |
| `cells` | cells/ml | density of the counted species; 0 where none was found in the sample |

Gaps and ambiguities in the files, and how ingestion handles them:

- **Species and bottle are identified only by column position.** The header has the column name `chl` 24 times and names neither pair nor bottle. The parser requires an exact match of the whole header, and rejects the file otherwise.
- **Every count in the biculture file is too high by one.** The parser subtracts the one. No text of the authors says this; the README in the directory of the files gives the two calculations that support it; for the pairs on days other than 46 it is inferred.
- **A 1 in the biculture data is a zero.** It occurs 27 times, and becomes a 0: none was found in the sample. That it is not a missing count is inferred, because the other species in the same bottle has a count on each of these days.
- **The monoculture file has 6 missing counts,** without a stated reason. They become missing values.
- **The unit is not in the data files.** It is in the authors' scripts and workbooks.
- **Some bottles were contaminated.** The authors report this only for the monocultures of *Tetraedron*, and no file says from which day. The table includes the counts.

## Bacteria and their predator

Bacteria (*Escherichia coli*) grew with a ciliate that eats them (*Tetrahymena pyriformis*), undisturbed and under two kinds of disturbance, for 31 or 38 days, with three replicate flasks each [[3]](#references).
The file is in [`crates/ironstar/datasets/disturbances/`](../../crates/ironstar/datasets/disturbances/README.md), unchanged; [`disturbances.rs`](../../crates/ironstar/src/application/disturbances.rs) contains the description, the checksum, the correction and the parser, and the page `/dashboard/disturbed` plots the counts.

This dataset is a real example of a rejected file.
With treatment, trophic level, day and replicate as the key, 18 keys occur twice: in the pulse treatment two flasks have the label `r2` on days 0 to 8.
The test [`labeled_twice.rs`](../../crates/ironstar/tests/all/labeled_twice.rs) requires that `accept` rejects the file as published and names the 18 keys.
The parser that ironstar uses applies a documented correction, which relabels the second flask as `r3`, and with it the file is accepted.
The correction is documented with its reason in the code, in the meaning of the column `replicate`, which is stored in the event log and the table, and on the page.

They become one table, `disturbances`, with the key `treatment`, `level`, `replicate` and `day`:

| Column | Unit | Meaning in the description, shortened |
|---|---|---|
| `treatment` | explicitly none | `control`, `press` or `pulse` |
| `level` | explicitly none | trophic level: `prey`, the bacterium, or `predator` |
| `replicate` | explicitly none | 1, 2 or 3 of the three flasks; one label is corrected |
| `sample` | explicitly none | the name of the sample in the file |
| `day` | days | the day of the experiment |
| `dilution` | explicitly none | dilution factor of the culture on this day; missing for the starter community of a flask |
| `cells` | cells/ml | density; missing where the file has `NA` |

Gaps and ambiguities in the file, and how ingestion handles them:

- **Some values are duplicated.** The README in the directory of the file lists them. The archive and the paper do not mention it, and the reason is not known here. The table includes them unchanged.
- **The paper and the file disagree by one day** at each end of the period of stronger dilution. The table has the days of the file.
- **Control and press share their counts** on days 0 to 22, because the press flasks were split off from the control only then.
- **`NA` occurs in 9 places** without a stated reason, and becomes a missing value.

ironstar has no feature that compares two datasets.

## Hare and lynx (not bundled)

The pelts of snowshoe hare and Canada lynx traded by the Hudson's Bay Company are the best-known time series of this kind, and two files with such data are distributed with widely used tutorials.
Neither states license terms for the data, and neither comes directly from a primary publication: the longer one was read from a graph in a textbook that takes it from a monograph of 1937 [[4,5]](#references); the shorter one was copied from lecture notes, and its origin is probably the same monograph, which we could not confirm [[6]](#references).
So the repository contains no copy.
It gives a URL pinned to a commit, and the SHA-256 that the file must have:

```sh
curl -fsSLO https://raw.githubusercontent.com/pyro-ppl/datasets/40fb5134e7febf7c9ba82efd9df5b9b4503e9397/LynxHare.txt
# 47d957b8eb72d772d87a514e9afc8be03586eb314c49a8ae0a4adcbe58b2164f
curl -fsSLO https://raw.githubusercontent.com/stan-dev/example-models/e5b7d9e2e9ecc375805c7e49e4a4d4c1882b5e3b/knitr/lotka-volterra/hudson-bay-lynx-hare.csv
# 66d3b24d30221a5654ab48cc461ea1d3f725f8f5719016f702cfb56610b4ee63
```

ironstar has no download command.
You download the file, and your own Rust program passes it to `accept` with the checksum above; a file with another checksum is rejected because of a checksum mismatch.
The description records the license as "none stated", which is a valid value: ironstar requires an entry for the license, and does not stop you from using data without one.

The two files are two datasets, not two versions of one.
They overlap in the years 1900 to 1920 and differ in every one of them, for both species: for 1900 one has 30.0 thousand hares and the other 12.82.
Ingested side by side, they illustrate a provenance problem that the chemostat data do not have.

## References

1. Blasius B, Rudolf L, Weithoff G, Gaedke U, Fussmann GF. Long-term cyclic persistence in an experimental predator–prey system. *Nature*. 2020;577(7789):226–230. <https://doi.org/10.1038/s41586-019-1857-0>. Data: <https://doi.org/10.6084/m9.figshare.10045976>, CC BY 4.0.
2. Narwani A, Bentlage B, Alexandrou MA, Fritschie KJ, Delwiche C, Oakley TH, Cardinale BJ. Ecological interactions and coexistence are predicted by gene expression similarity in freshwater green algae. *Journal of Ecology*. 2017;105(3):580–591. <https://doi.org/10.1111/1365-2745.12759>. Data: <https://doi.org/10.5061/dryad.2959s>, CC0 1.0.
3. Karakoç C, Singer A, Johst K, Harms H, Chatzinotas A. Transient recovery dynamics of a predator–prey system under press and pulse disturbances. *BMC Ecology*. 2017;17. <https://doi.org/10.1186/s12898-017-0123-2>. Data: <https://doi.org/10.5061/dryad.1gq66>, CC0 1.0.
4. MacLulich DA. *Fluctuations in the Numbers of the Varying Hare (Lepus americanus)*. University of Toronto Studies, Biological Series 43. University of Toronto Press; 1937. <https://doi.org/10.3138/9781487583064>
5. Hundley D. The Famous Canadian Lynx-Hare Data. Course page M250, Whitman College; 2003. <http://people.whitman.edu/~hundledr/courses/M250F03/M250.html>. Read from a graph in Odum, *Fundamentals of Ecology*, p. 191. No terms stated.
6. Carpenter B. Predator-Prey Population Dynamics: the Lotka-Volterra model in Stan. 2018. <https://mc-stan.org/learn-stan/case-studies/lotka-volterra-predator-prey.html>. No terms stated for the data.
