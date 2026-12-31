//! Ordinary calls follow the nearest lexical binder. These contracts diagnose
//! source mistakes and grant no purity, totality, or proof authority.

use super::*;

#[derive(Clone)]
pub(super) enum DeclaredCallable {
    Function(Vec<Param>),
    Rule(BTreeSet<usize>),
}

#[derive(Clone, Default)]
pub(super) struct CallableBinding {
    declaration: Option<DeclaredCallable>,
    pub(super) is_value: bool,
    /// The closure literal bound to this name: calls check their arguments
    /// against its declared parameter types and judge its body with the
    /// types of the arguments given to its untyped parameters.
    pub(super) closure: Option<Expr>,
}

impl CallableBinding {
    pub(super) fn declaration(declaration: DeclaredCallable) -> Self {
        Self {
            declaration: Some(declaration),
            is_value: false,
            closure: None,
        }
    }
}

impl TypeChecker {
    /// After `= name = |params| body`, calls of `name` check their
    /// arguments against the closure's parameters.
    pub(super) fn record_closure_binding(&mut self, name: &str, value: &Expr) {
        if !matches!(value.kind, ExprKind::Lambda(..)) {
            return;
        }
        if let Some(binding) = self
            .ordinary_callable_scopes
            .last_mut()
            .and_then(|scope| scope.get_mut(name))
        {
            binding.closure = Some(value.clone());
        }
    }

    /// The closure literal the nearest binder of `name` holds.
    fn bound_closure(&self, name: &str) -> Option<Expr> {
        let index = self.scopes.iter().rposition(|names| names.contains(name))?;
        self.ordinary_callable_scopes
            .get(index)?
            .get(name)?
            .closure
            .clone()
    }

    pub(super) fn define_rule_callable(&mut self, name: &str, arity: usize) {
        let existing = self
            .ordinary_callable_scopes
            .last()
            .and_then(|scope| scope.get(name))
            .and_then(|binding| binding.declaration.clone());
        self.define_var(name);
        let declaration = match existing {
            // Ordinary functions take precedence over same-named rule families.
            Some(function @ DeclaredCallable::Function(_)) => function,
            Some(DeclaredCallable::Rule(mut arities)) => {
                arities.insert(arity);
                DeclaredCallable::Rule(arities)
            }
            None => DeclaredCallable::Rule(BTreeSet::from([arity])),
        };
        self.ordinary_callable_scopes
            .last_mut()
            .unwrap()
            .insert(name.into(), CallableBinding::declaration(declaration));
    }

    /// Some(None) is a value binder: it hides outer callable declarations even
    /// when its type is unknown. None means that no lexical binder was found.
    fn ordinary_callable(
        &self,
        name: &str,
        call_arity: Option<usize>,
    ) -> Option<Option<DeclaredCallable>> {
        // A RuleScope field and a rule of the same scope may share a name:
        // projection reads the field and call syntax calls the rule
        // (docs/rfcs/typed-program-references.md). Any other field, like a
        // parameter, hides a function or rule of its name outside the scope.
        if let Some(scope) = self.active_rule_scope_inference.as_ref() {
            let is_field = self
                .type_fields
                .get(scope)
                .is_some_and(|fields| fields.contains(name));
            if let Some(arity) = self
                .rule_scope_methods
                .get(scope)
                .and_then(|methods| methods.get(name))
                .filter(|arity| call_arity.is_none_or(|requested| requested == **arity))
                .filter(|_| is_field)
            {
                return Some(Some(DeclaredCallable::Rule(BTreeSet::from([*arity]))));
            }
        }
        for (index, names) in self.scopes.iter().enumerate().rev() {
            if index == 0 {
                if let Some(scope) = self.active_rule_scope_inference.as_ref() {
                    if let Some(arity) = self
                        .rule_scope_methods
                        .get(scope)
                        .and_then(|methods| methods.get(name))
                        .filter(|arity| call_arity.is_none_or(|requested| requested == **arity))
                    {
                        return Some(Some(DeclaredCallable::Rule(BTreeSet::from([*arity]))));
                    }
                    if self
                        .rule_scope_value_methods
                        .get(scope)
                        .is_some_and(|methods| methods.contains_key(name))
                    {
                        // The existing RuleScope method checker owns this call.
                        return None;
                    }
                }
            }
            if names.contains(name) {
                return Some(
                    self.ordinary_callable_scopes
                        .get(index)
                        .and_then(|scope| scope.get(name))
                        .filter(|binding| !binding.is_value)
                        .and_then(|binding| binding.declaration.clone()),
                );
            }
        }
        None
    }

