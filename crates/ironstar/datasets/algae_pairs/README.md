# Eight green algae, alone and in pairs

These two files are not under ironstar's Apache License 2.0 but under "Creative Commons Zero v1.0 Universal" ([CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/)), as their page at Zenodo states.

They are part of "Data from: Ecological interactions and coexistence are predicted by gene expression similarity in freshwater green algae" by Anita Narwani, Bastian Bentlage, Markos A. Alexandrou, Keith J. Fritschie, Charles Delwiche, Todd H. Oakley and Bradley J. Cardinale, Dryad, <https://doi.org/10.5061/dryad.2959s>, downloaded on 29 December 2026 from <https://zenodo.org/records/4992336>.
The files are unchanged; only their names are shorter here, `Competition monocultures.csv` and `Competition bicultures.csv` in the archive.

The paper: Narwani A, Bentlage B, Alexandrou MA, Fritschie KJ, Delwiche C, Oakley TH, Cardinale BJ. Ecological interactions and coexistence are predicted by gene expression similarity in freshwater green algae. *Journal of Ecology*. 2017;105(3):580–591. <https://doi.org/10.1111/1365-2745.12759>

[`algae_pairs.rs`](../../src/application/algae_pairs.rs) describes the columns with their units and reads the files.

## Getting the files again

The page has one file, `Monoculture and biculture fitting_data, scripts, and output.zip`, with the SHA-256 `dcd50771bd5206778575768646b6e4c1f20f73f2a502f6a17fa41eb19fae718c`.
It is cut off at 1,048,576 bytes, in the list of contents that ends a ZIP archive, so programs that begin with that list refuse it.
The files before the list are whole.
Each has a header of its own, from which a program can inflate it, and each then has the CRC-32 that the archive gives for it.

| File | Lines after the header | Columns of counts | SHA-256 |
|---|---|---|---|
| `monocultures.csv` | 18 days | 24 | `b63a4badd4123c3a3aa3a227cf54d6a6ad97badc33346057a3d3971d2303e415` |
| `bicultures.csv` | 13 days | 24, the same bottles again, and 168 | `30d4b8d7f84d4f68549832fc996991eb3231d7888ec800ef5ed037352d7c707f` |

## What the files do not say, and how it was found

The header of the second file names `chl` 24 times and gives neither bottle nor pair.
The archive also has the authors' R scripts and two workbooks with the parameters they estimated, and these settle most of it.

- **Pairs.** After the 24 columns of single species come 28 blocks of six columns, such as `chl,clo,chl,clo,chl,clo`, one block for each pair in the order of the eight species. Each two columns are one bottle. The authors' script takes its columns by the same rule.
- **Bottles.** The workbook of the pairs lists the bottles 25 to 108 with the numbers of their two species. All 84 agree with the header. For the bottles 1 to 24 there is no list; a comment in the script says that the number of the bottle is the place of its column.
- **Species.** That three letters stand for the species that begins with them, `chl` for *Chlorella sorokiniana* and `tet` for *Tetraedron minimum*, is inferred: the workbook of the single species has eight names in the same order with the same first letters. The fifth is *Scenedesmus acuminatus* on one sheet and on the page at Zenodo, and *S. bijugatus* on two other sheets.
- **Unit.** The tables name none. The scripts label the axis "Density (cells/mL)", and the workbooks give densities in "Cells/mL".
- **Day.** Of the two columns, `DOE` is always twice `Modelday` and two more. The authors' models run in steps of two days, and the abstract says that the algae grew for 46 days, which is the last `DOE`. So `DOE` is read as the day of the experiment.
- **One too many.** All 308 counts of single species that stand in both files are one higher in the second. The workbook of the pairs has the yield of each species on day 46 as a share of its yield alone, and all 168 values come out only when the one is taken off the count in the pair. (The yield alone is there the mean of the bottles in the second file, without the bottles 6 and 20, and 36,697 for *Tetraedron*, which a note says comes from another experiment.) So the reader takes it off everywhere in the pairs. For the other days this is inferred. No text in the archive gives a reason; the authors' model computes with logarithms, and a zero has none.
- **A 1 in the pairs is a zero.** It stands there 27 times, and with the one taken off it is a 0: none was found in the sample, which does not say that none was in the bottle. That it is not a missing count is inferred. In each of the 27 cases the other species in the same bottle has a count on the same day, the smallest 8,346, so the sample was looked at; and it is always the scarcer of the two that has the 1. On day 46 the authors took the five that are there as zero.
- **A 1 among the single species is not.** Four counts of *Tetraedron* in bottle 23 are empty in the first file and a 1 in the second. No other species was in that bottle, so nothing shows that the sample was looked at. The reader takes these counts from the first file, where they are missing, with one more in bottle 23 and one in bottle 6.
- **Dilution.** The workbook of the single species says "we diluted at 10% every two days", and calls this how much of the medium was removed. It also calls the three bottles of a species replicates.

The workbook of the single species also notes that all bottles of *Tetraedron* were contaminated in the end, by a fungus, and that one bottle of *Closteriopsis* (6) and one of *Staurastrum* (20) were left out of the models.
The table keeps all of them.
