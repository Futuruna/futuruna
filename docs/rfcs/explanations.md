# Explanations of calculation results

Status: Experimental (`runa call --explain`, Futuruna 0.4.0).

This RFC was written for the `--@` comment directives (`--@label`,
`--@begin`/`--@end`, `--@cite`). They were replaced by the annotations of
[One annotation system](one-annotation-system.md); the examples and rules
below are updated to that syntax (`@ section`, `@ quote`, `@ cite`), and the
Problem section still describes the model as it was.

## Problem

An auditor reading a Futuruna result, or a backend storing it, must be able
to see for any amount which rule produced it, which exception applied, which
paragraph of the law that rule implements, and the law's own words. Before
this change the link from a rule to its law text existed only in the source:
a law section is an anchor `--@label:<section>::meta:<binding>--` followed by
a `----` quote block (`[sources/<file>]` lines and verbatim law text), and the
rules between `--@begin:<section>--` and `--@end:<section>--` implement it. A
section usually quotes several paragraphs, so "the section" is too coarse to
cite.

## What an explanation is

`runa call --explain` adds an `explanation` to every case result:

- `values`: every leaf of the result (a number, string, Bool, or the tag of a
  variant without fields) by its output path, in the path syntax of needs
  (`outcome.statement.excess_levy_ore`, `accounts[1].kind.$variant`). Each
  says what produced it (`by`): a rule clause, the input unchanged (with its
  input path), a computation outside any rule, or a constant of the model;
  and what it was computed from (`from`): the nearest rules and inputs
  behind it, each with its value.
