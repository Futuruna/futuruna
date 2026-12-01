//! Enumerating an enum: `values(Type)` (Danish: `værdier(Type)`).
//!
//! The value is the list of the constructors of `Type`, in declaration order,
//! for an enum declared with `#` whose constructors carry no payload:
//! `values(Dom)` with `# Dom = A | B | C` is `[A, B, C]`, a `List(Dom)`. The
//! argument names the type; it is not evaluated. A declaration or binding
//! named `values` is called as written.
//!
//! The checker accepts the call when its one argument names such an enum and
//! records it with the enum's constructors; elaboration writes it as the list
//! literal of those constructors (a shared constructor by its internal name),
//! so the interpreter, generated Rust and WebAssembly, `runa verify` and
//! `runa audit` read `[A, B, C]`. Explore evaluates the checked program before
//! elaboration; its checked resolutions record the call as a builtin and the
//! interpreter evaluates it from the runtime type registry
//! (`Interpreter::eval_enum_values`), with the same result.
//!
//! An Explore domain `vary x in values(Type)` is Explore's own finite type
//! universe (it also enumerates `Bool`, `Option(T)` and records) and is not
//! an ordinary call.

use super::unit_types::{rewrite_stmts, ProgramRewrite};
use super::*;

/// The builtin's English name.
pub const ENUM_VALUES: &str = "values";

/// A checked `values(Type)`: the enum and its constructors in declaration
/// order.
#[derive(Debug, Clone)]
pub(crate) struct EnumValues {
    owner: String,
    constructors: Vec<String>,
}

/// How an enum's constructors were declared, for `values(Type)`: whether
/// the declaration takes constructors from another type (`except`), and the
/// names written as bare variants, which may name an included type.
#[derive(Debug, Clone, Default)]
pub(crate) struct EnumDeclaration {
    except: bool,
    bare_variants: Vec<String>,
}

impl EnumDeclaration {
    pub(crate) fn of(variants: &[Variant], except_from: bool) -> Self {
        Self {
            except: except_from,
            bare_variants: variants
                .iter()
                .filter(|variant| variant.from_type.as_deref() == Some("__maybe_include"))
                .map(|variant| variant.name.clone())
                .collect(),
        }
    }
}

impl TypeChecker {
    /// Whether a call of `name` is the builtin `values`: no function, rule
    /// or binding in scope has that name.
    pub(super) fn is_enum_values_builtin(
        &self,
        name: &str,
        locals: &BTreeMap<String, String>,
    ) -> bool {
        name == ENUM_VALUES
            && !locals.contains_key(name)
            && !self.user_functions.contains(name)
            && !self.var_defined(name)
    }

    /// The type of `values(Type)`: `List(Type)` when the call is the
    /// builtin over a declared type.
    pub(super) fn enum_values_result(
        &self,
        name: &str,
        args: &[Expr],
        locals: &BTreeMap<String, String>,
    ) -> Option<String> {
        if !self.is_enum_values_builtin(name, locals) {
            return None;
        }
        let [argument] = args else {
            return None;
        };
        let ExprKind::Var(owner) = &argument.kind else {
            return None;
        };
        (self.types.contains(owner) && !locals.contains_key(owner))
            .then(|| format!("List({owner})"))
    }

    /// The name the source writes for the builtin: `values`, or `værdier`
    /// in a Danish file.
    fn enum_values_spelling(&self, function: &Expr) -> String {
        let span = function.span;
        if span.is_dummy() {
            return ENUM_VALUES.to_string();
        }
        let written = self
            .source_text
            .chars()
            .skip(span.start)
            .take(span.end.saturating_sub(span.start))
            .collect::<String>();
        if written.is_empty() {
            ENUM_VALUES.to_string()
        } else {
            written
        }
    }

