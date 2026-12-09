---
feature_stage: experimental
feature_stage_surfaces:
  - program-graph-export
---

# Seeing a Model with `runa graph`

`runa graph DIR` draws every rule of a model and how the rules call each
other. It writes one HTML page that loads nothing else: open it in a browser,
send it to a colleague, or put it on a website.

[![The Danish income tax model drawn by runa graph](https://futuruna.com/runa-graph.png)](https://futuruna.com/graph/danish-income-tax.html)

The picture above is the Danish income tax model in
`examples/danish-income-tax`: 7,493 rules, 99 functions, 392 rule scopes and
32 values, with 13,128 call links between them.
[Open it](https://futuruna.com/graph/danish-income-tax.html) to explore it.

`runa graph` is Experimental: the page, the JSON and the way files are
grouped may still change.

## Quick start

```bash
runa graph examples/danish-income-tax --output graph.html
```

`DIR` is a directory; every `.runa` file under it is read. `runa graph`
parses the files and evaluates nothing, so it is safe to run on a model you
have not read yet. Without `--output` the page is written to standard output.

## Reading the page

**The circle.** Every rule, function, rule scope (`# Name(...) { ... }`) and
value read by one of them (`= name = ...`) is a mark on the rim. Marks are
grouped by law, then by file, then in source order. A line runs from each
declaration to every declaration it calls; lines between the same files and
laws are bundled together, so the thick strands show which laws lean on which.
Each line has the colour of the caller's law.

**Hover** over a mark to see its name, where it is written, and how many
declarations it calls and is called by. **Click** it to fix it: what it calls
is drawn in yellow, what calls it in blue.

**The code view.** A fixed mark opens its source beside the circle: every
clause of the rule, with line numbers, and the law text quoted above its
`@ section`. Every name of another declaration in the code is a link. Follow
the links down to the helpers a rule uses and back up to the calculations
that use it; ← and → (or Alt+← and Alt+→) step back and forward through the
declarations visited, and Esc closes the view.

**Controls.**

| Control | What it does |
|---|---|
| View | *by law*: the circle above. *depth from entries*: the calculation entries (`@ entry`) on the rim and every other declaration inwards by the fewest calls from an entry. Declarations no entry reaches are not drawn in this view. |
| Links | All call links, only those between files, or only those between laws. |
| Model code | Shows the `model` group (see [Grouping](#grouping)); it is hidden at first. |
| Bundling | How tightly lines follow the group structure, from straight lines to tight bundles. |
| Opacity | How bright the lines are. |
| Find | Jumps to a declaration by name. |
| Save PNG | Saves the circle as it is drawn. |

**The PageRank listing** under the circle ranks the declarations by
[PageRank](https://en.wikipedia.org/wiki/PageRank) over the calls: each
declaration passes its rank on to what it calls, so the rules the most of the
model rests on come first. The ranks are computed over the whole model. The
listing can be narrowed to one law, or to the declarations no entry reaches.
Its *Depth* column is the fewest calls from an entry. Click a row to show the
declaration in the circle and its code.

## What counts as a call

A declaration calls another when it reads that declaration's name from
outside itself, in a clause body, a condition after `under`, an exception's
value or condition, or anywhere in a function body. A name is not a call when
a parameter, a rule head argument, a lambda parameter, a match pattern or a
local binding of the same name hides it, and an exception's label is never
one. A rule scope is one mark: its members' calls are its calls, and the
members do not call each other through it.

Names are resolved by name alone, as a program's flat imports merge them. A
name declared in more than one file is one mark, placed in the first file, and
the page and the JSON report it.

A value is a mark only when a rule, function or scope reads it, directly or
through other values. The sources and metadata a model keeps for its
`@ meta` annotations are values nothing reads, so they stay out.

## Grouping

A file directly under `DIR` belongs to the group named by its file name up to
the first `-`, `.` or `_`: `ligningsloven-par9a-rejser.entry.runa` and
`ligningsloven_fradrag.runa` are both `ligningsloven`. A file in a
subdirectory belongs to the group named by its first directory. Two options
change this:

- `--group 'PATTERN=GROUP'` puts the files whose path matches `PATTERN` in
  `GROUP`. The first matching `--group` wins.
- `--model PATTERN` puts the matching files in a group called `model`: the
  model's own helpers and metadata rather than law. The page hides it until
  *Model code* is ticked, so the circle and the ranking show the law.

In a pattern, `*` matches any run of characters, `/` included; the pattern is
matched against the path relative to `DIR`. The Danish income tax page is
drawn with:

```bash
runa graph examples/danish-income-tax --output graph.html \
  --group 'kapitel-*=personskatteloven' \
  --model 'pengebeloeb*' --model 'kalenderdato*' --model 'metadata*' \
  --model 'delte*' --model 'source*'
```

## Choosing files

Scenario, audit and explore files (`*.scenario.runa`, `*.audit.runa`,
`*.explore.runa`) test or explore a model rather than state it, so they are
left out. `--all` includes them. `--only FRAGMENT` keeps only the files whose
path relative to `DIR` contains `FRAGMENT`; it may be given more than once.
Calls into files left out are dropped.

## The JSON

`runa graph --json DIR` writes the page's data instead (schema
`futuruna.graph.v1`):

| Field | Contents |
|---|---|
| `counts` | Groups, files, nodes, rules, functions, scopes, values, call links (`edges`), names declared in several files, skipped files. |
| `groups` | Group names; `model_group` is the index of `model`, or `null`. |
| `files` | Each file's `path` relative to `DIR`, its `group`, and its `source` text. |
| `nodes` | Each declaration's `name`, `kind` (`rule`, `function`, `scope` or `value`), `file`, first `line`, line `ranges` (one per clause, adjacent ones merged), `section`, `entry` (whether it is an `@ entry`) and `pagerank` (all ranks sum to 1). |
| `edges` | `[caller, callee]` pairs of node indices; a call is listed once. |
| `shared_names` | Names declared in more than one file. |
| `diagnostics` | Files that could not be read or parsed, and why. |

A file that cannot be parsed is reported and skipped; the command then exits
with status 1 after writing the rest.

## Limits

- A link shows that one declaration reads another, not under which condition
  or with which priority. All clauses of a rule are one mark.
- A variable bound inside a pattern in a rule head, such as `x` in
  `f(Some(x))`, is not recognised as local; if it has the name of a
  declaration, a link is drawn that the program does not make.
- Fields of a calculation's input (`@ field`) are not marks: reading
  `input.amount` is a field access, not a call.
- The page embeds the source of every file, so a large model makes a large
  page: the Danish income tax page is about 10 MB.
