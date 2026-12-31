# prose-gate

`prose-gate` refuses a commit whose new or changed prose breaks one of the project's rules for writing.
It reads Markdown, the comments in code and the commit's message, and judges only the lines that the commit adds or changes.
[Vale](https://vale.sh) finds the phrases, with the rules `Slop` and `STE` of [vale-llm-slop](https://github.com/Syntaf/vale-llm-slop), those of [vale-ai-tells](https://github.com/tbhb/vale-ai-tells) and those in `styles/`: some of the first two in a changed form, and four more.
Such rules find phrases; they do not find a text that is unclear.

`rules.ini` is one list for every project that imports the module. It names each rule on a line of its own, as `error`, which stops the commit, as `warning`, which only shows the finding, or as `NO` with the reason above it; the check `prose-gate` fails when a rule is missing.

A project switches it on by importing `flakeModules.prose-gate` and, beside it, the `flakeModule` of git-hooks.nix.
Where the project lies inside a larger repository, `prose-gate.projectHas` names a path that only the project's top directory holds, so that the files of others are not judged by its hook.
A hook only warns early, and whoever commits can leave it out. `prose-gate --commit <commit>` judges one commit, for the place where changes are accepted.

Where a finding is right, reword the sentence.
Where a rule is wrong, change it for everybody: a file of the same name below `styles/` takes its place, with a line in `prose_gate_test.py` for what it found wrongly.
Where a rule does not suit one project, that project sets it otherwise in `.prose-rules`, with a line `RULE | error, warning, NO or max NUMBER | REASON`.
Where the rule is right and the word is all the same the exact one, add a line `PATH | RULE | PHRASE | REASON` to `.prose-exceptions` at the project's top.
Files that `.gitattributes` marks `linguist-generated` or `linguist-vendored` are not judged, nor those with `-prose-gate`, for old notes that nobody rewrites.
