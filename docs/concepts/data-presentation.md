# Data presentation

A reader of a page compares: this vessel with that one, prey with predator, a value with its neighbor.
Human vision makes some comparisons exactly and others badly, and which is which has been measured [[1,2]](#references).
Position along a common scale is judged most exactly; length, slope, area, lightness and hue follow in about that order.
So the design of a figure, a table or a whole page begins with the one comparison the reader has to make, and gives it the best channel that is free.

The dashboard at `/dashboard` is the worked example.
It shows one of the three bundled datasets, algae and the rotifers that eat them in ten chemostats ([Datasets](../reference/datasets.md)), and most rules below name the function that keeps them.
The files are [`dashboard.rs`](../../crates/ironstar/src/presentation/dashboard.rs) and [`plot.rs`](../../crates/ironstar/src/presentation/plot.rs) in `crates/ironstar/src/presentation/`.

## Figures

**What is compared shares a scale.**
The ten experiments stand beside each other as small multiples [[3]](#references), one small figure each.
`common_ends` computes one end for each axis from all ten answers, and every axis begins at zero, so a taller curve in one panel means a higher density than in the next.
The longest experiment is also drawn large, with ends of its own, because there its own course is the subject; it says so by standing apart.

**Densities over five powers of ten need a logarithmic scale.**
On `/dashboard/pairs` the eight algae differ by more than a thousandfold, and on a scale from zero the rarer one of a pair would lie on the axis.
`Bundles` draws all 36 small figures between the same powers of ten.
A logarithmic scale has no zero, so a zero breaks the line and leaves a short stroke at the foot of the figure, as a missing count does; at the pointer the figure says "0" or "no count".
The figures form a triangle, a row and a column for each species, so a reader follows one species through all its partners; its bottles alone stand at the corner where its row meets its column.
The comparison the page is about, with company or alone, does not need a second look elsewhere: each pair also has one pale line for each species, the median of its bottles alone, computed in the query that the page shows.

**What was done stands where its effect is seen.**
On `/dashboard/disturbed` the days of the stronger dilution are shaded in the figure, and its heading says how strong it was, both read from the table.

**Two units are two scales.**
Algae are counted in 10⁶ cells/ml and rotifers in animals/ml.
Two scales on one plot invite the reader to compare heights that mean nothing, so `Lines` gives each column a grid of its own, one below the other over a single time axis:

```rust
/// One line for each value column, below each other in a grid of its own, because two units are
/// two scales. The horizontal axis is common to all.
pub struct Lines<'a> {
    pub layout: &'a Layout,
    pub ends: &'a Ends,
}
```

**A missing value stays missing.**
A line that runs straight across a gap states measurements that nobody made.
`broken_at_gaps` breaks the line at a missing value and where the step in time is more than three times the usual one, and every measured value has a small dot.

**An axis has a name and a unit, from one place.**
`named` takes both from the dataset's description, the same one that ingestion validated, so a figure cannot show a column whose unit is unknown under a unit that somebody typed into the plot.
The large figure of `/dashboard/pairs` and those of `/dashboard/disturbed` name their axes in words, "Cells per ml"; there a test compares the words with the units of the description.

**Color is never the only cue.**
The two line colors differ also for readers who confuse red and green, and keep a contrast of 3 to 1 on a light and on a dark page; the name of each upright axis says the same without color.
The points of the third section, rotifers against algae, are gray and half transparent, so that where samples lie on each other the cloud is darker.

**A figure has words.**
`in_words` writes for each figure what is drawn, of how many rows, and the range of each column, for a reader who does not see it.

## Tables

A table serves where exact values are looked up; the dashboard has one of data, a summary row for each experiment, and below it one of what each column means.
`table` in [`runs.rs`](../../crates/ironstar/src/presentation/runs.rs) puts the unit into the column head, aligns numbers on the right with digits of equal width, and leaves a missing value as an empty cell, never a zero.
A column counts as numeric by the type of its values and not by their look: a code made of digits is text.

## Page layout

The order of the page is the order of the questions: one experiment large, then all ten on one scale, then predator against prey, then the numbers, then what each column means and where the data come from.
Under every figure and the table stands the SQL it was drawn from, folded away until asked for.
Provenance stands on the same page as the data: source, license, the SHA-256 of each file.
The panels are a grid that fills the width with columns of at least 18 rem and becomes one column on a narrow screen.

## Interaction

There is little today.
Pointing at a figure over time shows the values at that time for both of its grids.
Nothing links two figures, selects a range or filters, and the reader cannot arrange the page.

## Rendering tools

Today a Rust function builds the drawing instructions of [Apache ECharts](https://echarts.apache.org) from the answer of an SQL query, and the web component `ds-echarts`, in [`web/components/ds-echarts.ts`](../../crates/ironstar/web/components/ds-echarts.ts), draws them as SVG.
The rules above are therefore ordinary Rust, written for lines and for points.

A declarative grammar such as [Vega-Lite](https://vega.github.io/vega-lite/) would state them as data.
A figure there is a mark with a mapping of columns to channels, and "ten panels, one for each experiment, on a shared scale" is one declaration, where ironstar now has `common_ends` and a loop.

Linked views such as those of [Mosaic](https://github.com/uwdata/mosaic) would give the interaction: a range brushed in one figure becomes a condition in the queries of the others.
For this dashboard that means marking forty days in one experiment and seeing the same samples light up among the points.

Rendering on the GPU is for the case that the bundled data are not.
SVG keeps an element for every mark, which is comfortable for the few thousand rows here and fails for millions.
A shader, written in [WGSL](https://www.w3.org/TR/WGSL/) and run through [wgpu](https://github.com/gfx-rs/wgpu), computes the position and color of each mark on the graphics card, so a large table can be drawn, and drawn again while the reader brushes, without a pause that breaks the comparison.
All three are intended; no line of ironstar uses them yet.

[`DESIGN.md`](../../DESIGN.md) has the rules for every page, the places where the pages break them, and what no test checks.

## References

1. Ware C. *Information Visualization: Perception for Design*. 4th ed. Morgan Kaufmann; 2019. ISBN 9780128128756.
2. Schloss KB. Perceptual and Cognitive Foundations of Information Visualization. *Annual Review of Vision Science*. 2025;11:303–330. <https://doi.org/10.1146/annurev-vision-110323-110009>
3. Tufte ER. *The Visual Display of Quantitative Information*. 2nd ed. Graphics Press; 2001.