    pub(super) fn check_ordinary_call(
        &mut self,
        call: &Expr,
        name: &str,
        arguments: &[Expr],
    ) -> bool {
        let Some(mut target) = self.ordinary_callable(name, Some(arguments.len())) else {
            return false;
        };
        if target.is_none() {
            let binder = self
                .scopes
                .iter()
                .zip(&self.var_types)
                .enumerate()
                .rev()
                .find(|(_, (names, _))| names.contains(name));
            let declared = binder.and_then(|(_, (_, types))| types.get(name)).cloned();
            let ty = declared
                .as_deref()
                .and_then(|ty| parse_type_annotation(ty).ok());
            let top_level = binder.is_some_and(|(index, _)| index == 0);
            if ty.as_ref().is_some_and(Self::ordinary_non_callable_type) && !top_level {
                // A parameter, a binding in a body or a rule-scope field is
                // the nearest binder: the call means it, whatever function
                // or rule the name has outside, and it holds no function.
                self.error_at_expr(
                    call,
                    format!(
                        "value `{name}` is not callable: here `{name}` is a parameter, local binding or rule-scope field of type `{}`{}; rename it or the function",
                        declared.unwrap_or_default(),
                        if self.functions.contains_key(name) {
                            format!(", which hides the function or rule `{name}`")
                        } else {
                            String::new()
                        }
                    ),
                );
                return true;
            } else if ty.as_ref().is_some_and(Self::ordinary_non_callable_type) {
                // A scalar top-level binding of a declared function's or
                // rule's name (`= tax = tax(case)`) leaves calls to it.
                target = self
                    .ordinary_callable_scopes
                    .iter()
                    .rev()
                    .filter_map(|scope| scope.get(name))
                    .find_map(|binding| binding.declaration.clone());
                if target.is_none() && !self.functions.contains_key(name) {
                    self.error_at_expr(call, format!("value `{name}` is not callable"));
                }
            } else {
                self.check_closure_call_arguments(name, arguments);
            }
        }
        match target {
            Some(DeclaredCallable::Rule(arities)) if !arities.contains(&arguments.len()) => {
                let arities = arities
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ");
                self.error_at_expr(
                    call,
                    format!(
                        "rule `{name}` has no {}-argument form; declared arities: {arities}",
                        arguments.len()
                    ),
                );
            }
            Some(DeclaredCallable::Function(parameters)) if parameters.len() != arguments.len() => {
                let dispatch_note = if self
                    .function_arities
                    .get(name)
                    .is_some_and(|arities| arities.len() > 1)
                {
                    "; ordinary runtime functions resolve by bare name, not by overloaded arity"
                } else {
                    ""
                };
                self.error_at_expr(
                    call,
                    format!(
                        "`{name}` expects {} argument{} but got {}{dispatch_note}",
                        parameters.len(),
                        if parameters.len() == 1 { "" } else { "s" },
                        arguments.len()
                    ),
                );
            }
            Some(DeclaredCallable::Function(_))
                if self.check_unit_preserving_call(name, arguments) => {}
            Some(DeclaredCallable::Function(parameters)) => {
                let names = parameters
                    .iter()
                    .map(|p| Some(p.name.clone()))
                    .collect::<Vec<_>>();
                if let Some(ordered) = Self::canonical_ordered_arguments(arguments, &names) {
                    let mut substitutions = BTreeMap::new();
                    for (parameter, argument) in parameters.iter().zip(ordered) {
                        let Some(expected) = parameter.ty.as_ref() else {
                            continue;
                        };
                        if self.unit_literal_fits(argument, expected) {
                            continue;
                        }
                        let Some(actual) = self.ordinary_expression_type(argument) else {
                            continue;
                        };
                        let Ok(actual_ty) = parse_type_annotation(&actual) else {
                            continue;
                        };
                        if !self.ordinary_argument_matches(&actual_ty, expected, &mut substitutions)
                        {
                            self.error_at_expr(
                                argument,
                                format!(
                                    "argument `{}` to `{name}` expects `{}`, got `{actual}`{}",
                                    parameter.name,
                                    Self::canonical_explore_ty_name(expected),
                                    self.numeric_conversion_hint(&actual_ty, expected)
                                ),
                            );
                        }
                    }
                }
            }
            Some(DeclaredCallable::Rule(_)) => self.check_rule_call_argument_types(name, arguments),
            _ => {}
        }
        true
    }

    /// A closure bound to a name takes arguments of its declared parameter
    /// types; an `Int` is not a `Float`. An untyped parameter has the type of
    /// its argument, so the body is judged again with it: `|x| x + a` called
    /// with a `Micro` adds a `Micro` to `a`.
    fn check_closure_call_arguments(&mut self, name: &str, arguments: &[Expr]) {
        if has_named_args(arguments) {
            return;
        }
        let Some(closure) = self.bound_closure(name) else {
            return;
        };
        let ExprKind::Lambda(parameters, _) = &closure.kind else {
            return;
        };
        if parameters.len() != arguments.len() {
            return;
        }
        let mut substitutions = BTreeMap::new();
        let mut argument_types = vec![None; parameters.len()];
        for (index, (parameter, argument)) in parameters.iter().zip(arguments).enumerate() {
            let Some(expected) = &parameter.ty else {
                // A number written in the source takes the unit the body
                // needs, so it gives the parameter no type.
                if !Self::is_unitless_literal(argument) {
                    argument_types[index] = self
                        .ordinary_expression_type(argument)
                        .filter(|actual| Self::is_concrete_type_name(actual));
                }
                continue;
            };
            if self.unit_literal_fits(argument, expected) {
                continue;
            }
            let Some(actual) = self.ordinary_expression_type(argument) else {
                continue;
            };
            let Ok(actual_ty) = parse_type_annotation(&actual) else {
                continue;
            };
            if self.ordinary_argument_matches(&actual_ty, expected, &mut substitutions) {
                continue;
            }
            self.error_at_expr(
                argument,
                format!(
                    "argument {} to `{name}` expects `{}`, got `{actual}`{}",
                    index + 1,
                    Self::canonical_explore_ty_name(expected),
                    self.numeric_conversion_hint(&actual_ty, expected)
                ),
            );
        }
        if argument_types.iter().any(Option::is_some) {
            let given = argument_types
                .iter()
                .map(|ty| ty.as_deref().unwrap_or("_"))
                .collect::<Vec<_>>()
                .join(", ");
            self.push_context(format!("in closure `{name}` called with ({given})"));
            self.check_callback_lambda_again(&closure, &argument_types);
            self.pop_context();
        }
    }

