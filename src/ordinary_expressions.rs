//! Ordinary expression diagnostics reuse child type results while walking a
//! binary tree. Re-inferring every prefix of a long sum is quadratic work.

use super::*;

impl TypeChecker {
    pub(super) fn binary_expression_result_type(
        operator: &str,
        left: Option<&str>,
        right: Option<&str>,
    ) -> Option<String> {
        match operator {
            "<" | ">" | "<=" | ">=" | "==" | "!=" | "&&" | "||" => Some("Bool".into()),
            "+" if left == Some("String") || right == Some("String") => Some("String".into()),
            "+" | "-" | "*" | "/"
                if matches!(
                    (left, right),
                    (Some("Int"), Some("Float")) | (Some("Float"), Some("Int"))
                ) =>
            {
                Some("Float".into())
            }
            _ => Self::merge_inferred_type_names(left?, right?),
        }
    }

    /// `_` is a pattern; a statement or binding whose whole value is `_`
    /// has nothing to evaluate. A binding to `_` is the old spelling of an
    /// open fact, which is written `unknown`.
    pub(super) fn reject_wildcard_value(
        &mut self,
        expression: &Expr,
        binding: Option<(&Pat, Option<&Ty>)>,
    ) {
        if !matches!(&expression.kind, ExprKind::Var(name) if name == "_") {
            return;
        }
        let message = match binding {
            Some((Pat::Var(name), ty)) => format!(
                "`_` matches anything in a pattern but has no value here; a value not known yet is written `unknown`, as in `= {name}{} = unknown`",
                ty.map(|ty| format!(": {ty}")).unwrap_or_default()
            ),
            _ => "`_` matches anything in a pattern but has no value here; write a name or a value"
                .to_string(),
        };
        self.error_at_expr(expression, message);
    }

    pub(super) fn check_binary_expression(
        &mut self,
        expression: &Expr,
        in_fn: Option<&str>,
    ) -> Option<String> {
        let ExprKind::BinOp(operator, left, right) = &expression.kind else {
            self.check_expr(expression, in_fn);
            return self.infer_expr_type_name(expression);
        };
        for operand in [left.as_ref(), right.as_ref()] {
            if matches!(&operand.kind, ExprKind::Var(name) if name == "_") {
                self.error_at_expr(
                    operand,
                    format!(
                        "`_` matches anything in a pattern but has no value, so it cannot be an operand of `{operator}`; write a name or a value"
                    ),
                );
            } else if let Some(name) = self.bare_function_name(operand) {
                self.error_at_expr(
                    operand,
                    format!(
                        "`{name}` is a function, so it cannot be an operand of `{operator}`; call it as `{name}(...)`"
                    ),
                );
            }
        }
        let left_type = self.check_binary_expression(left, in_fn);
        let right_type = self.check_binary_expression(right, in_fn);
        if operator == "+" {
            let is_list = |expression: &Expr, type_name: Option<&str>| {
                matches!(expression.kind, ExprKind::List(_))
                    || type_name
                        .is_some_and(|ty| Self::applied_type_argument(ty, "List", 0).is_some())
            };
            if is_list(left, left_type.as_deref()) && is_list(right, right_type.as_deref()) {
                self.error_at_expr(
                    expression,
                    "operator `+` does not concatenate lists; use concat(left, right)".into(),
                );
                // Retain the inferred list type so enclosing operators can
                // still diagnose their operands after this local error.
                return self.binary_result_type(
                    operator,
                    left_type.as_deref(),
                    right_type.as_deref(),
                );
            }
        }
        self.check_operator_operands(
            expression,
            operator,
            left,
            left_type.as_deref(),
            right,
            right_type.as_deref(),
        );
        self.binary_result_type(operator, left_type.as_deref(), right_type.as_deref())
    }

