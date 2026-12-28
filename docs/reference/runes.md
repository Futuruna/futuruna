---
feature_stage: mixed
feature_stage_surfaces:
  - core-language-syntax
  - typed-calculation-contracts
  - calculation-field-declarations
  - rust-escape-hatches
  - exploratory-audit-tooling
  - unit-types
  - named-scalar-types
  - rule-result-types
  - record-update
  - enum-values
---

# The Seven Runes

Every statement in Futuruna begins with a rune — a single character that declares what the statement *is*.

| Rune | Question | What it does |
|------|----------|-------------|
| `#` | What exists? | Types, effects, traits, impls |
| `>` | What happens? | Functions, actors, modules |
| `\|` | What must be true? | Rules, invariants, handlers, scopes |
| `=` | What is? | Bindings, monadic bind |
| `~` | What flows? | Reactive streams, subjects |
| `@` | Where do proofs stop? | IO, imports, dependencies, meta |
| `?` | Prove it. | Verification demands |

---

## `#` -- What exists

Defines the shape of data: types, algebraic effects, traits, and implementations.

### Struct (single-variant product type)
```runa
# Point(x: Float, y: Float)
# Weather(city: City, temp: Float, condition: Condition, wind_kph: Float)
```

Construction uses **positional** arguments:
```runa
= p = Point(1.0, 2.0)
= w = Weather(Copenhagen, 22.0, Sunny, 10.0)
```