    /// Judge a callback body again with more of its parameters known. A
    /// mistake the first judgement already reported is not reported twice.
    pub(super) fn check_callback_lambda_again(
        &mut self,
        callback: &Expr,
        parameter_types: &[Option<String>],
    ) {
        let start = self.diagnostics.len();
        self.check_callback_lambda(callback, parameter_types, None);
        let fresh = self.diagnostics.split_off(start);
        for diagnostic in fresh {
            if !self
                .diagnostics
                .iter()
                .any(|known| known.span == diagnostic.span && known.message == diagnostic.message)
            {
                self.diagnostics.push(diagnostic);
            }
        }
    }

    /// A type with no hole and no type variable in it.
    pub(super) fn is_concrete_type_name(type_name: &str) -> bool {
        fn concrete(ty: &Ty) -> bool {
            match ty {
                Ty::Hole | Ty::Var(_) => false,
                Ty::Name(_) | Ty::Unit => true,
                Ty::App(head, arguments) => concrete(head) && arguments.iter().all(concrete),
                Ty::Arrow(input, output) => concrete(input) && concrete(output),
                Ty::Ref(inner) | Ty::MutRef(inner) | Ty::Shared(inner) | Ty::Optional(inner) => {
                    concrete(inner)
                }
            }
        }
        parse_type_annotation(type_name)
            .is_ok_and(|ty| concrete(&ty) && !TypeChecker::canonical_type_contains_variable(&ty))
    }

    /// Every clause of a rule family declares one type per typed parameter
    /// position, so an argument of another type matches no clause.
    fn check_rule_call_argument_types(&mut self, name: &str, arguments: &[Expr]) {
        if has_named_args(arguments)
            || self
                .active_rule_scope_inference
                .as_ref()
                .is_some_and(|scope| {
                    self.rule_scope_methods
                        .get(scope)
                        .is_some_and(|methods| methods.contains_key(name))
                })
        {
            return;
        }
        let key = (name.to_string(), arguments.len());
        let Some(parameter_types) = self.rule_param_types_by_arity.get(&key).cloned() else {
            return;
        };
        let parameter_names = self.function_params_by_arity.get(&key).cloned();
        let mut substitutions = BTreeMap::new();
        for (index, (expected, argument)) in parameter_types.iter().zip(arguments).enumerate() {
            let Some(expected) = expected else {
                continue;
            };
            if self.unit_literal_fits(argument, expected) {
                continue;
            }
            let Some(actual) = self.ordinary_expression_type(argument) else {
                continue;
            };
            let Ok(actual_ty) = parse_type_annotation(&actual) else {
                continue;
            };
            if self.ordinary_argument_matches(&actual_ty, expected, &mut substitutions) {
                continue;
            }
            let parameter = parameter_names
                .as_ref()
                .and_then(|names| names.get(index))
                .map(|parameter| format!("`{parameter}`"))
                .unwrap_or_else(|| (index + 1).to_string());
            self.error_at_expr(
                argument,
                format!(
                    "argument {parameter} to `{name}` expects `{}`, got `{actual}`{}",
                    Self::canonical_explore_ty_name(expected),
                    self.numeric_conversion_hint(&actual_ty, expected)
                ),
            );
        }
    }

    /// Positional constructor arguments have the declared field types. An
    /// `Int` is not a `Float`: numeric conversion is explicit.
    pub(super) fn check_positional_constructor_arguments(
        &mut self,
        name: &str,
        arguments: &[Expr],
    ) {
        let Some(signature) = self.constructor_signature_for_args(name, arguments) else {
            return;
        };
        let mut substitutions = BTreeMap::new();
        for ((field, field_ty), argument) in signature
            .fields
            .iter()
            .zip(&signature.field_tys)
            .zip(arguments)
        {
            let Some(expected) = field_ty
                .as_deref()
                .and_then(|ty| parse_type_annotation(ty).ok())
            else {
                continue;
            };
            if self.unit_literal_fits(argument, &expected) {
                continue;
            }
            let Some(actual) = self.ordinary_expression_type(argument) else {
                continue;
            };
            let Ok(actual_ty) = parse_type_annotation(&actual) else {
                continue;
            };
            if !self.ordinary_argument_matches(&actual_ty, &expected, &mut substitutions) {
                self.error_at_expr(
                    argument,
                    format!(
                        "constructor `{name}` field `{field}` expects `{}`, got `{actual}`{}",
                        Self::canonical_explore_ty_name(&expected),
                        self.numeric_conversion_hint(&actual_ty, &expected)
                    ),
                );
            }
        }
    }

    /// A binding's declared type holds for its value, whatever expression
    /// computes it: a call, a rule call, a field, an `if` or a `match`.
    pub(super) fn check_declared_binding_value(&mut self, declared: &Ty, value: &Expr) {
        if self.unit_literal_fits(value, declared) {
            return;
        }
        // `= legacy: Legacy = Shared` where `Shared` has fields: the bare
        // name is the constructor function, not a `Legacy`.
        if let (ExprKind::Var(name), Ty::Name(_) | Ty::App(..)) = (&value.kind, declared) {
            let parent = declared.to_string();
            if let Some(signature) = self
                .constructor_signature_for_parent(name, Some(&parent))
                .filter(|signature| signature.arity() > 0)
            {
                let fields = signature
                    .fields
                    .iter()
                    .map(|field| format!("{field} = ..."))
                    .collect::<Vec<_>>()
                    .join(", ");
                self.error_at_expr(
                    value,
                    format!(
                        "`{name}` takes fields, so on its own it is a constructor, not a `{parent}`; build the value with `{name}({fields})`"
                    ),
                );
                return;
            }
        }
        let Some(actual) = self.ordinary_expression_type(value) else {
            return;
        };
        let Ok(actual_ty) = parse_type_annotation(&actual) else {
            return;
        };
        if !self.ordinary_argument_matches(&actual_ty, declared, &mut BTreeMap::new()) {
            self.error_at_expr(
                value,
                format!(
                    "type mismatch: binding expects `{}` but expression has `{actual}`{}",
                    Self::canonical_explore_ty_name(declared),
                    self.numeric_conversion_hint(&actual_ty, declared)
                ),
            );
        }
    }

