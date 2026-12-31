# Charts and tables

The reader of a page makes comparisons: between two chemostats, between prey and predator, between a value and its neighbor.
Human vision makes some comparisons accurately and others poorly, and the accuracy of each has been measured [[1,2]](#references).
Position along a common scale is judged most accurately; length, slope, area, lightness and hue follow in about that order.
So the design of a figure, a table or a whole page begins with the one comparison that the reader has to make, and encodes it in the most accurate visual channel available.

The dashboard at `/dashboard` is the worked example.
It shows one of the three bundled datasets, algae and the rotifers that eat them in ten chemostats ([Example datasets](../reference/datasets.md)), and most rules below name the function that implements them.
The files are [`dashboard.rs`](../../crates/ironstar/src/presentation/dashboard.rs) and [`plot.rs`](../../crates/ironstar/src/presentation/plot.rs) in `crates/ironstar/src/presentation/`.

## Figures

**Values to be compared share a scale.**
The ten experiments are shown side by side as small multiples [[3]](#references), one small figure each.
`common_ends` computes a common upper limit for each axis from all ten query results, and every axis begins at zero, so a taller curve in one panel means a higher density than in the next.
The longest experiment is also drawn large, with its own axis limits, because there the subject is its own time course; its separate placement signals this.

**Densities over five powers of ten need a logarithmic scale.**
On `/dashboard/pairs` the densities of the eight algae differ by more than a thousandfold, and on a linear scale from zero the line of the rarer species of a pair would coincide with the axis.
`Bundles` draws all 36 small figures with the same y-axis limits, which are powers of ten.
A logarithmic scale has no zero, so a zero interrupts the line and is marked by a short tick at the bottom of the plot, as a missing count is; the tooltip distinguishes them as "0" or "no count".
The figures form a triangular matrix with a row and a column for each species, so a reader can follow one species through all its partners; its monocultures are on the diagonal.
The main comparison of the page, growth with a partner against growth alone, can be made within each panel: each pair also has one pale line for each species, the median of its monoculture bottles, computed in the query that the page shows.

**A treatment is marked where its effect is visible.**
On `/dashboard/disturbed` the days of the stronger dilution are shaded in the figure, and its heading states the dilution factor, both read from the table.

**Different units need separate axes.**
Algae are counted in 10⁶ cells/ml and rotifers in animals/ml.
Two y-axes on one plot invite the reader to compare heights although that comparison has no meaning, so `Lines` gives each column its own panel (a "grid" in ECharts), stacked above a shared time axis:

```rust
/// One line for each value column, below each other in a grid of its own, because two units are
/// two scales. The horizontal axis is common to all.
pub struct Lines<'a> {
    pub layout: &'a Layout,
    pub ends: &'a Ends,
}
```

**Missing values are not interpolated.**
A line drawn straight across a gap implies measurements that were never made.
`broken_at_gaps` interrupts the line at a missing value and where the time step is more than three times the median step, and every measured value has a small marker.

**The name and the unit of an axis have one source.**
`named` takes both from the dataset's description, the same one that ingestion validated, so a figure cannot label a column of unknown unit with a unit hard-coded in the plot.
The large figure of `/dashboard/pairs` and those of `/dashboard/disturbed` have hard-coded axis labels, "Cells per ml"; there a test checks only that the description still has the units for which the labels were written, not the labels themselves.

**Color is never the only cue.**
The two line colors are also distinguishable with red-green color blindness, and have a contrast ratio of at least 3 to 1 in both the light and the dark theme; the name of each y-axis identifies the line without color.
The points of the third section, rotifers against algae, are gray and semi-transparent, so that overlapping samples appear darker.

**Every figure has a text alternative.**
`in_words` generates it for readers who cannot see the figure: what is plotted, the number of rows, and the range of each column.

## Tables

A table serves for looking up exact values; the dashboard has one data table, with a summary row for each experiment, and below it a table with the meaning of each column.
`table` in [`runs.rs`](../../crates/ironstar/src/presentation/runs.rs) puts the unit into the column header, right-aligns numbers in tabular figures (digits of equal width), and shows a missing value as an empty cell, never a zero.
A column is treated as numeric if none of its values is text, whatever they look like: a code made of digits that is stored as text is not a number.

## Page layout

The page follows the order of the reader's questions: one experiment large, then all ten on one scale, then predator against prey, then the numbers, then the meaning of each column and the origin of the data.
Below every figure and the summary table is an SQL query that returns its rows, collapsed by default.
Provenance is on the same page as the data: source, license, the SHA-256 of each file.
The panels are laid out in a responsive grid that fills the width with columns of at least 18 rem and becomes one column on a narrow screen.

## Interaction

Interaction is limited today.
Hovering over a time series shows the values at that time in both of its panels.
Figures are not linked to each other, there is no range selection or filter, and the user cannot rearrange the page.

## Rendering tools

Today a Rust function builds the [Apache ECharts](https://echarts.apache.org) configuration (its `option` object) from the result of an SQL query, and the web component `ds-echarts`, in [`web/components/ds-echarts.ts`](../../crates/ironstar/web/components/ds-echarts.ts), renders it as SVG.
The rules above are therefore ordinary Rust code, written for line charts and scatter plots.

Three extensions are intended, and none is implemented yet: figures specified declaratively in a grammar of graphics such as [Vega-Lite](https://vega.github.io/vega-lite/), linked selections across figures as in [Mosaic](https://github.com/uwdata/mosaic), and GPU rendering for tables of millions of rows, for which SVG is too slow.

[`DESIGN.md`](../../DESIGN.md) has the rules for every page, the places where the pages violate them, and what no test checks.

## References

1. Ware C. *Information Visualization: Perception for Design*. 4th ed. Morgan Kaufmann; 2019. ISBN 9780128128756.
2. Schloss KB. Perceptual and Cognitive Foundations of Information Visualization. *Annual Review of Vision Science*. 2025;11:303–330. <https://doi.org/10.1146/annurev-vision-110323-110009>
3. Tufte ER. *The Visual Display of Quantitative Information*. 2nd ed. Graphics Press; 2001.
