# Files from others

ironstar is under the Apache License 2.0, in `LICENSE`.
These files come from other projects, in whole or in part, and keep the license they came with.

| Files | From | License |
|---|---|---|
| `crates/ironstar/web/vendor/datastar.js` | [Datastar](https://github.com/starfederation/datastar), the release in `datastar.json`, without the last line, which names a source map | MIT |
| `crates/ironstar/web/components/ds-echarts.ts`, in part | a fork of [Northstar](https://github.com/zangster300/northstar) | MIT |
| `packages/docs/src/grammars/just.tmLanguage.json` | [vscode-just](https://github.com/nefrob/vscode-just) | MIT |
| `crates/ironstar-workflow/src/store.rs`, `src/workflows_migration.sql` and `tests/duroxide.rs` of the same crate, and the tables of the workflows in `crates/ironstar/tests/all/kept_file.sql`, in part | [duroxide](https://github.com/microsoft/duroxide) 0.2.1 | MIT |
| `crates/ironstar-event-store/src/events_migration.sql` and the tables of the log in `crates/ironstar/tests/all/kept_file.sql`, in part | [fstore-sql](https://github.com/fraktalio/fstore-sql) | Apache License 2.0 |
| `modules/prose-gate/styles/Prose/*.yml` and `styles/STE/*.yml` there, changed | [vale-llm-slop](https://github.com/Syntaf/vale-llm-slop) | MIT |
| `modules/prose-gate/styles/ai-tells/*.yml`, changed | [vale-ai-tells](https://github.com/tbhb/vale-ai-tells) | MIT |
| `crates/ironstar/web/styles/look/fonts/*.woff2` | [New Computer Modern](https://ctan.org/pkg/newcomputermodern) by Antonis Tsolomitis: the same characters, in another container | GUST Font License |
| `crates/ironstar/datasets/chemostat/*.csv` | [Time series of long-term experimental predator-prey cycles](https://doi.org/10.6084/m9.figshare.10045976.v1) by Blasius, Fussmann, Gaedke and Weithoff, unchanged | CC BY 4.0 |
| `crates/ironstar/datasets/algae_pairs/*.csv` | [Data of Narwani and others, 2017](https://doi.org/10.5061/dryad.2959s), two files of the archive at [Zenodo](https://zenodo.org/records/4992336), unchanged | CC0 1.0 |
| `crates/ironstar/datasets/disturbances/disturbance_treatments.csv` | [Data of Karakoç and others, 2017](https://doi.org/10.5061/dryad.1gq66), unchanged | CC0 1.0 |
| `.github/CODE_OF_CONDUCT.md` | [Contributor Covenant](https://www.contributor-covenant.org) 2.1, named in the file | CC BY 4.0 |

The site that `nix build .#ironstar-book` makes from the documentation also gives out these files, which are not in this repository but come from the packages of nixpkgs that build the site:

| Files | From | License |
|---|---|---|
| the scripts and style sheets of the pages | [mdBook](https://github.com/rust-lang/mdBook) | Mozilla Public License 2.0 |
| `highlight.js` | [highlight.js](https://github.com/highlightjs/highlight.js) | BSD 3-Clause |
| `elasticlunr.min.js` | [elasticlunr](https://github.com/weixsong/elasticlunr.js) | MIT |
| `mark.min.js` | [mark.js](https://github.com/julmot/mark.js) | MIT |
| `clipboard.min.js` | [clipboard.js](https://github.com/zenorocha/clipboard.js) | MIT |
| `mermaid.min.js` | [Mermaid](https://github.com/mermaid-js/mermaid), with [DOMPurify](https://github.com/cure53/DOMPurify) in it | MIT; DOMPurify under Apache License 2.0 or Mozilla Public License 2.0 |
| the icons in the pages | [Font Awesome Free](https://fontawesome.com/license/free) | CC BY 4.0 |

## Datastar

```text
Copyright © Star Federation

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
```

## New Computer Modern

```text
% This is version 1.0, dated 22 June 2009, of the GUST Font License.
% (GUST is the Polish TeX Users Group, http://www.gust.org.pl)
%
% For the most recent version of this license see
% http://www.gust.org.pl/fonts/licenses/GUST-FONT-LICENSE.txt
% or
% http://tug.org/fonts/licenses/GUST-FONT-LICENSE.txt
%
% This work may be distributed and/or modified under the conditions
% of the LaTeX Project Public License, either version 1.3c of this
% license or (at your option) any later version.
%
% Please also observe the following clause:
% 1) it is requested, but not legally required, that derived works be
%    distributed only after changing the names of the fonts comprising this
%    work and given in an accompanying "manifest", and that the
%    files comprising the Work, as listed in the manifest, also be given
%    new names. Any exceptions to this request are also given in the
%    manifest.
%
%    We recommend the manifest be given in a separate file named
%    MANIFEST-<fontid>.txt, where <fontid> is some unique identification
%    of the font family. If a separate "readme" file accompanies the Work,
%    we recommend a name of the form README-<fontid>.txt.
%
% The latest version of the LaTeX Project Public License is in
% http://www.latex-project.org/lppl.txt and version 1.3c or later
% is part of all distributions of LaTeX version 2006/05/20 or later.
```

## Northstar

```text
Copyright (c) 2025 Nicholas Zanghi

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## duroxide

```text
Copyright (c) Microsoft Corporation. All Rights Reserved.

MIT License

Permission is hereby granted, free of charge, to any person obtaining a copy of
this software and associated documentation files (the Software), to deal in the
Software without restriction, including without limitation the rights to use,
copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the
Software, and to permit persons to whom the Software is furnished to do so,
subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED *AS IS*, WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS
FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR
COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER
IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN
CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
```

## fstore-sql

The two scripts were changed: they are for SQLite, and have the columns that ironstar needs.
The whole Apache License 2.0 is in `LICENSE`.

```text
Copyright 2023 Fraktalio D.O.O. All rights reserved.

Licensed under the Apache License, Version 2.0 (the "License"); you may not use this file except in compliance with the
License. You may obtain a copy of the License at

    http://www.apache.org/licenses/LICENSE-2.0

Unless required by applicable law or agreed to in writing, software distributed under the License is distributed on an "
AS IS" BASIS, WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied. See the License for the specific
language governing permissions and limitations under the License.
```

## vscode-just

```text
MIT License

Copyright (c) 2024 Robert Neff

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

```

## vale-llm-slop

```text
MIT License

Copyright (c) 2026 Grant Mercer

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

---

ASD-STE100 Simplified Technical English is a specification of ASD (AeroSpace,
Security and Defence Industries Association of Europe). This project is not
affiliated with or endorsed by ASD, and does not reproduce the ASD-STE100
Dictionary. See docs/ste-dictionary.md.
```

## vale-ai-tells

```text
MIT License

Copyright (c) 2025-2026 Tony Burns

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
