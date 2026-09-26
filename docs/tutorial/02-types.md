---
feature_stage: stable
feature_stage_surfaces:
  - core-language-syntax
---

# 2. Types and Pattern Matching

## Structs

```runa
# Point(x: Float, y: Float)

= p = Point(3.0, 4.0)
@ print("x = " + show(p.x))
@ print("y = " + show(p.y))
```

Structs are defined with `#` and constructed by name. Fields are accessed with dot notation.

## Enums (Algebraic Data Types)

```runa
# Shape = Circle(Float) | Rectangle(Float, Float) | Triangle(Float, Float, Float)

> area(s: Shape) -> Float {
    match s {
        | Circle(r) -> 3.14159 * r * r
        | Rectangle(w, h) -> w * h
        | Triangle(a, b, c) -> {
            = s = (a + b + c) / 2.0
            sqrt(s * (s - a) * (s - b) * (s - c))
        }
    }
}

@ print(show(area(Circle(5.0))))
@ print(show(area(Rectangle(3.0, 4.0))))
```

Pattern matching with `|` arms is how you work with enums. The compiler checks for exhaustiveness — miss a variant and you get an error.

For named-field variants, a match on a named local can use tag-only arms and
access fields through the refined subject:

```runa
# Expr = Lit(value: String) | Add(left: Expr, right: Expr) | Var(name: String)

> render(e: Expr) -> String {
    match e {
        | Lit -> show(e.value)
        | Add -> render(e.left) + render(e.right)
        | Var -> e.name
    }
}
```

This shorthand only refines a named match subject. If the scrutinee is an
expression, destructure fields explicitly:

```runa
match parse_expr(src) {
    | Lit(value: n) -> show(n)
    | Add(left: l, right: r) -> render(l) + render(r)
    | Var(name: n) -> n
}
```

## Option and Result

```runa
> safe_divide(a: Int, b: Int) -> Result(Int, String) {
    if b == 0 { Err("division by zero") }
    else { Ok(a / b) }
}

-- Monadic bind: unwrap or early-return
> compute(x: Int, y: Int) -> Result(Int, String) {
    = c <- safe_divide(x, y)
    Ok(c * 2)
}
@ print(show(compute(42, 2)))  -- Ok(42)
@ print(show(compute(42, 0)))  -- Err(division by zero)
```

The `<-` operator unwraps `Ok`/`Some` or returns early on `Err`/`None`. Its
operand must return `Result` or `Option`; plain values use `=`. In particular,
the builtin `parse_int` returns an `Int`, so it cannot propagate a parse error
through `<-`.

## Next

[3. Functions](03-functions.md)