Fields are accessed with dot notation: `w.temp`, `w.condition`. A copy with
some named fields replaced is a [record update](basics.md#record-update)
(Preview): `w with { temp = 25.0 }`.

### Enum (multi-variant algebraic data type)
```runa
# Color = Red | Green | Blue
# Shape = Circle(radius: Float) | Rectangle(width: Float, height: Float)
# Option(a) = None | Some(a)
# Chain(a) = End | Link(head: a, tail: Chain(a))
```

`Option(a) = None | Some(a)` and `Result(a, e) = Ok(a) | Err(e)` are part of
the prelude. Their constructors (`None`, `Some`, `Ok`, `Err`), `Pair`, and the
built-in list constructors `Nil` and `Cons` belong to those types: another type
may not declare a variant with one of these names. A variant may also not reuse
a built-in type name such as `Int` or `String`; Futuruna has no type aliases.
To give a whole number a domain meaning such as an amount in øre, declare a
[unit](#unit) instead.

A field of a multi-variant type can be read directly only when every variant
declares it with the same type. Otherwise, match on the variant first. Inside
an arm whose pattern names the variant, the matched variable is refined to that
variant and its fields are readable:

```runa
# Income = Salary(amount: Int) | Pension(amount: Int, supplement: Int)
> total(i: Income) -> Int {
    match i {
        | Salary -> i.amount
        | Pension -> i.amount + i.supplement
    }
}
```

Here `i.amount` is also readable outside a match, because both variants declare
`amount: Int`; `i.supplement` is not.

### ADT with methods
```runa
# Color = Red | Green | Blue {
    > name(c) -> String {
        match c {
            | Red -> "red"
            | Green -> "green"
            | Blue -> "blue"
        }
    }
}
```

A method belongs to its type, not to the global namespace. The first parameter
(without type annotation) receives the value the method is called on, so two
types may each declare a method with the same name.

Methods declared in a type body and in `# impl Trait for Type` blocks are
called the same way:

- `x.m(args)` calls the method `m` of the type of `x`.
- A free call `m(x, args)` of a method name dispatches on the type of its first
  argument, exactly like `x.m(args)`.
- A declared global function always wins for free calls. With
  `> fee(x: Int) -> Int` declared, `fee(10)` calls that function even when a
  type has a `fee` method; `Case(1).fee()` still calls the method of `Case`.
- A free call whose first argument's type has no such method is a runtime
  error naming the method and the type.

### Unit

Experimental. `# unit Name "description"` declares a unit of measure for
whole numbers. The description says what the unit counts; the calculation
contract repeats it wherever a field has the unit. `= Base / n` declares its
scale: `n` of the unit make one `Base`.

```runa
# unit Ore "DKK øre" = DKK / 100
# unit MicroDkk "millionths of a krone" = DKK / 1000000
# unit Micro "millionths of a share or unit" = 1 / 1000000
# Account(name: String, balance: Ore)

> market_value(quantity: Micro, price: Ore) -> Ore {
    price * (Int(quantity) / 1000000) + price * (Int(quantity) % 1000000) / 1000000
}

> total(accounts: List(Account)) -> Ore {
    foldl(accounts, 0, |acc, a| acc + a.balance)
}

= fee: Ore = Ore(250)
= accounts = [Account(name = "a", balance = 10000), Account(name = "b", balance = 2500)]
@ print(show(Int(total(accounts) - fee))) -- 12250
@ print(show(market_value(Micro(1500000), 200))) -- 300
@ print(show(to_nearest(Ore, MicroDkk(1235000)))) -- 124
@ print(show(to(MicroDkk, fee))) -- 2500000
```

`unit` is contextual: it is an ordinary name everywhere else, and there is no
Danish keyword for it. A unit may not reuse a built-in type name or the name of
a declared type or constructor. Units exist for `Int` only; there are no
`Float` units.

For a unit `U`, another unit `V` and a plain `Int` value `n`:

| Expression | Type |
|---|---|
| `U + U`, `U - U`, `U % U`, `-U` | `U` |
| `U * n`, `n * U`, `U / n`, `U % n` | `U` |
| `U / U` | `Int` (a ratio) |
| `U` compared with `U` | `Bool` |
| `U * U`, `n / U`, `n % U` | error: no squared or inverse units |
| `U` with `V` in any operator | error |
| `U + n`, `U - n`, `U` compared with `n` | error |

A number written in the source (`0`, `-5`, `100 * 100`) has no unit of its own:
it takes the unit its place requires. `amount > 0`, `amount + 100`, an `Ore`
field given `0`, a function returning `0` for `-> Ore`,
`if c { 0 } else { amount }`, a match arm `| None -> 0` beside an `Ore` arm,
`= amounts: List(Ore) = [0, 100]` and `= least: Ore = if c { 0 } else { amount }`
need no conversion. A named value has the
unit it was given: `= counts = [0, 1]` is a `List(Int)`, so passing an element
to an `Ore` parameter is an error.

`concat([0], amounts)` has the type of `amounts`. In a program that declares
units, `concat([0], xs)` with `xs` of unknown type (an untyped parameter, say)
is an error: `[0]` could be a list of any unit, so nothing would check the
result. Declare the type of `xs`, or write the numbers in their unit
(`[Ore(0)]`). In a program without units, `[0]` is a `List(Int)`.

The parameter of a callback given to `map`, `filter`, `foldl` and the other
collection functions has the type of the collection's elements, so a mistake
inside the callback is caught as it would be outside:
`map(prices, |p| Out(price_ore = p.price_micro))` is an error when the two
fields have different units.

`Ore(n)` gives a plain `Int` the unit and `Int(amount)` takes it off; both leave
the value unchanged. `Ore(x)` of a value in another unit is an error.

The base of a scale is a name of its own (a currency code such as `DKK`, or
another quantity) or `1` for a plain number; it is never a declared type or
unit, so every unit of one base names the base itself. Two units of one base
convert when one scale is a whole multiple of the other: `to(MicroDkk, fee)`
multiplies exactly, and a conversion that divides names its rounding:
`to_nearest(Ore, m)` (halves away from zero), `to_floor`, `to_ceiling` or
`to_toward_zero`. `to(Ore, m)` is an error that lists the roundings, and a
rounding name on a conversion that multiplies is an error, so the rounding
written is always the one that happens. A conversion between units of
different bases, or from a unit without a scale, is a rule of the model: a
function that uses `Int(...)` and the unit, as `market_value` does above. A
program that declares its own `to` (or `to_nearest`, ...) keeps it.

`abs`, `min_int`, `max_int`, `clamp`, `sum` and `sum_list` keep the unit of
their arguments, and every argument must have the same unit. `foldl`'s
accumulator has the type of its start value. A start written as a number takes
the unit its step brings in: above, `acc + a.balance` makes the accumulator
`Ore`. When the step brings in no unit (`n + 1`), the accumulator is a plain
`Int`, so a step that adds two different units is an error; write
`foldl(xs, Ore(0), ...)` to start from a unit explicitly. A closure bound to a
name (`= f = |x| x + fee`) is checked again at each call with its argument
types: `f(quantity)` adds `Micro` to `Ore` and is an error. `[a] == [m]` and
`Some(a) == Some(m)` compare different units and are errors. A rule family
may mix literal clauses with unit clauses: `| fee(x: Ore) -> 0 under x < 100`
beside `| fee(x: Ore) -> x / 10` gives `fee` the type `Ore`.

A unit value is an `Int` everywhere outside the checker: the interpreter,
`runa call` JSON, `runa verify` and generated Rust (which declares
`pub type Ore = i64;`) see plain `Int`, and each `to...` conversion is the
`Int` arithmetic it stands for. In a `runa schema` contract a unit-typed field
keeps the type `{"kind": "primitive", "name": "Int"}` and gains
`"unit": "Ore"`, and the contract lists its units with their descriptions and
scales; see [Calculations](calculations.md#unit-types). See also
[the design](../rfcs/unit-types.md).

### Named scalar

Experimental. `# Name: Primitive "description" where check, ...` declares a
named scalar type: its values are the `String`s (or `Int`s) that pass every
check. The description says what a value is; the calculation contract and the
SDK repeat it.

```runa
| isin_shape(text: String) -> string_length(text) == 12
@ field(label = "ISIN")
# Isin: String "International Securities Identification Number" where isin_shape
# AccountId: String "the custodian's identifier of an account"
# Month: Int "a month of the year" where between(1, 12)
| between(n: Int, low: Int, high: Int) -> n >= low && n <= high

> describe(isin: Isin) -> String { "ISIN " + isin }
> read_isin(text: String) -> String {
    match parse(Isin, text) {
        Ok(isin) -> describe(isin)
        Err(message) -> message
    }
}

= home: Isin = "DK0060534915"
@ print(describe(home)) -- ISIN DK0060534915
@ print(read_isin("DK006053491")) -- `"DK006053491"` is not an `Isin`: `isin_shape` is false
@ print(show(Int(Month(12)))) -- 12
```

Each check is a pure rule or function whose first parameter takes the
primitive and which returns `Bool`; further arguments follow its name, and the
value is passed first: `between(1, 12)` checks `between(value, 1, 12)`. The
checks run in the order written and the first `False` stops them. A named
scalar without `where` (`AccountId`) is a name and nothing more. The name may
not reuse a built-in type name or the name of a declared type, constructor or
unit; `where` is `hvor` in Danish.

For a named scalar `S` over the primitive `P`, another named scalar `S2` and a
plain `P` value `p`:

| Expression | Type |
|---|---|
| an `S` where a `P` is expected (also in `List`, `Set`, `Option`, `Map`) | accepted |
| `p` where an `S` is expected | error: write `S(p)` or `parse(S, p)` |
| an `S2` where an `S` is expected | error |
| a literal where an `S` is expected | `S`; `runa check` runs the checks on it |
| `S` compared with `S`, `p` or a literal | `Bool`; a literal that fails a check is an error |
| `S` compared with `S2` | error |
| any other operator | applies to `P` and gives `P` |
| `if`, `match` or a list joining `S` with `S2` or `p` | `P` |

`map_contains(accounts, e.isin)` with `accounts: Map(AccountId, Account)` is
an error, and so are `map_get`, `set_contains`, `contains` and the other
lookups given a value of another named scalar.

`Isin(p)` makes an `Isin` after the checks; a value that fails one stops the
program as a failed assertion does. `parse(Isin, p)` gives
`Result(Isin, String)`: `Err` names the check that is false. `String(isin)` and
`Int(id)` take the name off; `Isin(account_id)` is an error, so that a step
from one named scalar to another goes through `String(...)` and is visible. A
program that declares its own `parse` keeps it.

A check is the definition its name has in the file that declares the type:
`Isin(p)` in another file runs the same check, also when that file declares a
function of the same name.

`@ field(...)` before the declaration is the type's field metadata: it
describes every input field that holds the type. It may not set `key`, which
belongs to the record: write `@ field(key = True)` on the field, which marks
the key and keeps the type's label. A field whose `@ field` says what its
type's says is an error; `runa fmt --migrate` removes it.

A named scalar value is its primitive everywhere outside the checker: the
interpreter, `runa call` JSON, `runa verify` and generated Rust (which declares
`pub type Isin = String;`). `runa verify` assumes the checks of an invariant's
free variable passed where a named scalar is declared, each check that
translates to SMT; a counterexample names a check it could not assume
(`` x may violate `nine`, which verify cannot express``). `Isin(p)` in a
verified body is an obligation that the checks hold for `p`; where a check
does not translate, the claim is unsupported, never proved. `runa call` and
`runa template --input` run the checks on every input value of a named scalar
type and report a value that fails as an input error at its path; see
[Calculations](calculations.md#named-scalar-types). See also
[the design](../rfcs/named-scalar-types-and-rule-result-types.md).

### Product types with rule members
```runa
# TaxCase(person: Person, rates: Rates) {
    | taxable_income() -> person.gross_income
    | tax_due() -> taxable_income() * rates.percent / 100

    > label() -> String { "tax:" + show(tax_due()) }
}

= tax = TaxCase(Person(1000), Rates(25))
= due = tax.tax_due()
= label = tax.label()
```

When a product type body contains `|` entries, those entries are rule members
of the product value. This is the RuleScope model: a pure calculation object
whose constructor inputs are visible inside scoped rules. Rule members can call
sibling rule members, ordinary global functions/rules, and use `under` /
`exception` with the same priority semantics as top-level rules. Rule member
names do not leak globally. Scoped dispatch matches both name and arity, so a
same-named member with a different parameter count does not hide an ordinary
global rule. Pure zero-argument rule members are memoized for the duration of
one root member evaluation; repeated dependencies therefore retain value
semantics without repeatedly evaluating the same rule cascade.

The same product body may contain ordinary `>` methods. Methods share the
product instance and can call rule members with `tax_due()` or `self.tax_due()`.
Fields are also available in product methods, so `person.gross_income` works in
both `|` rule members and `>` methods. A `|` rule member and `>` method cannot
use the same member name.

A rule member or method is called on any expression whose value is the
product: a variable, a nested field (`x.p.rate()`), a call result
(`head(members).rate()`), or a lambda or loop parameter
(`map(members, |p| p.rate())`). When the receiver's type is known, the checker
resolves the member before execution; otherwise the call is resolved from the
runtime value.

RuleScope is different from `| scope Name { ... }`: `| scope` owns reactive
lifecycle work such as subjects, streams, subscriptions, and teardown. A
RuleScope has no mutation or lifecycle ownership.

### Effect declaration
```runa
# effect Console {
    > say(msg: String) -> ()
    > ask(prompt: String) -> String
}
```

Defines abstract operations that callers can intercept via `| handle`.

### Trait declaration
```runa
# trait Printable {
    > display(self) -> String
}

# trait Greetable {
    > greet(self) -> String {
        "Hello, " + self.display()    -- default implementation
    }
}
```

### Impl block
```runa
# impl Printable for Color {
    > display(self) -> String {
        match self {
            | Red -> "Red"
            | Green -> "Green"
            | Blue -> "Blue"
        }
    }
}
```

An impl names a declared trait and a declared (or built-in) type. It provides
every trait method that has no default body and no other methods. Each method
restates its trait signature: the same number of parameters, `self` in the
same position, and the parameter and result types the trait declares (`Self`
stands for the implementing type). Any difference is a type error at the impl.

---

## `>` -- What happens

Defines transformation: functions, actors, and modules.

### Function
```runa
> add(a: Int, b: Int) -> Int { a + b }

> greet(name: String) -> String {
    "Hello, " + name + "!"
}
```

Parameters can omit type annotations (inferred). The result type follows `->`.

A top-level function may omit its result type; the result is then inferred
from the body:

```runa
> reply(body: String) {
    match parse_int(body) {
        | Ok(n) -> http_respond(200, "text/plain", show(n))
        | Err(e) -> http_respond(400, "text/plain", e)
    }
}
```

`reply` returns `(Int, String, String)`. A body that ends in a statement
returns `()`. When a body ends in a value whose type cannot be inferred, for
example one computed from an untyped parameter, the interpreter still runs the
function, and native compilation (`runa check`, `runa run`, `runa build`)
reports an error that asks for a declared result type.

An ordinary function name has one declaration in each authored lexical scope,
regardless of parameter count. Duplicate declarations are errors before
execution. Separate modules and nested scopes may use the same name, and a
local declaration may override a name supplied by the prelude or a prefix
import, for the file's own calls only (the imported file keeps its own; see
[Import](#import-multi-file)). Use `|` rules for a family of clauses and
cases; a rule family and a function never share a name, in one file or across
its plain imports, and the error names the line of each.

A top-level name (`= rate = 25`) is bound once in a file or module, or rebound
by an update that reads it (`= scores = map_insert(scores, "fire", 1)`); each
statement reads the latest binding. A second binding that does not read the
name would replace the earlier value unseen, so it is an error that names both
lines. A body may bind a local name again.

A parameter, local binding or rule-scope field hides every function, rule,
builtin or effect operation of its name in its body:
`> g(f: Int) -> Int { f(f) }` is an error (`f` is an `Int`, not a function),
so is `income()` inside `# Case(income: Int) { … }`, and a local `ask` is the
value bound, not the `Console` operation. A function, authored or imported,
hides the builtin of its name in the interpreter and in compiled code alike.

### Function with effects
```runa
> process(item: String) -> String with Console, Logger {
    say("Processing: " + item)
    log("info", "processed " + item)
    item
}
```

The `with` clause declares which effects the function may perform.

### Function with inout (mutable value semantics)
```runa
> sort_vec(xs: inout List(Int)) -> () {
    @ rust { xs.sort(); }
}
```

`inout` parameters are passed as `&mut T`. The caller's value is mutated in place.

### Generic function
```runa
> map_list(xs: Chain(a), f: a -> b) -> Chain(b) {
    match xs {
        | End -> End
        | Link(h, t) -> Link(f(h), map_list(t, f))
    }
}
```

Lowercase type variables (`a`, `b`) become Rust generics.

### Actor
```runa
> actor counter(state: Int) {
    | Increment -> state + 1
    | Decrement -> state - 1
    | Reset -> 0
}
```

Actors have a state parameter and message handlers. Each handler returns the new state. An actor handles one message at a time; see [Actors](streams.md#actors) for sending, `ask`, and sharing handles.

### Module
```runa
> module Math {
    > square(x: Int) -> Int { x * x }
    > cube(x: Int) -> Int { x * x * x }
}
```

Modules can be nested. Contents are accessed via `Math.square(5)`.

A module instance owns its initialized bindings. Initializers run once, including
private bindings and bindings that are never read. Reading a binding or calling
a module function reuses that instance. A module declared inside a function is
instantiated each time that declaration executes and captures the surrounding
values it uses.

Captures retain their types, including type parameters of the enclosing
function and compound values such as `List(a)` or `Result(a, b)`. Each call
owns a separate instance. A module function returned as a value keeps that
instance alive:

```runa
> remember(value: a) -> Int -> a {
    > module Saved {
        = item = value
        > read(ignored: Int) -> a { item }
    }
    Saved.read
}
= reader = remember("retained")
@ print(reader(0))
```

---

## `|` -- What must be true

Declares rules, invariants, effect handlers, and scopes. The most versatile rune.

### Logic rules (Prolog-style)
```runa
| taxable(person) -> resident(person), has_income(person)
```

Commas join goals and `||` separates alternatives. A lowercase name in a goal
that is neither bound (a head parameter, an earlier goal's binding, or a value
in scope such as `= z = 1`) nor the name of a function or rule is a logic
variable; the goal searches for values that make it true. A function or rule
name is passed as a value, so
`| any_eligible(items) -> false || any(items, eligible)` calls `eligible` on each
item.

A goal whose arguments contain unbound variables starts a logic query that
searches the matching facts and clauses. Every derived-rule goal inside the
query, including a fully bound one, runs one level deeper than the body that
contains it; the depth carries into rules called from those goals. A query may
nest derived-rule goals up to 10000 levels deep, so a chain succeeds whenever
its derivation nests fewer than 10000 rule goals, such as a path over thousands
of links. A cyclic relation queried for an
unreachable target exceeds that depth and stops with the located error
``logic query `edge` exceeded its recursion limit of 10000; evaluation is
incomplete``. Interpreted and compiled programs apply the same limit.

### Default rules with overrides (Catala-style)
```runa
| advisory(w) -> "all clear"
| advisory(w) -> "heat warning" under w.temp > 35.0
| exception heatwave advisory(w) -> "danger" under w.temp > 45.0
```

Rules are evaluated by priority tier: exceptions, guarded defaults, ordinary
clauses, then an unguarded default. Within one tier, source order is
authoritative and the first applicable rule wins. Put the more specific of two
overlapping guards first; `runa audit` reports clauses that can never fire,
same-tier guards that overlap with different results, and inputs no clause
covers (see [Auditing clause reachability](#auditing-clause-reachability)).
`under` adds a guard condition. `exception <label>`
places the rule in the exception tier for the same head. The label (here
`heatwave`) names the exception for readability and debugging; it does not
affect priority. Write both the label and the named call:
`| exception reduced rate(x) -> 10 under x < 10`. For a rule with no arguments,
use `rate()`. Missing labels, parenthesized heads, and heads that are not named
rule calls are parsing errors. An exception overrides an existing rule: the
same scope (or its plain imports) must declare an ordinary clause or default
with the same name and arity. An exception whose head names no such rule, for
example a misspelled rule name, is a type error at that head.

An `under` guard must return `Bool`. A known non-Boolean guard is rejected at
its declaration, even if the rule is never called. A dynamically supplied
non-Boolean guard fails evaluation; it is not treated as `False` and cannot
select a fallback rule. Clauses in one family (same scope, name, and arity)
must have compatible result types. Known conflicting results are diagnosed
before execution. Unresolved generic results do not establish compatibility
or totality.

A rule with safely known Boolean results returns `False` when no clause
applies, including `| eligible(age) -> True under age >= 18` without a
parameter annotation. Invalid guards still stop evaluation. This runtime
fallback does not establish parameter types or authorize a proof: verification
and exploration retain their separate checking requirements.

### Running state over a list
```runa
# Booking(amount: Int, deposit: Bool)
| signed(b: Booking) -> if b.deposit { b.amount } else { 0 - b.amount }
| overdrawn(cash: Int): Bool -> False
| exception short overdrawn(cash) -> True under cash < 0
| overdrafts(bookings: List(Booking), opening: Int) -> map(scan(bookings, opening, |cash, b| cash + signed(b)), |cash| overdrawn(cash))
```

`scan(list, start, step)` is the state after each element: a list as long as
`list`, whose last element is `foldl(list, start, step)` (`[]` for `[]`). It
is the same `scan` as on a stream, with the same argument order; a stream
gives a stream (see [streams.md](streams.md)). The state's type is the start's,
and a start written as a number takes the unit its step brings in, as for
`foldl` (see [Unit](#unit)). Write the decision on each state as a rule, as
`overdrawn` above: the rule is cited, explained and audited like any other,
while a guard that folds or scans a list itself is not analyzed by `runa
verify` or `runa audit`, which do not represent lists.

### Declared result types (Experimental)
```runa
| days_in_month(year: Int, month: Int): Int -> 31
| days_in_month(year, month) -> 30 under month == 4 || month == 6 || month == 9 || month == 11

| fib(n: Int): Int
| fib(0) -> 0
| fib(1) -> 1
| fib(n) -> fib(n - 1) + fib(n - 2)
```

A family's **declaring line** is its first line in source order, in the scope
that holds its ordinary clauses. It alone writes the parameter types and,
after `:`, the result type; a line with `: R` and no `->` declares a family
whose first clause matches a pattern. Every later clause and every exception
writes a name or a pattern at each position. A type on a later clause or an
exception, a later name that differs from the declaring line's (in a family
that declares a type), a second declaration and a declaration without a
clause are errors that name the declaring line. A name repeated at a later
position of one head (`| pairing(a, a)`) is a pattern that requires equal
arguments, not a new name. An exception over a family imported from another
module takes that module's parameter types. `@ cite` stands above a clause,
never above a bodiless declaration. Each clause is checked
against `R`: a number takes `R`'s unit (`| loss(): Ore -> 0`), `None`, `[]`
and a shared constructor take their type from `R`, and a fact or goal body
requires `R = Bool`. A family declared `: Bool` answers `False` when no clause
applies; a family of any other declared type stops with
`no value rule matched`. A family without `: R` is inferred as before.
`runa fmt --migrate` writes existing families' types once and declares their
result types where that changes nothing.

A family whose unguarded clause heads together match every value of the
parameter types, as the arms of a `match` would, never misses and needs no
fallback clause:

```runa
# TaxChange = ChangedBySkat(day: Date) | CorrectedByInstitute(year: Int)

| changed_tax_due(year: Int, change: TaxChange): Int
| changed_tax_due(y, ChangedBySkat(d)) -> d.year + 3
| changed_tax_due(y, CorrectedByInstitute(r)) -> r
```

Each clause can carry its own `@ cite`. Generated code, `runa verify` and
`runa audit` read the family as total: the last clause's value is the
otherwise of the translation, and the audit reports no gap.

A pattern of a generic type's constructor takes the position's type from
the declaring line, so an exception can read an Option's payload instead of
a placeholder:

```runa
| period_end(year: Int, closed_on: Date?): Date -> Date(year = year, month = 12, day = 31)
| exception closed period_end(year, Some(day)) -> day
```

### Named invariants (verification targets)
```runa
| name: subject_expr -> predicate_expr
```

Defines a named predicate that `?` can check. The subject expression is the value being tested; the predicate expression must return `Bool`.

```runa
= balance = 1000
= max_supply = 1000000
| balance_bounded: balance -> balance >= 0 && balance <= max_supply
```

The name before `:` is the invariant name. The expression between `:` and `->` is the subject (captured by `? name: val`). The expression after `->` is the predicate.

### Effect handlers
```runa
= result = | handle Console {
    | say(msg) -> { @ print("[console] " + msg); resume(()) }
    | ask(prompt) -> { @ print("[console] " + prompt); resume("default") }
} in greet("World")
```

Intercepts effect operations from the `in` body. `resume(value)` continues execution with the given return value.

### Scope blocks (lifecycle management)
```runa
| scope WeatherStation {
    ~ readings = subject()
    readings <- 42
    @ print(show(readings))
}
```

Scopes own the live subscriptions and derived streams created inside them.
They keep receiving values after the block's statements run, until
`@ teardown("WeatherStation")`. Named scopes are also the explicit owner
required for live subscriptions started inside ordinary functions. See
[docs/stream-lifetimes.md](../stream-lifetimes.md).

### Match arms
Inside a `match` expression, `|` introduces each arm (see basics.md for match syntax).

---

## `=` -- What is

Binds a name to a value. Ground truth at a point in time.

### Simple binding
```runa
= x = 42
= name = "hello"
= result = add(20, 22)
```

### With type annotation
```runa
= x: Int = 42
= name: String = "hello"
```

### Top-level initialization order

Unique top-level bindings may refer to bindings declared later, directly or
through functions, rules, and RuleScope members. Futuruna initializes the
required dependencies first in both interpreted and compiled execution.
Declarative `@ comptime` and `@ export` annotations remain attached when a
binding moves with its dependencies.

```runa
| answer() -> base + 1

= result = answer()
= base = 41
```

Rebound names keep source-order semantics. A cycle between unique top-level
bindings is rejected with the complete initialization path.

### A binding named like a function or rule

A top-level binding may take the name of a function or rule, as a result
bound under its rule's name (`= tax = tax(case)`). The name then reads the
binding, and a call of the name still calls the function or rule. A binding
that holds a function (a closure, or a function value) may not take a
function's or rule's name: a call of the name could mean either, and the
check reports an error naming both lines. Bindings in
a body, parameters and the fields of a rule scope are different: they hide a
function or rule of their name in their scope (a rule of the scope itself
may still share a field's name), so a call of the name calls them, and calling one that
holds no function is a check error naming the hidden function. Every command that checks the program
prints a warning for each top-level binding that takes a function's or
rule's name, naming the function or rule and where it is declared; the
warning does not fail the command.

Compiled code (`runa build`, `runa run`, `runa lib`) cannot use a top-level
binding that holds a function inside a function or rule body; `runa check`
reports each such use and asks for the function as a parameter. The
interpreter runs the program.

### Monadic bind (early return)
```runa
= value <- parse_int("42")
```

If the expression returns `Ok(v)` or `Some(v)`, binds `v` and continues. If `Err(e)` or `None`, returns immediately (early return). Equivalent to Rust's `?` operator.

The expression must be a `Result` or an `Option`, or a call to an effect
operation, which resumes with a plain value. `<-` on any other value is a type
error; bind a plain value with `= name = expression`.

```runa
> add_parsed(a_str: String, b_str: String) -> Result(Int, String) {
    = a <- parse_int(a_str)
    = b <- parse_int(b_str)
    Ok(a + b)
}
```

---

## `~` -- What flows

Declares reactive streams and subscribes to them. Values that change over time.

The `~` rune has two forms:
1. **Binding** (`~ name = expr`) — creates a stream
2. **Subscription** (`~ expr | arms`) — consumes a stream with event handling

### Stream binding
```runa
~ nums = from_list([1, 2, 3, 4, 5])
~ doubled = map(nums, |x| x * 2)
~ big = nums |> filter(|x| x > 3)
```

### Subscription (`~ + |`)
```runa
-- Subscribe to a stream with value handling
~ nums | x -> { @ print(show(x)) }

-- With error handling
~ nums
    | x -> { @ print(show(x)) }
    | Err(e) -> { @ print("error: " + show(e)) }

-- Full lifecycle (value + error + completion)
~ nums
    | x -> { @ print(show(x)) }
    | Err(e) -> { @ print("error: " + show(e)) }
    | Complete -> { @ print("stream ended") }

-- Pipeline ending in subscription
~ sensor |> filter(valid) |> map(to_celsius)
    | t -> { display(t) }
    | Err(e) -> { log(e) }
```

The `|` arms handle three stream events: values, errors, and completion. Arms on the lines after `~` are indented past it. Use `for` for lists and ranges; use `~ + |` for streams.

See [streams.md](streams.md) for the full stream API and subscription reference.
For lifetime ownership rules around function-local subscriptions, see
[docs/stream-lifetimes.md](../stream-lifetimes.md).

### Subject creation (push-based streams)
```runa
~ clicks = subject()              -- keeps every value
~ temp = subject(20.0)            -- starts with 20.0, keeps every value
~ history = subject(0, 10)        -- starts with 0, keeps the last 10 values
```

### Push values into subjects
```runa
clicks <- "click1"
clicks <- "click2"
temp <- 25.0
```

`<-` returns after every subscription and derived stream has handled the value.

### Subject properties
```runa
clicks.count       -- number of values the subject has emitted
temp.latest        -- most recent value
```

---

## `@` -- Where proofs stop

The boundary between the verified world and effects. Every `@` says: formal reasoning cannot reach here.

### Print (IO)
```runa
@ print("hello")
@ print("value: " + show(x))
```

Effect invocations use supported builtin names. Unknown names such as
`@ println(...)` or `@ log(...)` are errors. Output is written with the `@`
rune in a function body as at top level: a bare `print(...)` call is an error
that says to write `@ print(...)`. Assertions are ordinary calls:
write `assert(condition)` or `assert_with_message(condition, "message")`
without `@`. Declared algebraic operations also use ordinary call syntax, as
shown in the handler example above.

### Import (multi-file)
```runa
@ import ./utils                    -- flat import: merge all definitions
@ import Utils from ./utils         -- qualified: access via Utils.function()
@ import #a1b2c3 from ./utils       -- content-addressed import
```

Top-level plain imports merge their files into one program. They are resolved
in import order before the importing file's declarations, regardless of where
the directives appear. A function name in a file means what that file's own
scope declares: the file's own function, else the one its plain imports
provide, a later import's over an earlier one's. So a file may declare a
function that a file it imports declares too: its calls mean its own, and the
imported file's calls keep meaning the imported file's, whoever imports it. A
file's calls never reach a file that imports it: a name that only an
importing file declares a function for is an error in the imported file, even
when it would otherwise mean a builtin. Imported functions override injected
prelude defaults. A rule family spans the plain imports: an importing file's
clause joins the imported family, so a rule and a function of one name that
one file's scope reaches are an error that names the line of each, as in one
file. A local type declaration replaces an imported type with the same name,
including its constructors.
A top-level binding name follows the same rule as a function name: it means
the file's own binding, else the one its plain imports provide, a later
import's over an earlier one's, and never a binding of a file that imports it
(a name only an importing file binds is an error in the imported file). So
modules written apart may each bind `sats` or `kilder`: each reads its own,
and a file importing both reads the later import's unless it binds its own.
Within one file, binding a name twice is still an error unless the second
binding reads the first.
Two types in the merged scope may declare the same constructor name. A use of
such a name takes its owner from the type the context expects (a pattern from
the matched value, an argument, field or result from its declared type, one
side of `==` from the other side), or names it as `Type.Constructor` in an
expression or a pattern. A shared name with no expected type is an error that
names both types; the owner is never chosen by arity or fields. Types inside
one inline module keep distinct constructor names.
Imported initializers call their own file's functions and read their own
file's bindings, like the file's other code. Bindings across the merged scope
follow the dependency order described above, so a binding may be written
before the bindings it reads, in its file or another, and a binding is
initialized before every statement that reads it, directly or through a
function. A name bound more than once is read in statement order: reading it
before its first binding is an error. A canonical source
is imported once per namespace, including when several dependencies import it.
Standalone executable statements in an imported file are not run; its binding
initializers are part of the merged program.

Checking an importing file also checks imported function bodies. Errors identify
the imported file and source position; editors link the import-site diagnostic
to that original location. Qualified modules resolve private helpers and their
own dependencies within the module, without inheriting the caller's local names.
Qualified bindings and their helper calls use the module's declaration scope;
a same-named value in the importer does not replace a module binding.
Separate qualified aliases own separate instances. Repeating the same alias
and source within one parent namespace reuses its existing instance. Bindings
inside an instance follow the dependency order described above.

### Use (Rust items)
```runa
@ use std::collections::HashMap
@ use std::io::*
```

Use `@ import` for Futuruna modules.

### Depend (Cargo dependencies)
```runa
@ depend "serde" "1" ["derive"]
@ depend "tokio" "1"
```

A dependency is a crates.io package: a name, a version such as `"1"` or
`"0.10.2"`, and optionally a list of features. Path, git and inline-table
sources are rejected. `runa build` and `runa run` let Cargo download and build
these crates; `runa check` does so only with `--build-deps`.

### Export (visibility)
```runa
@ export
> public_function() -> Int { 42 }
```

Marks the next definition as public. Without `@ export`, definitions are private.

### Calculate (typed external input)
```runa
@ entry("Danish personal income tax")
| calculate_tax(input: TaxInput) -> TaxResult(annual_tax = annual_tax(input))
```

Marks one typed rule or function as a discoverable calculation boundary for
`runa schema`, `runa template`, and `runa call`. This annotation does not perform
an effect or change rule semantics. Its optional single string labels the whole
calculation; nested input labels and questions remain field metadata. See
[calculations.md](calculations.md).

### Field (calculation field metadata)
```runa
@ field(label = "Filing status")
# FilingStatus = Single | Joint

# TaxInput(
    @ field(label = "Monthly income", question = "What do you earn before tax each month?", unit = "DKK")
    monthly_income: Int,
    status: FilingStatus
)
```

Gives a calculation input field its label, question, help, unit, sources and
providing entry. Before a named field it describes that field wherever its type
is used; before a `#` data type it describes every input field of that type.
It does not change the type. See
[calculations.md](calculations.md#describe-human-input).

### Comptime (compile-time evaluation)
```runa
> generate_lookup(n: Int) -> Int { n * 2 }

@ comptime
= table = generate_lookup(1000)
```

Put `@ comptime` on its own line before the binding. The expression is evaluated
at compile time and inlined as a constant.

The compiler can also fold ordinary pure expressions automatically. This
speculative evaluation is bounded and cannot perform host effects, including
file access, output, randomness, or effects reached through callbacks and
module initializers. A value that requires runtime initialization stays at
runtime; unavailable values are never substituted with placeholders.

Explicit `@ comptime` evaluation is pure as well: an expression that reaches
a host effect (output, input, files, the environment, clocks, network or
processes) is a compile-time error at that call. Its dependencies must have
compile-time values too; the compiler reports an error when a required value
is available only at runtime.

### Rust escape hatch
```runa
@ rust {
    fn fast_sort(x: &mut [f64]) {
        x.sort_unstable_by(|a, b| a.partial_cmp(b).unwrap());
    }
}
```

Inline raw Rust code. Handles nested braces, strings, and comments correctly.

Embedded Rust runs only in compiled code (`runa run`, `runa build`). The
interpreter refuses it: calling a function defined in an `@ rust` block, or
reaching an `@ rust` block inside a function body, is a runtime error at that
point.

---

## `?` -- Prove it

Interrogates what other runes declared. Checks invariants defined with `|`.

### How it works

1. Define an invariant with `|`:
   ```runa
   | balance_ok: balance -> balance >= 0 && balance <= max_supply
   ```
2. Check it with `?`:
   ```runa
   ? balance_ok
   ```

### The six forms

Without `else`, failure **halts** the program. With `else`, failure is **handled** and execution continues.

```runa
-- Form 1: Bare check (halt on failure)
? balance_ok

-- Form 2: Pass block (halt on failure)
? balance_ok -> {
    @ print("Balance verified")
}

-- Form 3: Capture + pass (halt on failure)
? balance_ok: val -> {
    @ print("Balance is " + show(val))
}

-- Form 4: Else block (no halt)
? balance_ok else {
    @ print("Balance violated!")
}

-- Form 5: Pass + else (no halt)
? balance_ok -> {
    @ print("OK")
} else {
    @ print("FAIL")
}

-- Form 6: Full form — capture + pass + else (no halt)
? balance_ok: val -> {
    @ print("Verified: " + show(val))
} else {
    @ print("Violation: " + show(val))
}
```

The `: val` capture binds the **subject value** (the data being checked), not the boolean result.

### Verify all invariants
```runa
? all                                          -- check all, halt on any failure
? all -> { @ print("All OK") }                -- with pass block
? all -> { @ print("OK") } else { @ print("Some failed") }   -- with both
```

### Three assurance levels

The same `?` line works at three levels of assurance:
- **`runa run`** — evaluates the predicate with current values at runtime
- **`runa build`** — emits `debug_assert!()` in the compiled binary
- **`runa verify`** — translates supported claims to SMT-LIB2 and invokes Z3
  to prove them over their runtime input domain

For `Int`, verification includes checked `i64` arithmetic: a reachable overflow
or zero divisor is a counterexample to the guarantee. Division truncates toward
zero, and remainder has the dividend's sign. Short-circuited operations and
unselected branches do not have to be defined. Unsupported helpers and Float
claims remain explicitly unverified; exact real arithmetic cannot substitute
for floating-point evaluation.

`runa verify` is Preview. PROVED means that for every value of the invariant's
free variables (Int ranges over the 64-bit values; a variable used as an enum
whose constructors carry no payload ranges over exactly those constructors; a
variable used as a set of such an enum ranges over every subset of its
constructors; a variable used as a record ranges over every combination of its
field values) the predicate is true and no Int operation it evaluates overflows
or divides by zero. Claims involving Float are reported as unsupported, never
proved.

A free variable ranges over an enum, a set, or a record when the invariant
passes it to a rule, function, or constructor parameter declared with that
type, compares it with a value of that type, matches it against the type's
constructors, or gives it to a set builtin beside a set or member whose type is
known. Every other free variable ranges over Int. A record is a non-generic
type with a single constructor; it is quantified when each of its fields is
Int, Bool, a payload-free enum, a set of one, or such a record, so a rule over
`# Fund(x: JaNej, n: Int)` is verified for every `x` and every 64-bit `n`, and
the rule may read the fields (`a.x`), build records, and compare them. A free
variable used as an enum whose constructors carry payloads, as a record with
another field type (such as String or a list), as a generic type, or as two
different types makes the claim unsupported with a diagnostic. A
counterexample names each free variable's witness in source syntax, such as
`s = Shipped` or `a = Fund(x: Ja, n: 0)`; a set prints as `show` prints it,
such as `x = {D1, P1}`.

A set of a payload-free enum with n constructors is exact for the solver: its
values are the 2^n subsets. Claims and the rules and functions they call may
build such sets with `set_new()`, `set_from_list` of a written-out list,
`set_insert` and `set_remove`, combine them with `set_union`,
`set_intersect` and `set_diff`, and test them with `set_contains`,
`set_subset`, `set_is_empty`, `set_len` and `==`. An empty set takes its
element type from where it is used (an operand of a set builtin, a comparison,
a typed binding, a function result, or a record field). Sets of other element
types (Int, String, records), `set_to_list` and iteration over a set, a set
builtin given sets of two element types, and an empty set whose element type
nothing fixes make the claim unsupported with the reason. Precedential
constraint after Horty's reason model is such a claim:

```runa
# Factor = P1 | P2 | D1 | D2
= plaintiff_factors = set_from_list([P1, P2])
= defendant_factors = set_from_list([D1, D2])
# Precedent(facts: Set(Factor), reason: Set(Factor))

> pro_side(facts: Set(Factor)) -> Set(Factor) {
    set_intersect(facts, plaintiff_factors)
}

> con_side(facts: Set(Factor)) -> Set(Factor) {
    set_intersect(facts, defendant_factors)
}

| binds(p: Precedent, facts: Set(Factor)): Bool -> set_subset(p.reason, pro_side(facts)) && set_subset(con_side(facts), con_side(p.facts))
| at_least_as_strong(facts: Set(Factor), stronger: Set(Factor)): Bool -> set_subset(pro_side(facts), pro_side(stronger)) && set_subset(con_side(stronger), con_side(facts))
| bound_and_weaker(p: Precedent, facts: Set(Factor), stronger: Set(Factor)): Bool -> binds(p, facts) && at_least_as_strong(facts, stronger)

-- PROVED for every precedent and every two cases.
| binding_is_monotone: bound_and_weaker(p, x, y) -> !bound_and_weaker(p, x, y) || binds(p, y)
```

The checker types such a free variable by the parameters it is passed to as
well, so a claim may copy it with a [record update](basics.md#record-update)
and compare the two:
`| same_without_x: uafhængig(a) -> uafhængig(a) == uafhængig(a with { x = Ja })`
is proved when `uafhængig` does not read `x`, and refuted with a witness when
it does.

### Quantifying over the constructors of an enum

[`values(Type)`](stdlib.md#the-constructors-of-an-enum) (Preview) is the list
of the constructors of an enum whose constructors carry no payload. In a
claim, and in the rules and functions it calls, `any(values(T), |x| body)` is
the disjunction of `body` with `x` replaced by each constructor, in order, and
`all(values(T), |x| body)` the conjunction; a named function or rule of one
parameter may stand for the lambda (`any(values(T), p)`). Each constructor's
body is translated once and a rule family stays one SMT function, so a claim's
script grows linearly with the enum. A register of rulings asked through one
rule is then proved for every attack, and a ruling added to the type is asked
without editing the rule:

```runa
| holds(level: Court, v: Assessment, a: Attack): Bool -> any(values(Ruling), |r| valid(r, level, v, a))
| no_level_disagrees: holds(n, Covered, a) -> !(holds(n, Covered, a) && holds(n, NotCovered, a))
```

`any` and `all` over another written-out list are translated the same way.
Over a list a claim computes (`map(...)`, a parameter), they make the claim
unsupported with the reason. `set_from_list(values(T))` is the set of every
constructor.

### Verifying rule dispatch

`runa verify` first runs the same frontend check as `runa check`, with the
same prelude (`max_int`, `min_int`, `clamp`, the `Meta` and `MetaRole` marker
traits) and the same import resolution; a program that check rejects is not
verified.

For CI, `runa verify` exits 0 only when every invariant is PROVED. A
counterexample, unsupported claim, unknown result, or missing or failed solver
exits 1. A file without invariants exits 0 and reports that nothing was proved.

Each claim is translated on its own. A claim the SMT layer cannot translate (a
list or map argument, Float, a higher-order call, an effect) is reported as
`? SMT fallback skipped` or `? Verification unsupported` with the reason, and
the remaining claims are still proved or refuted. The summary line counts both:
`Verification: 4 of 6 invariant(s) proved, 2 unsupported.`
`runa verify --allow-unsupported` exits 0 when at least one claim is PROVED and
every other claim is unsupported, so a file that mixes translatable and
untranslatable claims can gate CI. A counterexample, unknown result or solver
failure still exits 1, and the closing guarantee line names how many claims
were accepted unchecked.

`runa verify` reports each claim's result. `runa verify --smt` also prints
each claim's SMT-LIB2 script before its result, to read it or to run Z3 on it
by hand. Every rule family and function a claim reaches is defined once in its
script, except a generic one (see below), and a call of one stays a call, so a
script grows with the size of the model, not with how often or how deeply its
rules call each other.

`runa verify` can translate pure, non-recursive `|` rule groups directly,
including rules inside a product RuleScope. Conditions and exceptions use the
same precedence as execution; there is no need to restate the rule cascade as a
separate `>` function. Int arithmetic inside a rule (`+`, `-`, `*`, `/`, `%`) is
translated with its overflow and zero-divisor obligations, so a rule that can
overflow for some input is refuted with that input rather than rejected. The
prelude helpers `max_int`, `min_int` and `clamp`, and `abs` on Int, translate
exactly; `abs` of the minimum Int is an overflow, as it is at runtime. An
`Option` is translated as its presence and, when present, its value, at any
payload type: a rule may take `closed: Date?` and guard on it with `is_some`,
`is_none`, `unwrap_or` or a `match` on `Some(d)`/`None`, with no filler value
for the absent case. A call of a generic function such as these is translated
as its body at the argument's type; a recursive generic function translates
only at `Int`.

```runa
# TaxCase(income: Int) {
    | rate_percent() -> 25
    | rate_percent() -> 30 under income > 500000
    | exception low_income rate_percent() -> 20 under income < 100000
    | tax_due() -> income * rate_percent() / 100
}

= high_income_case = TaxCase(income = 600000)
| high_income_tax: high_income_case.tax_due() -> high_income_case.tax_due() == 180000
```

Finite state machines verify over every state and event:

```runa
# State = Draft | Submitted | Paid | Shipped | Cancelled
# Event = Submit | Pay | Ship | Cancel

| next(s: State, e: Event) -> s
| next(s, e) -> Submitted under s == Draft && e == Submit
| next(s, e) -> Paid under s == Submitted && e == Pay
| next(s, e) -> Shipped under s == Paid && e == Ship
| next(s, e) -> Cancelled under e == Cancel && (s == Draft || s == Submitted)
| exception refund_window next(s, e) -> Cancelled under s == Paid && e == Cancel

| shipped_is_final: next(Shipped, e) -> next(Shipped, e) == Shipped
| cancel_always_cancels: next(s, Cancel) -> next(s, Cancel) == Cancelled
```

`e` ranges over the four events and `s` over the five states.
`shipped_is_final` is PROVED; `cancel_always_cancels` is refuted with the
witness `s = Shipped`, so `runa verify` exits 1.

Verification uses the same merged declaration scope and binding dependencies
as execution, including when a plain import appears after a local declaration.

Plain imports are resolved recursively for verification. An exception declared
by an importing file therefore extends the imported rule group and keeps its
normal exception priority. Within one priority tier, imported declarations
come before declarations in the importing file and the first applicable rule
wins, just as it does during execution.

The solver path fails closed with a diagnostic for partial non-Boolean rules,
recursive dispatch, higher-order parameters, effects, and other expressions
outside its current first-order subset. Rule return sorts are resolved by the
exact RuleScope (when present), name, and arity; same-named overloads never
share a sort, and conflicting or unresolved result sorts fail closed.

An invariant's subject is evaluated too, so its arithmetic must be defined for
every input: `| nonneg: tax(i) -> i < 0 || tax(i) >= 0` is refuted when
`tax(i)` overflows for some large `i`, while `| nonneg: i -> i < 0 || i > 1000000
|| tax(i) >= 0` bounds the input first. A rule over a RuleScope is reached for
all inputs through a rule that builds the scope, such as
`| tax(income: Int) -> TaxCase(income = income).tax_due()`. `runa verify`
remains a Preview surface.

### Auditing clause reachability

`runa audit` (Experimental) uses the same SMT translation of rule groups and
Z3 to check rule families (same scope, name, and arity). For a file with one
`@ entry`, or with `--entry`, it checks every family that entry
reaches, in whichever imported file it is declared, plus the families with a
clause in the audited file; for any other file it checks the families with a
clause in that file. Imported clauses of a checked family are always included.
The report states this scope and how many families, clauses and files it
covers, and says so when no family is in scope, so a clean result is never an
empty one in disguise:

- **Unreachable clause.** No input makes the clause fire: whenever its guard
  (head patterns, `under` condition, and the body of a Boolean clause) holds, a
  higher-priority candidate applies first, or the guard cannot hold at all. The
  report names the clause, file and line, and the earlier clauses that take its
  inputs. A clause after an unguarded clause of the same tier, a guard repeated
  further down, and a guard such as `x > 5 && x < 3` are all unreachable. When
  the clauses that take its inputs give the same result it would, the clause is
  only redundant.
- **Shadowed with a different result.** An unreachable clause whose inputs an
  earlier candidate of the same tier takes and, for some input, decides
  differently: two clauses rule on the same facts with different results and
  source order silently settles it. The report names the clause, the clauses
  that take its inputs, the earlier clause source order selects, a witness
  input, and both results at that input. A clause taken by a higher tier (an
  exception over a guarded default, say) is that tier's deliberate override and
  stays a plain unreachable clause. When the results cannot be compared (a
  result outside the encoding, or the solver gives up), the clause is reported
  as unreachable and listed with the reason under "Overlap with earlier
  same-tier clauses not checked".
- **Overlapping guards.** Two reachable candidates of one tier can both apply
  to the same input and select different results, so source order silently
  picks the first. The report names both clauses and a witness input. An
  earlier guard that is a special case of a later one (a specific head pattern
  before a general one, `x > 1000` before `x > 0`) is ordinary first-match
  refinement and is not reported; an unreachable clause is reported as
  unreachable or shadowed with a different result instead.
- **Gap.** Some input makes no candidate of a value rule apply, so a call with
  it stops with `no value rule matched`. The report lists the family's clauses
  in dispatch order and a witness input: each argument and, for a RuleScope
  rule, each field as `self.<field>`. Values the gap does not depend on are
  shown as `0`, `false` or `""` where the solver allows it. A family with an
  unguarded candidate (a head without patterns or guard) has no gap;
  exceptions and guarded defaults count like any other clause. A Boolean rule
  that answers `False` when no clause applies (see above) has no gap either.

```runa
| band(x: Int) -> 0
| band(x) -> 70 under x > 7
| band(x) -> 80 under x > 8        -- shadowed with a different result: x = 9 gives 70, not 80
| tier(x: Int) -> 0
| tier(x) -> 70 under x > 7
| tier(x) -> 70 under x > 8        -- unreachable, and redundant: same result
| rate(x: Int) -> 1                     -- unreachable: the two guards cover every Int
| rate(x) -> 2 under x > 10
| rate(x) -> 3 under x < 20        -- overlaps the guard above, witness x = 11
| sign(x: Int) -> 1 under x > 0         -- gap: no clause covers x = 0
| sign(x) -> -1 under x < 0
```

A clause reported unreachable never fires for any value of the family's
arguments and RuleScope fields, and a gap's witness is such a value that every
clause misses (Int ranges over the 64-bit values); top-level bindings keep their
declared values. The audit does not know which inputs a model admits: a gap
outside the values a calculation accepts is still reported, and closing it with
a clause or an unguarded default records the decision. A Boolean clause whose
body is the literal `false` only marks a matched head and is not audited. Guards
outside the translatable subset (the same limits as `runa verify`, plus Float
and other values the encoding does not represent) are listed as not analyzed and
counted in the summary, never guessed; a family with such a guard is listed
under gaps not checked, since that guard may cover the input. When Z3 is missing
the report says the check did not run. Each Z3 query has a resource limit
(Z3's `rlimit`, about ten seconds of solving), not a time limit: a query over
it is reported undecided on any machine, so the report does not depend on how
loaded the machine is.

The findings are a review report and do not change the exit status of
`runa audit`. The gate for CI is `runa verify`, which exits 1 for a claim that
reaches a family without an unconditional value; the skipped claim names the
input that family leaves uncovered when the solver finds one:

```text
  ? SMT fallback skipped: partial rule dispatch for `sign` has no unconditional value for SMT
    Gap in sign/1: no clause applies to x = 0
```