    /// The constructors `values(owner)` lists, in declaration order, or why
    /// `owner` has no such list.
    pub(crate) fn enum_values_constructors(
        &self,
        owner: &str,
        spelling: &str,
    ) -> Result<Vec<String>, String> {
        if !self.types.contains(owner) || !self.enum_declarations.contains_key(owner) {
            let list = if owner == "Bool" {
                "`[False, True]`"
            } else {
                "a list, such as `[...]`"
            };
            return Err(format!(
                "`{spelling}({owner})` lists the constructors of an enum declared with `#`, and `{owner}` is not one; write the values as {list}"
            ));
        }
        if self
            .type_parameters_by_owner
            .get(owner)
            .is_some_and(|parameters| !parameters.is_empty())
        {
            return Err(format!(
                "`{spelling}({owner})` lists the constructors of an enum without type parameters, and `{owner}` takes type parameters"
            ));
        }
        let declaration = &self.enum_declarations[owner];
        let included = declaration
            .bare_variants
            .iter()
            .find(|variant| *variant != owner && self.enum_declarations.contains_key(*variant));
        if declaration.except || included.is_some() {
            let how = match included {
                Some(included) => format!("includes the constructors of `{included}`"),
                None => "is declared with `except`".to_string(),
            };
            return Err(format!(
                "`{spelling}({owner})` lists the constructors an enum declares itself, and `{owner}` {how}; declare its constructors one by one"
            ));
        }
        let constructors = self.constructors_of(owner);
        if let [(constructor, signature)] = constructors.as_slice() {
            if constructor == owner && signature.arity() > 0 {
                return Err(format!(
                    "`{spelling}({owner})` lists the constructors of an enum whose constructors carry no payload, and `{owner}` is a record with fields"
                ));
            }
        }
        let carrying = constructors
            .iter()
            .filter(|(_, signature)| signature.arity() > 0)
            .map(|(constructor, _)| format!("`{constructor}`"))
            .collect::<Vec<_>>();
        if !carrying.is_empty() {
            return Err(format!(
                "`{spelling}({owner})` lists the constructors of an enum whose constructors carry no payload, and {} of `{owner}` {}; a value of `{owner}` is more than its constructor",
                carrying.join(", "),
                if carrying.len() == 1 {
                    "carries a payload"
                } else {
                    "carry a payload"
                }
            ));
        }
        Ok(constructors
            .into_iter()
            .map(|(constructor, _)| constructor)
            .collect())
    }

    /// Check `values(Type)` and record it for elaboration. Returns true when
    /// the call is the builtin.
    pub(super) fn check_enum_values_call(
        &mut self,
        expr: &Expr,
        function: &Expr,
        args: &[Expr],
    ) -> bool {
        let ExprKind::Var(name) = &function.kind else {
            return false;
        };
        if !self.is_enum_values_builtin(name, &BTreeMap::new()) {
            return false;
        }
        let spelling = self.enum_values_spelling(function);
        let [argument] = args else {
            self.error_at_expr(
                expr,
                format!(
                    "`{spelling}(Type)` takes the name of one enum type, got {} arguments",
                    args.len()
                ),
            );
            return true;
        };
        let owner = match &argument.kind {
            ExprKind::Var(owner) if self.types.contains(owner) && !self.var_defined(owner) => {
                owner.clone()
            }
            ExprKind::Var(constructor) if self.constructor_signatures.contains_key(constructor) => {
                let owners = self.constructor_owners(constructor);
                let hint = match owners.as_slice() {
                    [owner] => {
                        format!("; write `{spelling}({owner})` for every constructor of `{owner}`")
                    }
                    _ => String::new(),
                };
                self.error_at_expr(
                    argument,
                    format!(
                        "`{spelling}(Type)` takes the name of an enum type, and `{constructor}` is a constructor{hint}"
                    ),
                );
                return true;
            }
            ExprKind::Var(value) if self.var_defined(value) => {
                self.error_at_expr(
                    argument,
                    format!(
                        "`{spelling}(Type)` takes the name of an enum type, and `{value}` is a value"
                    ),
                );
                return true;
            }
            ExprKind::Var(unknown) => {
                self.error_at_expr(
                    argument,
                    format!(
                        "`{spelling}(Type)` takes the name of an enum type, and no type `{unknown}` is declared"
                    ),
                );
                return true;
            }
            ExprKind::App(function, _) if matches!(&function.kind, ExprKind::Var(owner) if self.types.contains(owner)) =>
            {
                self.error_at_expr(
                    argument,
                    format!(
                        "`{spelling}(Type)` lists the constructors of an enum without type parameters, such as `{spelling}(Status)`; a type applied to arguments has no such list"
                    ),
                );
                return true;
            }
            _ => {
                self.error_at_expr(
                    argument,
                    format!(
                        "`{spelling}(Type)` takes the name of an enum type, such as `{spelling}(Status)`"
                    ),
                );
                return true;
            }
        };
        let constructors = match self.enum_values_constructors(&owner, &spelling) {
            Ok(constructors) => constructors,
            Err(message) => {
                self.error_at_expr(argument, message);
                return true;
            }
        };
        if expr.span.is_dummy() {
            self.error_at_expr(
                expr,
                format!("`{spelling}({owner})` needs a position in the source to be elaborated; write it in the source"),
            );
            return true;
        }
        self.enum_values
            .entry(self.unit_conversion_module.clone())
            .or_default()
            .insert(
                (expr.span.start, expr.span.end),
                EnumValues {
                    owner,
                    constructors,
                },
            );
        true
    }