- A rule clause names the rule, its RuleScope, whether its default or one of
  its exceptions applied (with the exception's label), its `file:line`, the
  law section around it, and the paragraphs it cites with their quoted text
  and the act of the document they are quoted from (`act`: `title`,
  `identifier`, `url`, read from the document's header as in
  [Calculation needs](calculation-needs.md)).
- `because` (on a value a rule clause produced): what decided that this
  clause applied. Rule dispatch tries clauses in priority order; the guards
  it evaluated until the clause applied (the clause's own guard, and the
  guards of the clauses above it that did not hold) are values like any
  other, and `because` lists the rules and inputs they were computed from,
  each with its value. `deposit_room_ore = 0` by the exception `closed` is
  there because the account's ending (its date and cause) made `closed`
  true.
- `sections`: each section an explained clause sits in, by name, with the
  location of its `@ section` line, the files of its quoted documents
  (`sources`), each quoted document's binding, file and role (`documents`),
  its attachments (the roles of its quotes and its `@ meta` values:
  `Source`, `Guidance`, `Assumption`, ...), the whole quote (its `@ quote`
  blocks in order, each document's text after a `[<file>]` line) and, when
  an amending act quoted in the section amends a quoted base passage,
  `superseded`.
- Assumptions are not in the explanation. Since Futuruna 0.4.1 every case of
  `runa call`, explained or not, carries `assumptions` beside its `result`
  (in `Complete` for a partial call): the `Assumption` attachments of the
  rule clauses that fired, of their sections, and of the entry and its
  section, each once, in the order the model writes them
  ([Assumptions](../reference/calculations.md#assumptions)). Both read the
  one table of the clauses that fired in the case, which every case records
  without tracing values; the explanation's rule nodes name its clauses. Only
  rule clauses count: a function runs whenever it is called, so a section of
  functions says nothing about which law applied. A model attaches an
  assumption to the rules that apply only when it matters (the exception of
  a closing, the rule that reads a transfer statement), with `@ meta` on the
  clause it qualifies, and need not list assumptions in its result type.
- `--explain=full` adds `derivation`: every rule node a reported value was
  computed from, by node number, each with its own clause, contributors and
  `because`. The default reports at most 32 direct contributors per value
  and counts the rest in `from_omitted`, and at most 32 `because` entries.

`runa schema --format explanation` prints the JSON Schema. `--partial
--explain` explains every `Complete` result; a `Needs` result has nothing to
explain. `--explain` writes JSON only and is refused with `--partial=check`.

## Mechanism: traced values and a provenance graph

Provenance lives on values, not on a trace of the evaluation. While an
explained case runs, a value that came from the input or from a rule clause
is a `Value::Traced`: the plain value and a node of the case's provenance
graph.

- Decoding tags every input leaf with an `Input` node holding its path.
- When a rule clause returns, every leaf of its value becomes a `Rule` node
  naming the clause, linked to the node the leaf had inside the clause.
- An operator or builtin over traced operands gives a `Computed` node over
  theirs. An identity operation (`x + 0`, `x * 1`) passes its operand's node
  through, so a value moved by arithmetic that changes nothing keeps its
  origin. Builtins that only move values (`map`, `filter`, `foldl`'s
  accumulator, `head`, `pair`) keep the elements' traces; builtins that read
  values (`sum_list`, `max_int`, `day_of_year`) compute from all of them.
- A clause that returns a single value claims it, even when the value is an
  input or another rule's result passed on unchanged: the auditor sees the
  rule that decided the amount, with the input or the inner rule in `from`. A
  clause that returns a record or a list claims only the members it computed;
  a member it passes on from the input or another rule keeps that origin, so
  an input carried into the result is reported with its input path.
- Nodes are interned per case: the same computation from the same nodes is
  one node, so a fold over many items, or a rule called many times with the
  same arguments, adds no node beyond the first.

The alternative, recording an execution trace and slicing it afterwards,
needs the whole trace in memory and a separate dependency analysis; tagging
values gives the dependency directly and costs memory only for distinct
provenance.

### Never changing a result

Every site that decides on a value reads it untraced: `if` and `match`
conditions, rule guards, patterns that are not plain variables, builtins that
read a scalar, predicate callbacks. Equality, hashing, ordering and display
see through a trace. A traced value therefore computes exactly what the
plain value computes, and the encoded result is the same with and without
`--explain`; tests compare the two byte for byte on the tax engine's cases
and interviews.

A rule guard's value is read untraced too, but before it is read its trace
is recorded beside the dispatch that evaluated it: each dispatch keeps the
nodes of the guard values it read, and the clause that applies gets them as
its node's `because`. The record is a side list of nodes; nothing reads it
during evaluation.

A guard often reads a `Bool` that a `match` chose, such as `is_some(x)`
(`| None -> false | Some(_) -> true`). A literal an arm gives has no trace of
its own, so an arm that a pattern chose (a refutable pattern, or any arm after
the first) gives its literal scalar a `Computed` node over the traced leaves
of the matched value: `is_some(x)` is computed from what `x` holds. A value
with no traced leaf (`None`) gives an untraced literal, and a guard on it has
no `because`.

### Cost when off

Traced values exist only in explained cases. With the mode off, the
interpreter's creation sites test one `Option`, and the sites that read
values have one more `match` arm. A test build counts traced values and
nodes; a test shows an unexplained case creates none.

## Paragraph citations: `@ cite`

A rule clause names the paragraphs it implements with an annotation on the
line above it:

```runa
@ cite(§ 9, stk. 3)
| excess_levy_ore(excess_days_ore: Int, levy_bp: Int) -> share_of(positive_part(excess_days_ore), levy_bp) / levy_days_per_year()
```

Several paragraphs are separated by `;` (`§ 14; § 15, stk. 2`); `nr. N` names
a numbered item and `N. pkt.` a sentence; `in <document>` names the quoted
document by its binding when two documents of one section hold the same
paragraph number. A citation on the first clause of a rule covers its other
clauses unless they carry their own; an exception with its own citation is
cited by its own paragraphs, in explanations and in needs. A RuleScope member
and a function (`> f(...)`) inside a section may carry a citation too; a
function's is shown by needs that wait on the function.

`runa check` reads a citation's paragraphs from the `@ quote` blocks of the
section around the clause, the way the quote marks them: a line starting
`§ N.` opens a paragraph (its first subsection), `Stk. N.` a later
subsection, `N)` a numbered item. A citation naming a paragraph the quotes do
not hold is an error that lists what they hold:

```text
citation `§ 9, stk. 4`: § 9, stk. 4 does not appear in the quote of this section; the quote holds § 9, stk. 1, 2, 3 (section `ask_ceiling`)
```

A citation outside a section, in a section that quotes no document, not
directly above a rule clause, member, function, data type or binding
(comments may come between), twice on one item, or naming a paragraph and a
part of it
(`§ 13; § 13, stk. 2`) is an error too. A passage an amending act quoted in
the section rewords is cited `as amended` and a plain citation of it is an
error ([Citing a passage as amended](one-annotation-system.md#citing-a-passage-as-amended)).
An explanation shows a cited paragraph's quoted lines verbatim (for a passage
cited `as amended`, the wording in force, with `as_amended_by`); a clause
without a citation shows its section. A citation of words
(`@ cite("medmindre vedkommende er umyndiggjort")`) is shown as the smallest
passage holding them, its sentence when the quote splits into sentences,
with `words` and `marks`, their offsets in the section's `quote` in UTF-16
code units.

Why an annotation: `@ cite` is read with the clause it stands above, so it
reaches every clause form, exceptions and RuleScope members included, and it
emits no tokens, so it changes neither the program, its hashes nor
evaluation. (The first version was a `--@cite:...--` comment, for the reason
that the section, its quote and its code span were `--@` comments too.)
Metadata values (`@ meta(...)`, the roles of `@ quote`) describe a whole
section; a paragraph is a property of one clause.

## Engine and SDK

The WebAssembly engine's `Model.callExplained(entry, input, full?)` and
`Model.callPartialExplained(entry, input, full?)` return the documents of
`runa call --explain` and `runa call --partial --explain`. `runa sdk ts`
types the explanation (`Explanation`, `ExplainedValue`, ...) and generates
`<entry>Explained` and `<entry>QueryExplained`, which need the transport's
`callExplained` and `callPartialExplained`.

## Limits

- Explanations are an interpreter feature; compiled programs do not explain.
- A value outside any rule built only from literals (an empty sum in a
  function) is `Constant`.
- A single value a rule returns unchanged from a deeper rule or the input is
  reported for the outer rule, with the deeper rule or the input in `from`.
- Map and set elements are explained by their output path but not traced
  into map keys or set membership.