    /// The name of a function or builtin that takes arguments, written bare,
    /// without a call, where no local binding of that name shadows it.
    pub(super) fn bare_function_name<'e>(&self, expression: &'e Expr) -> Option<&'e str> {
        let ExprKind::Var(name) = &expression.kind else {
            return None;
        };
        let arity = self.functions.get(name).or_else(|| self.builtins.get(name));
        // A relation with arguments; one that also takes none may be meant.
        let relation = || {
            let mut arities = self
                .rule_arities
                .range((name.clone(), 0)..=(name.clone(), usize::MAX))
                .map(|(_, arity)| *arity)
                .peekable();
            arities.peek().is_some() && arities.all(|arity| arity > 0)
        };
        // Top-level functions are defined in the outermost scope; a name an
        // inner scope or a top-level binding defines is a value that
        // shadows them.
        let value = match self.scopes.iter().rposition(|scope| scope.contains(name)) {
            Some(0) => self
                .reference_symbols
                .get(name)
                .is_some_and(|kinds| kinds.contains(&ProgramSymbolKind::Binding)),
            Some(_) => true,
            None => false,
        };
        (!value
            && !self.constructors.contains_key(name)
            && (arity.is_some_and(|arity| *arity > 0) || arity.is_none() && relation()))
        .then_some(name.as_str())
    }

    fn ordinary_operand_type(expression: &Expr, inferred: Option<&str>) -> Option<Ty> {
        inferred
            .and_then(|ty| parse_type_annotation(ty).ok())
            .or_else(|| {
                matches!(expression.kind, ExprKind::List(_))
                    .then(|| Ty::App(Box::new(Ty::Name("List".into())), vec![Ty::Hole]))
            })
    }

    // Only reject operands whose outer type is known. Generic parameters and
    // opaque Rust types need their normal call/instantiation checks; missing
    // ordinary type evidence does not establish that an operator is invalid.
    fn ordinary_operand_kind(ty: &Ty) -> Option<&'static str> {
        match ty {
            Ty::Name(name) => match name.as_str() {
                "Int" => Some("Int"),
                "Float" => Some("Float"),
                "Bool" => Some("Bool"),
                "String" => Some("String"),
                "Char" => Some("Char"),
                "Unit" => Some("()"),
                _ => None,
            },
            Ty::Unit => Some("()"),
            Ty::App(head, _) if matches!(head.as_ref(), Ty::Name(name) if matches!(name.as_str(), "List" | "Map" | "Set" | "Tuple" | "Option" | "Result")) => {
                Some("structured")
            }
            Ty::Optional(_) => Some("structured"),
            Ty::Arrow(_, _) => Some("function"),
            Ty::Ref(inner) | Ty::MutRef(inner) | Ty::Shared(inner) => {
                Self::ordinary_operand_kind(inner)
            }
            _ => None,
        }
    }

    /// The operand's type when it is known not to be `Bool`: a scalar,
    /// collection or function type other than `Bool`, or another type declared
    /// in the program (the prelude declares `Bool` itself). Unknown and
    /// generic types are not evidence.
    fn known_non_bool_operand(&self, operand: &Expr, inferred: Option<&str>) -> Option<Ty> {
        let ty = Self::ordinary_operand_type(operand, inferred)?;
        let mut outer = &ty;
        while let Ty::Ref(inner) | Ty::MutRef(inner) | Ty::Shared(inner) = outer {
            outer = inner;
        }
        let declared_name = match outer {
            Ty::Name(name) => Some(name),
            Ty::App(head, _) => match head.as_ref() {
                Ty::Name(name) => Some(name),
                _ => None,
            },
            _ => None,
        };
        let declared =
            declared_name.is_some_and(|name| name != "Bool" && self.types.contains(name));
        (declared || Self::ordinary_operand_kind(outer).is_some_and(|kind| kind != "Bool"))
            .then_some(ty)
    }

    /// Of the types a program declares, only the standard `Date` is ordered,
    /// and only against another date.
    fn unordered_declared_operands(&self, left: Option<&Ty>, right: Option<&Ty>) -> bool {
        let declared = |ty: Option<&Ty>| {
            let mut ty = ty?;
            while let Ty::Ref(inner) | Ty::MutRef(inner) | Ty::Shared(inner) = ty {
                ty = inner;
            }
            let name = match ty {
                Ty::Name(name) => name,
                Ty::App(head, _) => match head.as_ref() {
                    Ty::Name(name) => name,
                    _ => return None,
                },
                _ => return None,
            };
            (Self::ordinary_operand_kind(ty).is_none() && self.types.contains(name))
                .then(|| ty.to_string())
        };
        match (declared(left), declared(right)) {
            (None, None) => false,
            (Some(left), Some(right)) => {
                !(self.is_standard_date(&left) && self.is_standard_date(&right))
            }
            // A date against a value of unknown type is left to the value.
            (Some(declared), None) => !self.is_standard_date(&declared) || right.is_some(),
            (None, Some(declared)) => !self.is_standard_date(&declared) || left.is_some(),
        }
    }

    /// `+` with a String operand is text concatenation. The other operand
    /// must be a scalar with one obvious text form; structured values
    /// (collections, Option/Result, records, streams, functions) need an
    /// explicit `show(...)`. Unknown and generic operand types are left to
    /// instantiation checks.
    fn string_concatenation_rejects(&self, ty: &Ty) -> bool {
        match ty {
            Ty::Name(name) => match name.as_str() {
                "String" | "Int" | "Float" | "Bool" | "Char" => false,
                "Unit" | "List" | "Map" | "Set" | "Tuple" | "Option" | "Result" | "Stream"
                | "Subject" => true,
                other if self.is_unit_type(other) => false,
                other => self.types.contains(other),
            },
            Ty::Unit | Ty::Optional(_) | Ty::Arrow(_, _) => true,
            Ty::App(head, _) => match head.as_ref() {
                Ty::Name(name) => {
                    matches!(
                        name.as_str(),
                        "List"
                            | "Map"
                            | "Set"
                            | "Tuple"
                            | "Option"
                            | "Result"
                            | "Stream"
                            | "Subject"
                    ) || self.types.contains(name)
                }
                _ => false,
            },
            Ty::Ref(inner) | Ty::MutRef(inner) | Ty::Shared(inner) => {
                self.string_concatenation_rejects(inner)
            }
            _ => false,
        }
    }

    /// A `pathof` in `expr` (or in its list literals and `Some`s) rooted at
    /// another type than the `Path(T)` that `ty` holds there: (root, T).
    fn path_root_mismatch(expr: &Expr, ty: &Ty) -> Option<(String, String)> {
        let Ty::App(head, arguments) = ty else {
            return None;
        };
        let Ty::Name(head) = head.as_ref() else {
            return None;
        };
        match (head.as_str(), arguments.as_slice(), &expr.kind) {
            ("Path", [Ty::Name(expected)], _) => {
                let root = pathof_root(expr)?;
                (root != expected).then(|| (root.to_string(), expected.clone()))
            }
            ("List", [inner], ExprKind::List(items)) => items
                .iter()
                .find_map(|item| Self::path_root_mismatch(item, inner)),
            ("Option", [inner], ExprKind::App(function, values)) if values.len() == 1 => {
                matches!(&function.kind, ExprKind::Var(name) if name == "Some")
                    .then(|| Self::path_root_mismatch(&values[0], inner))
                    .flatten()
            }
            _ => None,
        }
    }

    fn check_operator_operands(
        &mut self,
        expression: &Expr,
        operator: &str,
        left: &Expr,
        left_type: Option<&str>,
        right: &Expr,
        right_type: Option<&str>,
    ) {
        // An `Isin` meets an `AccountId` in no comparison; otherwise every
        // operator applies to a named scalar's primitive.
        if self.check_scalar_operands(expression, operator, left, left_type, right, right_type) {
            return;
        }
        let (left_type, right_type) = (
            left_type.map(|ty| self.widen_scalars(ty)),
            right_type.map(|ty| self.widen_scalars(ty)),
        );
        let (left_type, right_type) = (left_type.as_deref(), right_type.as_deref());
        if matches!(operator, "==" | "!=") {
            for (literal, other) in [(right, left_type), (left, right_type)] {
                let Some(other) = other.and_then(|other| parse_type_annotation(other).ok()) else {
                    continue;
                };
                if let Some((found, expected)) = Self::path_root_mismatch(literal, &other) {
                    self.error_at_expr(
                        literal,
                        format!("`pathof({found}::...)` is a path into `{found}`, compared with a `Path({expected})`; write the path from `{expected}`"),
                    );
                    return;
                }
            }
        }
        if self.check_unit_operands(expression, operator, left, left_type, right, right_type)
            || self.check_unit_element_equality(
                expression, operator, left, left_type, right, right_type,
            )
        {
            return;
        }
        let left_ty = Self::ordinary_operand_type(left, left_type);
        let right_ty = Self::ordinary_operand_type(right, right_type);
        let left_kind = left_ty.as_ref().and_then(Self::ordinary_operand_kind);
        let right_kind = right_ty.as_ref().and_then(Self::ordinary_operand_kind);
        let numeric = |kind| matches!(kind, "Int" | "Float");
        let mixed_numbers = matches!(
            (left_kind, right_kind),
            (Some("Int"), Some("Float")) | (Some("Float"), Some("Int"))
        );
        if operator == "+" && (left_kind == Some("String") || right_kind == Some("String")) {
            let other = if left_kind == Some("String") {
                right_ty.as_ref()
            } else {
                left_ty.as_ref()
            };
            if let Some(other) = other.filter(|ty| self.string_concatenation_rejects(ty)) {
                self.error_at_expr(
                    expression,
                    format!(
                        "operator `+` joins a String only with String, Int, Float, Bool or Char, not `{other}`; convert the value with show(...)"
                    ),
                );
            }
            return;
        }
        let invalid = match operator {
            "+" => left_kind
                .zip(right_kind)
                .is_some_and(|(l, r)| !numeric(l) || !numeric(r)),
            "-" | "*" | "/" | "%" => {
                left_kind.is_some_and(|kind| !numeric(kind))
                    || right_kind.is_some_and(|kind| !numeric(kind))
                    || (operator == "%" && mixed_numbers)
            }
            "==" | "!=" => left_kind.zip(right_kind).is_some_and(|(l, r)| l != r),
            "<" | ">" | "<=" | ">=" => {
                left_kind.zip(right_kind).is_some_and(|(l, r)| {
                    !(numeric(l) && numeric(r) || l == r && matches!(l, "String" | "Char"))
                }) || self.unordered_declared_operands(left_ty.as_ref(), right_ty.as_ref())
            }
            "&&" | "||" => {
                self.known_non_bool_operand(left, left_type).is_some()
                    || self.known_non_bool_operand(right, right_type).is_some()
            }
            _ => false,
        };
        if invalid {
            let type_name = |ty: Option<&Ty>| {
                ty.map(ToString::to_string)
                    .unwrap_or_else(|| "unknown".into())
            };
            let is_option = |ty: Option<&Ty>| matches!(ty, Some(Ty::App(head, _)) if matches!(head.as_ref(), Ty::Name(name) if name == "Option"));
            let hint = if mixed_numbers {
                "; use to_float to give both operands type Float"
            } else if !matches!(operator, "==" | "!=")
                && (is_option(left_ty.as_ref()) || is_option(right_ty.as_ref()))
            {
                "; an `Option` may be `None`: take its value with `match` or `unwrap_or(value, default)` first"
            } else if dates::is_ordering_operator(operator) {
                "; numbers, String, Char and Date are ordered"
            } else {
                ""
            };
            self.error_at_expr(
                expression,
                format!(
                    "unsupported operands for operator `{operator}`: `{}` and `{}`{hint}",
                    type_name(left_ty.as_ref()),
                    type_name(right_ty.as_ref()),
                ),
            );
        }
    }

    pub(super) fn check_unary_expression(&mut self, expression: &Expr, in_fn: Option<&str>) {
        let ExprKind::UnOp(operator, operand) = &expression.kind else {
            return;
        };
        self.check_expr(operand, in_fn);
        let inferred = self.infer_expr_type_name(operand);
        let invalid = match operator.as_str() {
            "!" => self.known_non_bool_operand(operand, inferred.as_deref()),
            "-" | "+" => Self::ordinary_operand_type(operand, inferred.as_deref()).filter(|ty| {
                Self::ordinary_operand_kind(ty).is_some_and(|kind| !matches!(kind, "Int" | "Float"))
            }),
            _ => None,
        };
        if let Some(ty) = invalid {
            self.error_at_expr(
                expression,
                format!("unsupported operands for operator `{operator}`: `{ty}`"),
            );
        }
    }

    pub(super) fn check_if_condition(&mut self, condition: &Expr, in_fn: Option<&str>) {
        self.check_expr(condition, in_fn);
        let inferred = self.infer_expr_type_name(condition);
        if let Some(ty) = self.known_non_bool_operand(condition, inferred.as_deref()) {
            self.error_at_expr(
                condition,
                format!("if condition must return Bool, got `{ty}`"),
            );
        }
    }

    /// A builtin whose first argument is a list, called with a number, Bool or
    /// Char there, fails in either backend; say so before generated Rust does.
    pub(super) fn check_list_first_argument(&mut self, name: &str, args: &[Expr]) {
        let Some(first) = args.first() else { return };
        let Some(actual) = self.infer_expr_type_name(first) else {
            return;
        };
        if matches!(actual.as_str(), "Int" | "Float" | "Bool" | "Char") {
            self.error_at_expr(
                first,
                format!("`{name}` expects a List as its first argument, got {actual}"),
            );
        }
    }

    /// `not(value)` negates a `Bool`.
    pub(super) fn check_not_argument(&mut self, argument: &Expr) {
        let inferred = self.infer_expr_type_name(argument);
        if let Some(ty) = self.known_non_bool_operand(argument, inferred.as_deref()) {
            self.error_at_expr(argument, format!("`not` expects `Bool`, got `{ty}`"));
        }
    }

    /// `= x <- e` unwraps a `Result` or `Option` (returning early on `Err` or
    /// `None`) or resumes from an effect operation. Returns the bound value's
    /// type when it is known.
    pub(super) fn check_monadic_bind_operand(&mut self, operand: &Expr) -> Option<String> {
        if let ExprKind::App(function, _) = &operand.kind {
            if let ExprKind::Var(operation) = &function.kind {
                if is_builtin_effect(operation)
                    || self
                        .effect_ops
                        .values()
                        .any(|operations| operations.contains_key(operation))
                {
                    return None;
                }
            }
        }
        let actual = self.ordinary_expression_type(operand)?;
        let mut ty = parse_type_annotation(&actual).ok()?;
        while let Ty::Ref(inner) | Ty::MutRef(inner) | Ty::Shared(inner) = ty {
            ty = *inner;
        }
        let inner = match &ty {
            Ty::Optional(inner) => Some(inner.as_ref().clone()),
            Ty::App(head, arguments) if matches!(head.as_ref(), Ty::Name(name) if name == "Result" || name == "Option") => {
                arguments.first().cloned()
            }
            Ty::Name(name) if name == "Result" || name == "Option" => None,
            Ty::Var(_) | Ty::Hole => return None,
            _ => {
                self.error_at_expr(
                    operand,
                    format!(
                        "`<-` needs a `Result` or `Option` value, got `{actual}`; bind a plain value with `= name = ...`"
                    ),
                );
                return None;
            }
        };
        inner
            .filter(|inner| !matches!(inner, Ty::Var(_) | Ty::Hole))
            .map(|inner| Self::canonical_explore_ty_name(&inner))
    }
}
