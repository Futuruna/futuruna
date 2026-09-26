use futuruna::{eval_source_with_prelude, Interpreter, Lexer, Parser, TypeChecker};
use std::process::Command;

const VALID: &str = include_str!("differential/corpus/monadic_bind_operands.runa");

fn fixture(source: &str, label: &str) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!(
        "futuruna-monadic-{label}-{}-{}.runa",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos(),
    ));
    std::fs::write(&path, source).unwrap();
    path
}

fn parse(source: &str) -> Vec<futuruna::Stmt> {
    Parser::new(Lexer::new(source).tokenize(), source)
        .parse_program()
        .unwrap()
}

#[test]
fn ordinary_monadic_operands_are_rejected_at_the_operand() {
    for expression in [
        "42",
        "parse_int(\"abc\")",
        "parse_float(\"abc\")",
        "True",
        "[1]",
        "\"text\"",
        "()",
    ] {
        let source =
            format!("> bad() -> Result(Int, String) {{ = value <- {expression}\n Ok(1) }}");
        let errors = TypeChecker::check_with_diagnostics(&parse(&source), None, &source);
        let error = errors
            .iter()
            .find(|error| error.message.contains("`<-` needs a Result or Option"))
            .unwrap_or_else(|| panic!("{source}: {errors:?}"));
        assert_eq!(error.span.unwrap().start, source.find("<- ").unwrap() + 3);
    }
    for source in [
        "> bad(input: Int) -> Result(Int, String) { = value <- input\n Ok(value) }",
        "> plain() -> String { \"text\" }\n> bad() -> Result(Int, String) { = value <- plain()\n Ok(1) }",
        "= input = 4\n= value <- input\n",
    ] {
        let errors = TypeChecker::check_with_diagnostics(&parse(source), None, source);
        assert!(errors.iter().any(|error| error.message.contains("`<-` needs a Result or Option")), "{source}: {errors:?}");
    }
}

#[test]
fn unchecked_monadic_operands_do_not_silently_become_successful_values() {
    let source = "> bad(input) { = value <- input\n Ok(value) }\n@ print(show(bad(0)))";
    let failure = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut interpreter = Interpreter::new();
        let mut environment = interpreter.default_env();
        interpreter.run_program(&parse(source), &mut environment)
    }))
    .expect_err("unchecked ordinary values must fail");
    let message = failure
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| failure.downcast_ref::<&str>().copied())
        .unwrap_or("");
    assert!(
        message.contains("`<-` needs a Result or Option"),
        "{message}"
    );
}

#[test]
fn result_and_option_bindings_short_circuit_and_match_native_execution() {
    let expected = "Ok(42)\nErr(division by zero)\nSome(8)\nNone\nOk(7)";
    assert_eq!(
        eval_source_with_prelude(VALID, true).unwrap().trim(),
        expected
    );
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/differential/corpus/monadic_bind_operands.runa");
    let output = Command::new(env!("CARGO_BIN_EXE_runa"))
        .arg("run")
        .arg(fixture)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), expected);
}

#[test]
fn declared_effect_bindings_keep_their_distinct_value_binding_contract() {
    let source = r#"
# effect Console { > ask(prompt: String) -> String }
> greeting() -> String with Console {
    = name <- ask("Name?")
    "Hello " + name
}
= result = | handle Console { | ask(prompt) -> resume("Alice") } in greeting()
@ print(result)
"#;
    assert_eq!(
        eval_source_with_prelude(source, true).unwrap().trim(),
        "Hello Alice"
    );
}

#[test]
fn authored_result_returning_parser_can_shadow_the_plain_builtin() {
    let source = r#"
> parse_int(text: String) -> Result(Int, String) {
    if text == "7" { Ok(7) } else { Err("invalid") }
}
> parsed(text: String) -> Result(Int, String) {
    = value <- parse_int(text)
    Ok(value)
}
@ print(show(parsed("7")))
@ print(show(parsed("abc")))
"#;
    assert_eq!(
        eval_source_with_prelude(source, true).unwrap().trim(),
        "Ok(7)\nErr(invalid)"
    );
}