    pub(super) fn numeric_conversion_hint(&self, actual: &Ty, expected: &Ty) -> String {
        match (actual, expected) {
            (Ty::Name(actual), Ty::Name(expected)) if actual == "Int" && expected == "Float" => {
                "; write a Float literal such as `25.0` or convert with `to_float`".to_string()
            }
            (Ty::Name(actual), Ty::Name(expected)) if self.scalar_primitive(expected).is_some() => {
                self.scalar_mismatch_hint(actual, expected)
            }
            (Ty::Name(actual), Ty::Name(expected))
                if actual == "Int" && self.is_unit_type(expected) =>
            {
                format!("; write `{expected}(n)` when the number is an amount in `{expected}`")
            }
            (Ty::Name(actual), Ty::Name(expected))
                if self.is_unit_type(actual) && expected == "Int" =>
            {
                "; take the unit off with `Int(...)`".to_string()
            }
            (Ty::Name(actual), Ty::Name(expected))
                if self.is_unit_type(actual) && self.is_unit_type(expected) =>
            {
                match self.scaled_conversion_advice(actual, expected) {
                    Some(advice) => format!(
                        "; `{actual}` and `{expected}` are different units: convert with {advice}"
                    ),
                    None => format!(
                        "; `{actual}` and `{expected}` are different units: state the conversion in a function that uses `Int(...)` and `{expected}(...)`"
                    ),
                }
            }
            _ => String::new(),
        }
    }

    /// Types of the lexical bindings in scope; untyped binders shadow outer
    /// declarations with an unknown type.
    fn ordinary_locals(&self) -> BTreeMap<String, String> {
        let mut locals = BTreeMap::new();
        for (names, types) in self.scopes.iter().zip(&self.var_types).skip(1) {
            for name in names {
                locals.insert(
                    name.clone(),
                    types
                        .get(name)
                        .cloned()
                        .unwrap_or_else(|| CHECKED_UNTYPED_SHADOW_TYPE_TOMBSTONE.into()),
                );
            }
        }
        locals
    }

    /// The result type of a collection builtin's one-element callback, when
    /// the checker knows it: a lambda's body is judged with its parameter
    /// typed as the list's element.
    fn collection_callback_result_type(
        &mut self,
        collection: &Expr,
        callback: &Expr,
    ) -> Option<String> {
        let locals = self.ordinary_locals();
        match &callback.kind {
            ExprKind::Lambda(params, body) => {
                let [param] = params.as_slice() else {
                    return None;
                };
                let element = match param.ty.as_ref() {
                    Some(ty) if !matches!(ty, Ty::Hole) => {
                        Some(Self::canonical_explore_ty_name(ty))
                    }
                    _ => self
                        .infer_expr_type_name_with_locals(collection, &locals)
                        .and_then(|ty| Self::applied_type_argument(&ty, "List", 0)),
                };
                let mut lambda_locals = locals;
                lambda_locals.insert(
                    param.name.clone(),
                    element.unwrap_or_else(|| CHECKED_UNTYPED_SHADOW_TYPE_TOMBSTONE.into()),
                );
                self.infer_expr_type_name_with_locals(body, &lambda_locals)
            }
            _ => self.infer_callable_result_type_with_locals(
                callback,
                1,
                &locals,
                self.active_rule_scope_inference.as_deref(),
            ),
        }
    }

    /// A known callback result type, parsed; `None` while it is unknown or
    /// generic.
    fn known_callback_result_type(result: &str) -> Option<Ty> {
        let result_ty = parse_type_annotation(result).ok()?;
        (!matches!(result_ty, Ty::Hole) && !Self::canonical_type_contains_variable(&result_ty))
            .then_some(result_ty)
    }

    /// Where a callback's error points: the callback, or the call when the
    /// callback (a lambda) has no position of its own.
    fn callback_error_site<'a>(call: &'a Expr, callback: &'a Expr) -> &'a Expr {
        if callback.span.is_dummy() {
            call
        } else {
            callback
        }
    }

    /// `filter`, `any`, `all` and `find` test each element with a callback
    /// that answers `Bool`. A callback whose result type is known to be
    /// anything else is a type error.
    pub(super) fn check_collection_predicate(
        &mut self,
        call: &Expr,
        name: &str,
        arguments: &[Expr],
    ) {
        let [collection, callback] = arguments else {
            return;
        };
        let Some(result) = self.collection_callback_result_type(collection, callback) else {
            return;
        };
        let Some(result_ty) = Self::known_callback_result_type(&result) else {
            return;
        };
        if matches!(&result_ty, Ty::Name(bool) if bool == "Bool") {
            return;
        }
        self.error_at_expr(
            Self::callback_error_site(call, callback),
            format!("`{name}` callback must return `Bool`, but it returns `{result}`"),
        );
    }

    /// `flat_map` joins the lists its callback returns (over a stream, the
    /// streams). A callback whose result type is known to be anything else is
    /// a type error: an `Option` in particular is not a list of at most one
    /// element, so a `Some` would otherwise be lost or kept depending on the
    /// back end.
    pub(super) fn check_flat_map_callback(&mut self, call: &Expr, arguments: &[Expr]) {
        let [collection, callback] = arguments else {
            return;
        };
        let Some(result) = self.collection_callback_result_type(collection, callback) else {
            return;
        };
        let Some(result_ty) = Self::known_callback_result_type(&result) else {
            return;
        };
        if matches!(&result_ty, Ty::App(head, _)
            if matches!(head.as_ref(), Ty::Name(name) if matches!(name.as_str(), "List" | "Stream" | "Subject")))
        {
            return;
        }
        let hint = if Self::applied_type_argument(&result, "Option", 0).is_some() {
            "; return `[x]` for `Some(x)` and `[]` for `None`"
        } else {
            ""
        };
        self.error_at_expr(
            Self::callback_error_site(call, callback),
            format!("`flat_map` callback must return a `List`, but it returns `{result}`{hint}"),
        );
    }

