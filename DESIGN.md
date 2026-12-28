---
version: alpha
name: ironstar
description: Plain working pages for tables that somebody else has brought, and for what is computed from them.
omitted:
  - section: colors
    reason: The values are in crates/ironstar/web/styles/look/palette.css.
  - section: typography
    reason: The faces are in crates/ironstar/web/styles/look/faces.css, the sizes in crates/ironstar/web/styles/scale.css.
  - section: spacing
    reason: The values are in crates/ironstar/web/styles/scale.css.
  - section: rounded
    reason: The value is in crates/ironstar/web/styles/scale.css.
  - section: motion
    reason: The value is in crates/ironstar/web/styles/scale.css.
  - section: components
    reason: The parts are in crates/ironstar/web/styles/blocks.css, and crates/ironstar/web/parts.html shows each of them.
---

# The design of ironstar

No value stands here. A value has one home, the CSS file named beside it, because a copy would go stale unseen.

## Overview

People open ironstar to see what a table holds and where it comes from, or to start a computation and follow it.
The data belong to whoever runs it, so the page is plain and the data stand out.
That means a quiet surface, one typeface, thin lines, few colors.

When two rules here disagree, the one that comes first in this order counts.
The page is true about the data, then true about what is happening, then usable by everybody, then handsome.

### A page shows what the server knows

The server writes every page and every change to it. The browser shows them, and of its own it keeps only what somebody is typing or has chosen.

- What is done is shown as done only when the event is stored.
- Until then a small ring beside the control says that something is under way.
- A link is a link, a form is a form, and a button is a button.
- So the keyboard, the way back and a reader of the screen work without help from us.
- When something changes, the server sends the whole part again.
- No part of a page works out a new state by itself.
- A page that is opened again looks the same. What it shows does not depend on how the reader came.

### A part draws one type

A part that shows something of the domain draws one type of it, and every variant of that type has a form of its own.
A run, for example, waits, runs, stops after this attempt, has finished with a number or with a table, has failed, or was stopped.
One `match` names them all and gives each its words and its controls.
A new variant does not compile before somebody has decided how it looks.
What can be done stands with the variant that allows it, so no button is shown that can only be refused.

## Colors

Values: `@crates/ironstar/web/styles/look/palette.css`. Each is a pair for the light and the dark appearance, and the reader's system chooses.

- **Blue, `--color-link`**, is what can be pressed or followed: a link, a button, a ticked box.
- **Green, `--color-here`**, is where the reader is: the control with the focus, the box that names a chosen bar.
- **`--color-text`** is what is said; **`--color-text-muted`** is what is said about it: a unit, an entry that is done.
- **`--color-caution`** is for what has failed, beside the word that says so, **`--color-warning`** for a warning. Neither marks an ordinary state.
- **`--color-surface-alt`** lifts what appeared while the page was open; **`--color-separator`** draws thin lines.

A state is said by a word, such as "runs" or "stopped", and never by a color alone.
Text keeps a contrast of 4.5 to 1 or more on both surfaces, and the border of a field 3 to 1.

An application with a look of its own changes `@crates/ironstar/web/styles/tokens.css` and nothing else.
The names stay, because they say what a color means and not which one it is.
Its own mark takes the place of the files in `@crates/ironstar/web/mark`, under the same names.

## Typography

Faces: `@crates/ironstar/web/styles/look/faces.css`. Sizes: `@crates/ironstar/web/styles/scale.css`.

- **`--font-body`**, New Computer Modern Sans, sets everything that is read or pressed.
- **`--font-code`**, New Computer Modern Mono, sets what is copied letter by letter: a checksum, a person's number, a setting.

The text is there at once in the reader's own typeface, and changes when the files have come.
The files have all characters of the typefaces, since nobody knows which ones other people's data need.

There are four sizes: `--text-title` for the page, `--text-heading` for a subject on it, `--text-body`, and `--text-small` for a control in a row.
The typeface has small letters, so its body is set at 18 pixels. Nothing that has to be read is smaller than `--text-small`, except the labels of a chart.
Headings are in sentence case.

## Layout

Spaces: `@crates/ironstar/web/styles/scale.css`.

- `--space-tight` within a control, `--space-near` between things that belong together, `--space-apart` between things that do not, `--space-section` before a new subject.
- The column is at most `--measure` wide.
- On a phone it takes the whole width, rows wrap, and the page never scrolls sideways.

`@crates/ironstar/web/styles/main.css` lists the layers, and each has one task:

