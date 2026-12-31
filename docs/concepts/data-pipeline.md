# Data pipeline

A source file becomes a figure in six steps, and at each step ironstar either preserves what is known about the data or stops with an error.
The example is the first dataset that comes with ironstar: algae and the rotifers that eat them, counted about once a day in ten chemostats.

1. **The files.** Ten text files, as their authors released them, with the origin, the license and the SHA-256 of each. A file that does not match its checksum is rejected.
2. **The description.** This metadata states the kind (such as whole number, decimal number or text), the unit and the meaning of each column. "No unit" is a valid entry; a missing entry is not, and the dataset is rejected.
3. **Validation.** The dataset is accepted as a whole or rejected with the reason: missing metadata, a line that cannot be parsed, or two rows with the same key.
4. **The table.** The rows become version 1 of the dataset, stored as an immutable table. Queries can read the table only after an event in the event log has published it.
5. **The query.** Figures and tables show the results of SQL queries. A query names the dataset and reads its newest version.
6. **The figure.** The page plots the query result. The name and the unit of each axis come from the description, and the query is shown below the figure.

[Getting started](../guides/getting-started.md#code-walkthrough-the-dataset) follows the same six steps through the code.

## What happens if …

| What happens if | What ironstar does |
|---|---|
| the unit of a column is not stated | It rejects the dataset and names the column: "not known: unit of algae". A version accepted earlier is unaffected. |
| two rows have the same key | It rejects the dataset. This happened with the third dataset, whose source file has 18 duplicate keys; it is accepted with a correction that its page states. |
| the server is killed while the table is written | No query sees the table. The next start finds it, compares its rows and resumes the ingestion. |
| the rows or their description change | They become version 2, and version 1 is preserved with everything computed from it. |

## Related pages

- [Loading data](../guides/loading-data.md): how to ingest your own dataset from a CSV file. There is no page to upload one.
- [Analysis programs](../guides/analysis-programs.md): your own program reads a table and returns a new one, which is stored in the same way.
- [Charts and tables](charts-and-tables.md): how the figures are designed, and why.
- [Example datasets](../reference/datasets.md): the three that come with ironstar, with sources and licenses.
