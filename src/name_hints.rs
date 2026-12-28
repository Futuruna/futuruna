use crate::{Expr, ExprKind, TypeChecker};

/// The closest candidate within a few edits of `name`, for a "did you mean"
/// hint. Names of one or two characters get no suggestion: nearly every short
/// name is one edit away from another.
pub(crate) fn closest_spelling<'a>(
    name: &str,
    candidates: impl IntoIterator<Item = &'a str>,
) -> Option<&'a str> {
    let length = name.chars().count();
    if length < 3 {
        return None;
    }
    let limit = match length {
        0..=4 => 1,
        5..=8 => 2,
        _ => 3,
    };
    candidates
        .into_iter()
        .filter(|candidate| {
            *candidate != name
                && candidate.chars().count() >= 3
                && !candidate.starts_with("__")
                && !candidate.contains("::")
                && !candidate.contains('.')
        })
        .filter_map(|candidate| {
            let distance = edit_distance(name, candidate, limit)?;
            Some((distance, candidate))
        })
        .min()
        .map(|(_, candidate)| candidate)
}

/// Optimal string alignment distance (insertions, deletions, substitutions
/// and adjacent transpositions), or `None` once it exceeds `limit`.
fn edit_distance(left: &str, right: &str, limit: usize) -> Option<usize> {
    let left = left.chars().collect::<Vec<_>>();
    let right = right.chars().collect::<Vec<_>>();
    if left.len().abs_diff(right.len()) > limit {
        return None;
    }
    let width = right.len() + 1;
    let mut before = vec![0; width];
    let mut previous = (0..width).collect::<Vec<_>>();
    let mut current = vec![0; width];
    for i in 1..=left.len() {
        current[0] = i;
        let mut row_minimum = current[0];
        for j in 1..width {
            let cost = usize::from(left[i - 1] != right[j - 1]);
            let mut value = (previous[j] + 1)
                .min(current[j - 1] + 1)
                .min(previous[j - 1] + cost);
            if i > 1 && j > 1 && left[i - 1] == right[j - 2] && left[i - 2] == right[j - 1] {
                value = value.min(before[j - 2] + 1);
            }
            current[j] = value;
            row_minimum = row_minimum.min(value);
        }
        if row_minimum > limit {
            return None;
        }
        std::mem::swap(&mut before, &mut previous);
        std::mem::swap(&mut previous, &mut current);
    }
    let distance = previous[right.len()];
    (distance <= limit).then_some(distance)
}

impl TypeChecker {
    /// `; did you mean `name`?` for an undefined name close to one in scope:
    /// a constructor or type for a capitalized name, otherwise a value,
    /// function or builtin.
    pub(crate) fn undefined_name_hint(&self, name: &str) -> String {
        let suggestion = if name.starts_with(char::is_uppercase) {
            closest_spelling(
                name,
                self.constructors
                    .keys()
                    .chain(self.types.iter())
                    .map(String::as_str),
            )
        } else {
            closest_spelling(
                name,
                self.scopes
                    .iter()
                    .flatten()
                    .chain(self.functions.keys())
                    .chain(self.builtins.keys())
                    .map(String::as_str),
            )
        };
        suggestion.map_or_else(String::new, |candidate| {
            format!("; did you mean `{candidate}`?")
        })
    }

    /// Lists, strings, maps and sets have no methods; their operations are
    /// functions that take the value first. Point a method-style call such as
    /// `xs.len()` at the function, as in `length(xs)`.
    pub(crate) fn builtin_method_hint(&self, base: &Expr, field: &str) -> String {
        let function = match field {
            "len" | "size" | "count" => "length",
            "append" | "push_back" => "push",
            "to_string" | "toString" | "str" => "show",
            "upper" | "to_uppercase" | "toUpperCase" => "to_upper",
            "lower" | "to_lowercase" | "toLowerCase" => "to_lower",
            "strip" => "trim",
            "includes" => "contains",
            "is_empty" | "isEmpty" => return String::new(),
            other if self.builtins.contains_key(other) || self.functions.contains_key(other) => {
                other
            }
            _ => return String::new(),
        };
        if !self.builtins.contains_key(function) && !self.functions.contains_key(function) {
            return String::new();
        }
        let receiver = match &base.kind {
            ExprKind::Var(name) => name.as_str(),
            _ => "value",
        };
        let arity = self
            .builtins
            .get(function)
            .or_else(|| self.functions.get(function));
        let rest = if arity == Some(&1) { "" } else { ", …" };
        format!("; functions take the value first: `{function}({receiver}{rest})`")
    }
}

#[cfg(test)]
mod tests {
    use super::closest_spelling;

    #[test]
    fn suggests_the_nearest_name_within_the_edit_limit() {
        let names = ["name", "names", "length", "income", "x"];
        assert_eq!(closest_spelling("nam", names), Some("name"));
        assert_eq!(closest_spelling("lenght", names), Some("length"));
        assert_eq!(closest_spelling("incmoe", names), Some("income"));
        assert_eq!(closest_spelling("y", names), None);
        assert_eq!(closest_spelling("totally", names), None);
    }
}
