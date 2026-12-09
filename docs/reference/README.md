---
feature_stage: mixed
feature_stage_surfaces:
  - core-language-syntax
  - documented-stdlib
  - pure-core-rust-artifacts
  - reactive-stateful-surfaces
  - rust-interop
  - style-and-modeling-guidance
  - typed-program-references
  - typed-calculation-contracts
---

# Futuruna Language Reference

Complete reference documentation for the Futuruna programming language.

For a runnable introduction, start with the
[guided tutorial](https://futuruna.com/docs/tutorial). The documents below are
the reference to keep beside you while writing programs.

When adapting code from another language, read
[Common mistakes](common-mistakes.md) for comparisons, rule coverage, comments,
effects, interpolation, numeric units, and validation commands.

## One meaning

This reference defines what a Futuruna program means. The interpreter
(`runa file.runa`, `runa call`, `audit`) and compiled code (`runa run`,
`runa build`) implement it and must give the same output, exit status and
errors; the differential gate (`scripts/differential.sh`) runs both on the
differential corpus, generated programs and `examples/` and fails on any
difference or compiled build failure.

## Reading Order

| Document | What it covers | Current stage |
|----------|---------------|---------------|
| [basics.md](basics.md) | Literals, types, operators, control flow, closures | Stable |
| [runes.md](runes.md) | The seven runes (`#` `>` `|` `=` `~` `@` `?`) — all top-level statement forms | Mixed (core syntax Stable; `@ entry` Preview) |
| [stdlib.md](stdlib.md) | Complete standard library (~70 builtins): math, strings, lists, collections, I/O, JSON, HTTP | Stable |
| [streams.md](streams.md) | Reactive streams, subjects, subscriptions, named-scope lifetime ownership, actors, and effects | Stable |
| [rust-compatibility.md](rust-compatibility.md) | Stable pure/core Rust codegen behavior, type mapping, build modes, and stable `runa lib` Rust interop contract | Mixed |
| [style.md](style.md) | Style, legal modeling, and audit workflow guidance | Preview |
| [calculations.md](calculations.md) | Typed calculation contracts and JSON, TOML, and XLSX workflows | Preview |
| [graph.md](graph.md) | `runa graph`: a page of every rule and its calls, a PageRank listing and a code view | Experimental |

Start with **basics.md** for syntax fundamentals, then **runes.md** for the full language. Use **stdlib.md** as a lookup reference. Consult **streams.md** and **rust-compatibility.md** when working with reactive/stateful code, pure/core Rust codegen behavior, or Rust interop. Use **calculations.md** to expose a typed rule as a human- or machine-filled calculation, and **graph.md** to see a whole model and follow its rules through their calls.

To search across an encoded rule model, work through
[Exploring Law with Futuruna](../../examples/danish-income-tax/exploration-workbook.md).
It develops the Experimental first-class `? explore` relation, its resumable
case/mechanism graph stream, result algebra, exact coverage rules and bounded
legal-model audits.

For the broader stage matrix across language/runtime and `runa` command
surfaces, see [../feature-stages.md](../feature-stages.md). The machine-readable
metadata lives in [../feature-stages.json](../feature-stages.json).