    /// The collection builtins with a callback (`map`, `filter`, `flat_map`,
    /// `any`, `foldl`, …) walk a list (or a stream or a set). An `Option` is
    /// not a list of at most one element, so a first argument known to be
    /// one is a type error.
    pub(super) fn check_callback_collection(
        &mut self,
        call: &Expr,
        name: &str,
        arguments: &[Expr],
    ) {
        let Some(collection) = arguments.first() else {
            return;
        };
        let locals = self.ordinary_locals();
        let Some(collection_type) = self.infer_expr_type_name_with_locals(collection, &locals)
        else {
            return;
        };
        if Self::applied_type_argument(&collection_type, "Option", 0).is_none() {
            return;
        }
        self.error_at_expr(
            Self::callback_error_site(call, collection),
            format!(
                "`{name}` takes a `List`, but its first argument is `{collection_type}`; an `Option` is not a list: `match` on it, or use `unwrap_or`"
            ),
        );
    }

    /// `concat` joins two lists of one element type, or two strings: two
    /// arguments of known types that do not join as branches would are an
    /// error. A list of numbers written in the source joins a list of a unit.
    /// In a program that declares units, such a list beside an argument of
    /// unknown type has no element type the checker can know (`[0]` could
    /// be a list of any unit), so it is an error that asks for the type.
    pub(super) fn check_concat_arguments(&mut self, arguments: &[Expr]) {
        let [left, right] = arguments else {
            return;
        };
        let locals = self.ordinary_locals();
        let scope = self.active_rule_scope_inference.clone();
        let known = |argument: &Expr| {
            self.infer_expr_type_name_with_locals_in_scope(argument, &locals, scope.as_deref())
                .filter(|ty| Self::is_concrete_type_name(ty))
        };
        let (left_known, right_known) = (known(left), known(right));
        if let Some(unit) = self.unit_types.keys().next().cloned() {
            let number_list = |argument: &Expr| {
                matches!(argument.kind, ExprKind::List(_))
                    && Self::is_unitless_literal_value(argument)
            };
            for (numbers, other, other_known) in
                [(left, right, &right_known), (right, left, &left_known)]
            {
                if number_list(numbers) && other_known.is_none() && !number_list(other) {
                    let other_name = match &other.kind {
                        ExprKind::Var(name) => format!("`{name}`"),
                        _ => "the other argument".to_string(),
                    };
                    self.error_at_expr(
                        other,
                        format!(
                            "the element type of this `concat` is unknown: a list of numbers written in the source takes the unit of the list beside it, and the type of {other_name} is not known; declare the type of {other_name}, or write the numbers in their unit, as in `[{unit}(0)]`"
                        ),
                    );
                    return;
                }
            }
        }
        let joinable = |ty: Option<String>| {
            ty.filter(|ty| ty == "String" || Self::applied_type_argument(ty, "List", 0).is_some())
        };
        let (Some(left_ty), Some(right_ty)) = (joinable(left_known), joinable(right_known)) else {
            return;
        };
        if self
            .merge_branch_types(
                &left_ty,
                Self::is_unitless_literal_value(left),
                &right_ty,
                Self::is_unitless_literal_value(right),
            )
            .is_some()
        {
            return;
        }
        self.error_at_expr(
            right,
            format!(
                "`concat` joins two lists of one element type, or two strings; the first argument is `{left_ty}` but the second is `{right_ty}`"
            ),
        );
    }

    /// `map(xs, |x| ...)`, `filter`, `foldl(xs, start, |total, x| ...)` and the
    /// other collection builtins call their callback with the collection's
    /// elements. Returns the callback's argument index and the types its
    /// untyped parameters have, so the body is checked like any other body:
    /// `|p| Out(price_ore = p.price_micro_dkk)` is judged with `p` known.
    pub(super) fn collection_callback_parameter_types(
        &self,
        name: &str,
        arguments: &[Expr],
    ) -> Option<(usize, Vec<Option<String>>)> {
        if self.var_defined(name)
            || self.functions.contains_key(name)
            || !self.builtins.contains_key(name)
        {
            return None;
        }
        // (callback argument, its parameter count, the element parameter)
        let (callback_index, arity, element_index) = match (name, arguments.len()) {
            (
                "map" | "filter" | "flat_map" | "any" | "all" | "find" | "sort_by" | "take_while"
                | "drop_while" | "partition",
                2,
            ) => (1, 1, 0),
            ("foldl" | "scan", 3) => (2, 2, 1),
            _ => return None,
        };
        let ExprKind::Lambda(parameters, _) = &arguments[callback_index].kind else {
            return None;
        };
        if parameters.len() != arity {
            return None;
        }
        let element = self
            .ordinary_expression_type(&arguments[0])
            .and_then(|collection| {
                ["List", "Stream", "Subject"]
                    .into_iter()
                    .find_map(|constructor| {
                        Self::applied_type_argument(&collection, constructor, 0)
                    })
            })
            .filter(|element| Self::is_concrete_type_name(element));
        let mut types = vec![None; arity];
        types[element_index] = element;
        if matches!(name, "foldl" | "scan") {
            types[0] = self.fold_accumulator_type(arguments);
        }
        types
            .iter()
            .any(Option::is_some)
            .then_some((callback_index, types))
    }

