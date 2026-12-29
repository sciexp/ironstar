# Bacteria and their predator under disturbance

This file is not under ironstar's Apache License 2.0 but under "Creative Commons Zero v1.0 Universal" ([CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/)), as its pages at Zenodo and Dryad state.

It is part of "Data from: Transient recovery dynamics of a predator–prey system under press and pulse disturbances" by Canan Karakoç, Alexander Singer, Karin Johst, Hauke Harms and Antonis Chatzinotas, Dryad, <https://doi.org/10.5061/dryad.1gq66>, downloaded on 28 December 2026 from <https://zenodo.org/records/4980239>.
The file is unchanged, and has the SHA-256 `5f229e905d53f3e25337ddb137466bf059948de4e108d78298de530382368f43`.

The paper: Karakoç C, Singer A, Johst K, Harms H, Chatzinotas A. Transient recovery dynamics of a predator–prey system under press and pulse disturbances. *BMC Ecology*. 2017;17. <https://doi.org/10.1186/s12898-017-0123-2>

[`disturbances.rs`](../../src/application/disturbances.rs) describes the columns with their units, states the correction and reads the file.

## The correction

With treatment, trophic level, day and replicate as the key, 18 keys occur twice: in the group `pulse` the samples `P3B` and `P5B` are both `r2` on the days 0 to 8, and so are `P3P` and `P5P`.
ironstar refuses the file for that, and [`labeled_twice.rs`](../../tests/all/labeled_twice.rs) requires it.

The reader takes `P5B` and `P5P` as `r3` on these days too.
The reason is the column `sample_id`: the two samples are `r3` from day 9 on, `P3B` and `P3P` are `r2` on every day, and on the days 0 to 8 the group has no `r3`.
The counts agree with this and do not decide it, because from day 8 to day 9 the lines go on without an unusual step also if the two flasks are exchanged.
The correction changes a label in 18 rows and no count.

## What else the file and the paper say

- **Treatments.** Each day 2 ml of a culture went into 18 ml of fresh medium, a tenfold dilution. The press had a 40-fold one for some days, and the pulse a single 2,500-fold one on day 15. The column `daily_treatment` has the dilution of each day.
- **Days of the press.** The file has the 40-fold dilution on the days 23 to 31. The paper says day 22 to 32, for 10 days. ironstar keeps the days of the file.
- **Before or after the dilution.** The paper says that what was left of a culture after the transfer was counted. That fits the pulse: its count of day 15 is still high, and that of day 16 is low.
- **Control and press share their samples** on the days 0 to 22, with the same names and counts. The paper says that the flasks of the press were taken from the control.
- **The pulse began with fewer cells,** 4 million bacteria and 4,000 predators per ml, against 35.5 million and 41,600. The paper says so too: "Initial cell numbers were lower than in the press experiment". The file has no undisturbed flasks that began like it.
- **Missing counts.** `NA` stands in 9 places, without a reason.
- **The unit** is in the header, `count[cells/mL]`. The file writes decimal commas.

## Numbers that occur twice

For whoever works with the file: these numbers occur in it twice.
The archive, the paper and its supplement do not mention it, and the reason is not known here. The authors were not asked.
ironstar changes none of them.

| Where | What |
|---|---|
| pulse, bacteria, `P2B` and `P3B`, days 22 to 31 | the same number, on five of the nine days with counts exactly and on the others within 0.2 percent; on the days 1 to 21 they are at least 6 percent apart |
| pulse, bacteria, day 26 | each flask has its number of day 25 |
| pulse, predators, day 26 | each flask has its number of day 23 |
| pulse, predators, `P5P` | 51,739.13043 on day 29 and on day 30 |
| press and control, bacteria, day 26 | each flask of the press has the number of the control's flask with the same label: 15.8 and 24.6 million, and in the third 23.5 against 23.6; since day 23 they are separate flasks, diluted differently |

The archive has a second file, `growth_data.csv`, with counts from one day of growth, of each species alone and of both together.
It does not concern the disturbances and is not in this repository.