- **openprops**: the steps that `scale.css` chooses from. No other sheet should invent a step.
- **theme**: `tokens.css` with the colors and faces, `scale.css`, and `page.css`, which says how the elements of HTML look without a class
- **compositions**: how things are arranged, never how they look: `center` (the column), `stack` (below each other), `cluster` (in a row that wraps)
- **blocks**: how one part looks, never where it stands

Most of a page does without a class. Make a new class only for a part with a meaning that no element of HTML has.
A page has no `style` attribute, except to hide what a script will show and to give a chart its height.

## Elevation & Depth

There is one level. Nothing has a shadow, and a list, a form or a section has no frame: the space around it says that it belongs together.
Only a group of choices has a thin one.
Only what appeared while the page was open stands on `--color-surface-alt`.

## Shapes

One corner, `--radius`, for what can be pressed or filled in.
One line, `--line`, between the rows of a table or a list; `--line-strong` under a table's head and around a field, where the line must be found.
A strong rule at the left marks what appeared while the page was open: red for a failure, green for what was chosen.

## Motion

A button answers within `--time-answer`. While a request is under way, a small ring turns beside the control that sent it.
The ring is all that moves, and it stands still for a reader who has asked for less motion.

## Data

- The head of a column has its unit, and an axis of a chart has its name and its unit.
- A unit that is not known is left out, and never guessed from another table.
- Columns of different units in one chart say their unit beside their own name. Their axis has none.
- Numbers stand to the right with digits of one width, to be compared down the column.
- Words stand to the left.
- Where data come from, their license and whom to ask stand on the page beside them, not behind a link.
- A computed table says what computed it, and what of that is the worker's own word.
- A missing value is an empty place, and never a zero.
- A table that shows a part of its rows says how many there are.
- The bars of a chart have the colors of its library, ECharts, which are made to be told apart.
- A name beside the thing is better than a legend.
- A chart has no decoration: no shadow, no depth, no picture. Lines of help are fainter than the data.

## Voice

- Words are plain, and sentences are short.
- A button says what happens: "Add", "Compute", "End it". It does not say "OK" or "Submit".
- The title of a page, in the tab and in the history, says what its heading says.
- A refusal says in the words of the domain what was in the way.
- It never shows a number of HTTP or the name of an error.
- The notice hears only that something was refused, so it says that nothing was changed.
- An empty page says what is missing and what brings it.
- It may say, for example: "No data may be used yet, so no run can start."
- A failure says what was not done and what to do now.
- What was typed stays in its field until the server has taken it.
- What cannot be undone, and not simply entered again, says so beside its button.

## Components

`@crates/ironstar/web/parts.html` shows every part in every state. The parts are in `@crates/ironstar/web/styles/blocks.css`, or, where an element of HTML is enough, in `@crates/ironstar/web/styles/page.css`.

- **`button filled`**: what the page is for, such as starting a run. A form has at most one.
- **`button outlined`**: everything else that can be pressed; `small` in a row of a list
- **`field`**: a label with its box below it
- **table**: ruled between rows only; its first column names the row, and `number` sets a column of numbers to the right
- **list, `ul` with `stack`**: rows with a thin line between them, each a `cluster` of words and its controls
- **`notice`**: a request that failed, at the upper edge of the page, whichever control sent it
- **`selection-feedback`**: the bar of a chart that the reader has pressed, in words
- **`spinner`**: a request that is under way

The label of a field contains the box, so that pressing the words reaches it.
The words never stand inside the box, where they would vanish when one begins to write.

How they answer:

- **Under the pointer** a filled button turns a little darker, or lighter on a dark page.
- An outlined button gets a ground there.
- **With the focus** every control and every link has the same green outline, a little apart from its edge.
- **Out of use** a control is gray and says beside it why.

A button keeps its place and its size under the pointer, and what a page has to say can be read without one.
On a button or a link the outline shows for the keyboard only, in a field always, and no sheet takes it away.

## Do's and Don'ts

- Do show a new part, in all its states, in `parts.html` before a page uses it.
- Do test both appearances, a narrow window and the keyboard.
- Do write a color, a size or a space by its name.
- Do mend the scale or the part if no name fits.
- Do let a page work without a class before you give it one.
- Do not put a frame around everything. When a hundred things have a box, a box means nothing.
- Do not use a gradient, a glow or a shadow.
- Do not use an icon where a word would do.
- Do not make the reader hover to learn something.