    /// A fold's accumulator has the type of its start. A start written as a
    /// number has the unit the step brings in (`foldl(xs, 0, |t, x| t +
    /// x.amount)` sums `Ore`), else it is a plain `Int`, so a step that adds
    /// two units to it is judged as such.
    fn fold_accumulator_type(&self, arguments: &[Expr]) -> Option<String> {
        if Self::is_unitless_literal(&arguments[1]) {
            let locals = self.ordinary_locals();
            return Some(
                self.unit_of_literal_fold(
                    arguments,
                    &locals,
                    self.active_rule_scope_inference.as_deref(),
                )
                .unwrap_or_else(|| "Int".to_string()),
            );
        }
        self.ordinary_expression_type(&arguments[1])
            .filter(|start| Self::is_concrete_type_name(start))
    }

    /// Check a callback lambda whose untyped parameters have known types.
    pub(super) fn check_callback_lambda(
        &mut self,
        callback: &Expr,
        parameter_types: &[Option<String>],
        in_fn: Option<&str>,
    ) {
        let ExprKind::Lambda(parameters, body) = &callback.kind else {
            self.check_expr(callback, in_fn);
            return;
        };
        self.check_parameter_annotations(parameters);
        self.push_scope();
        for (index, parameter) in parameters.iter().enumerate() {
            self.define_var(&parameter.name);
            if let Some(ty) = &parameter.ty {
                self.define_var_type(&parameter.name, ty);
            } else if let Some(Some(type_name)) = parameter_types.get(index) {
                self.define_inferred_var_type_name(&parameter.name, type_name);
            }
        }
        self.check_expr(body, in_fn);
        self.pop_scope();
    }

    /// An invariant's free variable that nothing else types takes the
    /// declared parameter type of the calls it is passed to (`f(a)` with
    /// `| f(a: Fund): Bool`), as `runa verify` quantifies it. One with
    /// differing or generic parameter types stays untyped.
    pub(super) fn define_invariant_free_variable_types(
        &mut self,
        names: &BTreeSet<String>,
        expressions: &[&Expr],
    ) {
        let mut uses = BTreeMap::<String, BTreeSet<String>>::new();
        for expression in expressions {
            self.collect_argument_parameter_types(expression, names, &mut uses);
        }
        for (name, types) in uses {
            if types.len() != 1 {
                continue;
            }
            let Some(type_name) = types.into_iter().next() else {
                continue;
            };
            let untyped = self
                .ordinary_expression_type(&Expr::unspanned(ExprKind::Var(name.clone())))
                .is_none();
            if untyped {
                self.define_inferred_var_type_name(&name, &type_name);
            }
        }
    }

    fn collect_argument_parameter_types(
        &self,
        expression: &Expr,
        names: &BTreeSet<String>,
        uses: &mut BTreeMap<String, BTreeSet<String>>,
    ) {
        if let ExprKind::App(function, arguments) = &expression.kind {
            if let (ExprKind::Var(callee), false) = (&function.kind, has_named_args(arguments)) {
                let declared = match self.ordinary_callable(callee, Some(arguments.len())) {
                    Some(Some(DeclaredCallable::Function(parameters))) => Some(
                        parameters
                            .iter()
                            .map(|parameter| parameter.ty.clone())
                            .collect::<Vec<_>>(),
                    ),
                    _ => self
                        .rule_param_types_by_arity
                        .get(&(callee.clone(), arguments.len()))
                        .cloned(),
                };
                for (argument, ty) in arguments.iter().zip(declared.unwrap_or_default()) {
                    let (ExprKind::Var(name), Some(ty)) = (&argument.kind, ty) else {
                        continue;
                    };
                    if names.contains(name) && !Self::canonical_type_contains_variable(&ty) {
                        uses.entry(name.clone())
                            .or_default()
                            .insert(Self::canonical_explore_ty_name(&ty));
                    }
                }
            }
        }
        visit_ast_expr_children(expression, &mut |child| {
            if let AstChild::Expr(child) = child {
                self.collect_argument_parameter_types(child, names, uses);
            }
        });
    }

    pub(super) fn ordinary_expression_type(&self, expression: &Expr) -> Option<String> {
        let locals = self.ordinary_locals();
        self.infer_expr_type_name_with_locals(expression, &locals)
            .or_else(|| Self::is_polymorphic_empty_list_expr(expression).then(|| "List(_)".into()))
    }

