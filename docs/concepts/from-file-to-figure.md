# From file to figure

A published file becomes a figure in six steps, and at each one ironstar either keeps what is known about the data or refuses to go on.
The example is the first dataset that comes with ironstar: algae and the rotifers that eat them, counted about once a day in ten vessels.

1. **The files.** Ten text files, as their authors published them, with the origin, the license and the SHA-256 of each. A file that differs from its checksum is refused.
2. **The description.** It names each column with its kind, its unit and its meaning. "No unit" is a valid answer; no answer is not, and the dataset is refused.
3. **The check.** The dataset is accepted as a whole or refused with the reason: a fact is lacking, a line cannot be read, or two rows have the same key.
4. **The table.** The rows become version 1 of a table, which is never changed afterwards. Only when an event in the log names it can a query read it.
5. **The query.** Figures and tables are answers to SQL. A query names the dataset and reads its newest version.
6. **The figure.** The page draws the answer. The name and the unit of each axis come from the description, and the query stands below the figure.

[Getting started](../guides/getting-started.md#code-walkthrough-the-dataset) follows the same six steps through the code.

## What happens if …

| What happens if | What ironstar does |
|---|---|
| a column has no unit | It refuses the dataset and names the column: "not known: unit of algae". A version accepted earlier stays. |
| two rows have the same key | It refuses the dataset. This happened with the third dataset, whose published file has 18 keys twice; it is accepted with a correction that its page states. |
| the server is killed while the table is written | No query sees the table. The next start finds it, compares its rows and goes on. |
| the rows or their description change | They become version 2, and version 1 stays with everything computed from it. |

## The pages of this part

- [Loading a table](../guides/loading-a-table.md): a dataset of your own, from a CSV file. There is no page to upload one.
- [Analysis programs](../guides/analysis-programs.md): a program of your own reads a table and returns a new one, which goes the same way.
- [Charts and tables](data-presentation.md): how the figures are designed, and why.
- [Included datasets](../reference/datasets.md): the three that come with ironstar, with sources and licenses.