#[test]
fn known_propagated_wrappers_and_binding_annotations_must_be_compatible() {
    for source in [
        "> bad(value: Option(Int)) -> Int { = n <- value\n n }",
        "> bad(value: Option(Int)) -> Result(Int, String) { = n <- value\n Ok(n) }",
        "> bad(value: Result(Int, String)) -> Option(Int) { = n <- value\n Some(n) }",
        "> bad(value: Result(Int, Int)) -> Result(Int, String) { = n <- value\n Ok(n) }",
    ] {
        let errors = TypeChecker::check_with_diagnostics(&parse(source), None, source);
        assert!(
            errors
                .iter()
                .any(|error| error.message.contains("`<-` cannot propagate")),
            "{source}: {errors:?}"
        );
    }
    let source = "> bad(value: Option(Int)) -> Option(String) { = n: String <- value\n Some(n) }";
    let errors = TypeChecker::check_with_diagnostics(&parse(source), None, source);
    assert!(
        errors
            .iter()
            .any(|error| error.message.contains("monadic binding type mismatch")),
        "{errors:?}"
    );
    for source in [
        "> valid(value: Int?) -> Int? { = n <- value\n Some(n + 1) }",
        "> valid(value: Result(Int, String)) -> Result(String, String) { = n <- value\n Ok(show(n)) }",
        "> valid(value: Result(a, e)) -> Result(a, e) { = n <- value\n Ok(n) }",
        "> outer() -> Int { = callback = |value| { = n <- Some(value)\n Some(n) }\n 1 }",
        "> outer() -> Int { > inner(value: Int?) -> Int? { = n <- value\n Some(n) }\n 1 }",
    ] {
        let errors = TypeChecker::check_with_diagnostics(&parse(source), None, source);
        assert!(errors.is_empty(), "{source}: {errors:?}");
    }
}

#[test]
fn cli_rejects_the_original_tutorial_before_interpretation_or_native_compilation() {
    let path = fixture(
        "> compute(text: String) -> Result(Int, String) { = value <- parse_int(text)\n Ok(value * 2) }\n@ print(show(compute(\"abc\")))",
        "bad",
    );
    for arguments in [
        vec![],
        vec!["check", "--frontend"],
        vec!["check"],
        vec!["run"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_runa"))
            .args(&arguments)
            .arg(&path)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1), "{arguments:?}: {output:?}");
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(
            error.contains("`<-` needs a Result or Option"),
            "{arguments:?}: {error}"
        );
        assert!(
            !error.contains("E0277") && !error.contains("panicked"),
            "{error}"
        );
        assert!(output.stdout.is_empty(), "{output:?}");
    }
    std::fs::remove_file(path).unwrap();
}

#[test]
fn maintained_monadic_examples_execute_in_both_backends() {
    for (label, document, section) in [
        (
            "tutorial",
            include_str!("../docs/tutorial/02-types.md"),
            "## Option and Result",
        ),
        (
            "reference",
            include_str!("../docs/reference/runes.md"),
            "### Monadic bind (early return)",
        ),
    ] {
        let source = document
            .split_once(section)
            .unwrap()
            .1
            .split_once("```runa\n")
            .unwrap()
            .1
            .split_once("```")
            .unwrap()
            .0;
        let expected = "Ok(42)\nErr(division by zero)";
        assert_eq!(
            eval_source_with_prelude(source, true).unwrap().trim(),
            expected
        );
        let path = fixture(source, label);
        let output = Command::new(env!("CARGO_BIN_EXE_runa"))
            .arg("run")
            .arg(&path)
            .output()
            .unwrap();
        assert!(output.status.success(), "{label}: {output:?}");
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), expected);
        std::fs::remove_file(path).unwrap();
    }
}