    pub(super) fn check_ordinary_field(&mut self, expression: &Expr, base: &Expr, field: &str) {
        let receiver_type = self.ordinary_expression_type(base);
        self.check_open_field_read(expression, receiver_type.as_deref(), field);
        let Some(type_name) = receiver_type else {
            // An unknown receiver is checked at runtime; field spelling alone
            // cannot identify a nominal type or constrain a generic parameter.
            return;
        };
        let owner = Self::canonical_nominal_owner(&type_name);
        if owner
            .as_deref()
            .is_some_and(|owner| self.check_sum_type_field(expression, base, owner, field))
        {
            return;
        }
        let tuple_size = parse_type_annotation(&type_name).ok().and_then(|ty| match ty {
            Ty::App(head, arguments) if matches!(head.as_ref(), Ty::Name(name) if name == "Tuple") => {
                Some(arguments.len())
            }
            _ => None,
        });
        let present = if let Some(size) = tuple_size {
            let index = match field {
                "fst" => Some(0),
                "snd" => Some(1),
                "trd" => Some(2),
                _ => field.parse::<usize>().ok(),
            };
            Some(index.is_some_and(|index| index < size))
        } else if let Some(owner) = owner.as_deref() {
            if self
                .type_fields
                .get(owner)
                .is_some_and(|fields| fields.contains(field))
                || self
                    .rule_scope_methods
                    .get(owner)
                    .is_some_and(|methods| methods.contains_key(field))
                || self
                    .rule_scope_value_methods
                    .get(owner)
                    .is_some_and(|methods| methods.contains_key(field))
            {
                Some(true)
            } else if self.type_has_scoped_members(owner) {
                // RuleScope values expose bindings and methods by name, not
                // the constructor's numeric argument positions.
                Some(false)
            } else if self.type_variants.contains_key(owner) || self.type_fields.contains_key(owner)
            {
                // Positional projections are supported on records as well as
                // tuples. Keep ambiguous nominal owners conservative here.
                Some(field.parse::<usize>().ok().is_some_and(|index| {
                    self.constructor_signatures
                        .values()
                        .flatten()
                        .any(|signature| signature.parent == owner && index < signature.arity())
                }))
            } else if matches!(
                owner,
                "Int" | "Float" | "Bool" | "String" | "Char" | "Unit" | "List" | "Map" | "Set"
            ) || self.is_unit_type(owner)
                || self.scalar_primitive(owner).is_some()
            {
                Some(false)
            } else {
                None
            }
        } else if type_name == "()" {
            Some(false)
        } else {
            None
        };
        if present != Some(false) {
            return;
        }
        // The interpreter also binds authored functions/closures as methods.
        // Builtins and rule families are not part of that fallback. Tuples
        // have only positional projections in the existing runtime contract.
        if tuple_size.is_none() && self.ordinary_bound_method_available(field) {
            return;
        }
        let hint = if matches!(
            owner.as_deref(),
            Some("Int" | "Float" | "Bool" | "String" | "Char" | "List" | "Map" | "Set")
        ) {
            self.builtin_method_hint(base, field)
        } else {
            owner
                .as_deref()
                .and_then(|owner| self.type_fields.get(owner))
                .and_then(|fields| {
                    crate::name_hints::closest_spelling(field, fields.iter().map(String::as_str))
                })
                .map_or_else(String::new, |candidate| {
                    format!("; did you mean `{candidate}`?")
                })
        };
        self.error_at_expr(
            expression,
            format!("type `{type_name}` has no field `{field}` or method with that name{hint}"),
        );
    }

    /// A field of a sum type is readable when every variant declares it with
    /// the same type, or when a match arm has refined the value to a variant
    /// that declares it. Returns true when the field was judged here.
    fn check_sum_type_field(
        &mut self,
        expression: &Expr,
        base: &Expr,
        owner: &str,
        field: &str,
    ) -> bool {
        let Some(variants) = self.type_variants.get(owner).cloned() else {
            return false;
        };
        let carriers = variants
            .iter()
            .filter_map(|variant| {
                let signature = self.constructor_signature_for_parent(variant, Some(owner))?;
                if signature.parent != owner {
                    return None;
                }
                let index = signature.fields.iter().position(|name| name == field)?;
                Some((
                    variant.clone(),
                    signature.field_tys.get(index).cloned().flatten(),
                ))
            })
            .collect::<Vec<_>>();
        if carriers.is_empty() {
            return false;
        }
        if let Some(variant) = self.refined_variant(base) {
            if !carriers.iter().any(|(carrier, _)| carrier == &variant) {
                self.error_at_expr(
                    expression,
                    format!(
                        "variant `{variant}` of `{owner}` has no field `{field}`; this match arm has refined the value to `{variant}`"
                    ),
                );
            }
            return true;
        }
        let uniform = carriers.iter().all(|(_, ty)| ty == &carriers[0].1);
        if carriers.len() == variants.len() && uniform {
            return true;
        }
        if carriers.len() == variants.len() {
            let types = carriers
                .iter()
                .map(|(variant, ty)| format!("`{}` in `{variant}`", ty.as_deref().unwrap_or("_")))
                .collect::<Vec<_>>()
                .join(", ");
            self.error_at_expr(
                expression,
                format!(
                    "field `{field}` has different types in the variants of `{owner}` ({types}); match on the variant before reading it"
                ),
            );
        } else {
            let names = carriers
                .iter()
                .map(|(variant, _)| format!("`{variant}`"))
                .collect::<Vec<_>>()
                .join(", ");
            self.error_at_expr(
                expression,
                format!(
                    "field `{field}` exists only on variant{} {names} of `{owner}`; match on the variant first, e.g. `| {} -> ...`",
                    if carriers.len() == 1 { "" } else { "s" },
                    carriers[0].0
                ),
            );
        }
        true
    }

    /// The variant a named value is known to be: refined by an enclosing match
    /// arm (unless rebound inside the arm) or bound directly to a constructor
    /// call (`= c = Circle(5.0)`).
    pub(super) fn refined_variant(&self, base: &Expr) -> Option<String> {
        let ExprKind::Var(name) = &base.kind else {
            return None;
        };
        let (depth, _, variant, by_binding) = self
            .variant_refinements
            .iter()
            .rev()
            .find(|(_, subject, _, _)| subject == name)?;
        let binder = self.scopes.iter().rposition(|names| names.contains(name))?;
        let valid = if *by_binding {
            binder == *depth
        } else {
            binder < *depth
        };
        valid.then(|| variant.clone())
    }

    pub(super) fn record_binding_variant_refinement(&mut self, name: &str, value: &Expr) {
        let depth = self.scopes.len().saturating_sub(1);
        self.variant_refinements
            .retain(|(scope, subject, _, _)| !(*scope == depth && subject == name));
        let variant_parent = match &value.kind {
            ExprKind::App(function, arguments) => match &function.kind {
                ExprKind::Var(constructor) if !self.var_defined(constructor) => self
                    .constructor_parent_for_args(constructor, arguments)
                    .map(|parent| (constructor.clone(), parent)),
                _ => None,
            },
            ExprKind::Var(constructor) if !self.var_defined(constructor) => self
                .nullary_constructor_parent(constructor)
                .map(|parent| (constructor.clone(), parent)),
            _ => None,
        };
        if let Some((variant, parent)) = variant_parent {
            if self.type_variants.contains_key(&parent) {
                self.variant_refinements
                    .push((depth, name.to_string(), variant, true));
            }
        }
    }