    /// Whether a checked `values(Type)` waits for elaboration.
    pub(crate) fn has_enum_values(&self) -> bool {
        !self.enum_values.is_empty()
    }

    /// Write every checked `values(Type)` as the list of its constructors,
    /// in the root program and in each imported file. A constructor is named
    /// as elaboration names it (a shared constructor by its internal name).
    /// The list keeps the call's source span.
    pub(crate) fn elaborate_enum_values(
        &mut self,
        root: &[Stmt],
        elaboration: &mut ConstructorElaboration,
    ) {
        for (module, calls) in std::mem::take(&mut self.enum_values) {
            let lists = calls
                .into_iter()
                .map(|(span, call)| {
                    let constructors = call
                        .constructors
                        .iter()
                        .map(|constructor| {
                            let identity =
                                self.constructor_identity_owner(&call.owner, constructor);
                            elaboration.constructor_runtime_name(&identity, constructor)
                        })
                        .collect();
                    (span, constructors)
                })
                .collect();
            let mut rewrite = EnumValuesElaboration { lists };
            elaboration.rewrite_file(module.as_deref(), root, |statements| {
                rewrite_stmts(statements, &mut rewrite)
            });
        }
    }
}

/// The checked `values(Type)` calls of one file, by source span: the
/// runtime names of the constructors. Each is rewritten once.
struct EnumValuesElaboration {
    lists: BTreeMap<(usize, usize), Vec<String>>,
}

impl ProgramRewrite for EnumValuesElaboration {
    fn expr(&mut self, expr: &mut Expr) {
        let ExprKind::App(function, _) = &expr.kind else {
            return;
        };
        if !matches!(&function.kind, ExprKind::Var(name) if name == ENUM_VALUES) {
            return;
        }
        let span = expr.span;
        let Some(constructors) = self.lists.remove(&(span.start, span.end)) else {
            return;
        };
        expr.kind = ExprKind::List(
            constructors
                .into_iter()
                .map(|constructor| Expr::new(ExprKind::Var(constructor), span))
                .collect(),
        );
    }
}

impl Interpreter {
    /// `values(Type)` in a program run as checked, before elaboration
    /// (Explore evaluates its checked program so): the constructors of the
    /// enum in declaration order. `None` when the call is not the builtin:
    /// a binding of that name, or an argument that names no enum whose
    /// constructors carry no payload.
    pub(crate) fn eval_enum_values(&self, arguments: &[Expr], env: &Env) -> Option<Value> {
        if env.get(ENUM_VALUES).is_some() {
            return None;
        }
        let [argument] = arguments else {
            return None;
        };
        let ExprKind::Var(owner) = &argument.kind else {
            return None;
        };
        let namespace = self.namespace_for_env(env);
        self.finite_nullary_variants(&namespace, owner)
            .map(Value::List)
    }
}