    pub(super) fn pattern_variant_name(pattern: &Pat) -> Option<&str> {
        match pattern {
            Pat::Con(name, _) | Pat::NamedCon(name, _) => Some(bare_constructor_name(name)),
            Pat::As(inner, _) => Self::pattern_variant_name(inner),
            Pat::Var(_) | Pat::Wild | Pat::Lit(_) | Pat::Tuple(_) => None,
        }
    }

    fn ordinary_bound_method_available(&self, name: &str) -> bool {
        match self.ordinary_callable(name, None) {
            Some(Some(DeclaredCallable::Function(_))) => true,
            Some(Some(DeclaredCallable::Rule(_))) => false,
            Some(None) => {
                // Unknown lexical values may be callbacks; known scalars may
                // still fall back to an authored method declaration.
                let ty = self
                    .scopes
                    .iter()
                    .zip(&self.var_types)
                    .rev()
                    .find(|(names, _)| names.contains(name))
                    .and_then(|(_, types)| types.get(name))
                    .and_then(|ty| parse_type_annotation(ty).ok());
                !ty.as_ref().is_some_and(Self::ordinary_non_callable_type)
                    || self.user_functions.contains(name)
            }
            None => self.function_params.contains_key(name) && !self.has_rule_named(name),
        }
    }

    fn ordinary_non_callable_type(ty: &Ty) -> bool {
        match ty {
            Ty::Name(name) => matches!(
                name.as_str(),
                "Int" | "Float" | "Bool" | "String" | "Char" | "Unit"
            ),
            Ty::Unit => true,
            Ty::App(head, _) => {
                matches!(head.as_ref(), Ty::Name(name) if matches!(name.as_str(), "List" | "Map" | "Set" | "Tuple"))
            }
            Ty::Ref(inner) | Ty::MutRef(inner) | Ty::Shared(inner) => {
                Self::ordinary_non_callable_type(inner)
            }
            _ => false,
        }
    }

    /// Whether an argument of type `actual` fits a parameter of type
    /// `expected`, binding the type variables of `expected`. A named scalar
    /// fits its primitive (an `Isin` is a `String`), also inside containers;
    /// a primitive does not fit a named scalar, and two named scalars do not
    /// fit each other. A type variable bound by a named scalar and by its
    /// primitive is the primitive.
    pub(super) fn ordinary_argument_matches(
        &self,
        actual: &Ty,
        expected: &Ty,
        substitutions: &mut BTreeMap<String, Ty>,
    ) -> bool {
        match (actual, expected) {
            // T? is the same constructor application as Option(T), including
            // contextual None and generic constraints shared across arguments.
            (Ty::Optional(inner), _) => self.ordinary_argument_matches(
                &Ty::App(Box::new(Ty::Name("Option".into())), vec![(**inner).clone()]),
                expected,
                substitutions,
            ),
            (_, Ty::Optional(inner)) => self.ordinary_argument_matches(
                actual,
                &Ty::App(Box::new(Ty::Name("Option".into())), vec![(**inner).clone()]),
                substitutions,
            ),
            (Ty::Ref(inner) | Ty::MutRef(inner) | Ty::Shared(inner), _) => {
                self.ordinary_argument_matches(inner, expected, substitutions)
            }
            (_, Ty::Ref(inner) | Ty::MutRef(inner) | Ty::Shared(inner)) => {
                self.ordinary_argument_matches(actual, inner, substitutions)
            }
            (Ty::Hole | Ty::Var(_), _) | (_, Ty::Hole) => true,
            (_, Ty::Var(name)) if name == "_" => true,
            (_, Ty::Var(name)) => {
                if let Some(known) = substitutions.get(name).cloned() {
                    if let Some(widened) = self.scalar_join_with_primitive(&known, actual) {
                        substitutions.insert(name.clone(), widened);
                        return true;
                    }
                    self.ordinary_argument_matches(actual, &known, substitutions)
                } else {
                    substitutions.insert(name.clone(), actual.clone());
                    true
                }
            }
            (Ty::App(ac, aa), Ty::App(ec, ea)) => {
                // `Pair(a, b)` is the two-element tuple `(a, b)`.
                let pair_or_tuple =
                    |head: &Ty| matches!(head, Ty::Name(name) if name == "Pair" || name == "Tuple");
                let same_tuple = aa.len() == 2 && pair_or_tuple(ac) && pair_or_tuple(ec);
                aa.len() == ea.len()
                    && (same_tuple || self.ordinary_argument_matches(ac, ec, substitutions))
                    && aa
                        .iter()
                        .zip(ea)
                        .all(|(a, e)| self.ordinary_argument_matches(a, e, substitutions))
            }
            (Ty::Arrow(ai, ao), Ty::Arrow(ei, eo)) => {
                self.ordinary_argument_matches(ai, ei, substitutions)
                    && self.ordinary_argument_matches(ao, eo, substitutions)
            }
            (Ty::Name(a), Ty::Name(e)) if self.scalar_primitive(a) == Some(e.as_str()) => true,
            // A nominal result may have unknown generic arguments in ordinary
            // inference. Absence of evidence does not establish a mismatch.
            (Ty::Name(a), Ty::App(e, _)) => matches!(e.as_ref(), Ty::Name(e) if a == e),
            _ => {
                Self::canonical_explore_ty_name(actual) == Self::canonical_explore_ty_name(expected)
            }
        }
    }
}
