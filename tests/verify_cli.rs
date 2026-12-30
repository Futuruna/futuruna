use std::path::{Path, PathBuf};
use std::process::Command;

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/verify/rule_dispatch_consumer.runa")
}

fn parity_fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/verify/rule_dispatch_parity.runa")
}

fn qualified_namespace_fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/verify/qualified_namespace_parity.runa")
}

fn qualified_namespace_private_fail_fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/verify/qualified_namespace_private_fail.runa")
}

fn qualified_namespace_shape_fail_fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/verify/qualified_namespace_shape_fail.runa")
}

fn qualified_namespace_metadata_isolation_fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/verify/qualified_namespace_metadata_isolation.runa")
}

fn run_runa(arguments: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_runa"))
        .args(arguments)
        .output()
        .expect("run Futuruna CLI")
}

#[test]
fn finite_rule_dispatch_domain_matches_interpreter_generated_rust_and_smt() {
    let fixture = parity_fixture();
    let fixture = fixture.to_str().expect("UTF-8 fixture path");
    let interpreted = run_runa(&[fixture]);
    let compiled = run_runa(&["run", fixture]);
    let verified = run_runa(&["verify", fixture]);

    for (mode, output) in [("interpreter", &interpreted), ("compiled", &compiled)] {
        assert!(
            output.status.success(),
            "{mode} stdout:\n{}\n{mode} stderr:\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    let interpreted_stdout = String::from_utf8_lossy(&interpreted.stdout);
    let compiled_stdout = String::from_utf8_lossy(&compiled.stdout);
    let expected = "10\n70\n80\n0\n70\n80\n0\n70\n70\n99\ntrue\nfalse\ntrue\nfalse";
    assert_eq!(interpreted_stdout.trim(), expected);
    assert_eq!(compiled_stdout.trim(), expected);

    assert_eq!(
        verified.status.success(),
        Command::new("z3")
            .arg("--version")
            .output()
            .is_ok_and(|output| output.status.success()),
        "verify stdout:\n{}\nverify stderr:\n{}",
        String::from_utf8_lossy(&verified.stdout),
        String::from_utf8_lossy(&verified.stderr)
    );
    let verified_stdout = String::from_utf8_lossy(&verified.stdout);
    if Command::new("z3").arg("--version").output().is_ok() {
        for invariant in [
            "parity_imported_default",
            "parity_imported_guard",
            "parity_imported_exception",
            "parity_global_default",
            "parity_global_source_order",
            "parity_global_reversed_source_order",
            "parity_scoped_default",
            "parity_scoped_guard",
            "parity_scoped_source_order",
            "parity_scoped_exception",
            "parity_conditional_boolean_hit",
            "parity_conditional_boolean_miss",
            "parity_exception_boolean_hit",
            "parity_exception_boolean_miss",
        ] {
            assert!(
                verified_stdout.contains(&format!("PROVED: |{invariant}| holds for every input")),
                "missing finite-domain proof for {invariant}:\n{verified_stdout}"
            );
        }
    } else {
        assert!(
            verified_stdout.contains("Z3 not found"),
            "missing explicit solver availability diagnostic:\n{verified_stdout}"
        );
    }
}

#[test]
fn qualified_namespace_calls_match_interpreter_generated_rust_and_smt() {
    let fixture = qualified_namespace_fixture();
    let fixture = fixture.to_str().expect("UTF-8 fixture path");
    let interpreted = run_runa(&[fixture]);
    let compiled = run_runa(&["run", fixture]);
    let verified = run_runa(&["verify", "--smt", fixture]);

    for (mode, output) in [("interpreter", &interpreted), ("compiled", &compiled)] {
        assert!(
            output.status.success(),
            "{mode} stdout:\n{}\n{mode} stderr:\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let expected = "2\n101\n101\n101\n11\n101\n23\n203\n101\n203\n36";
    assert_eq!(
        String::from_utf8_lossy(&interpreted.stdout).trim(),
        expected
    );
    assert_eq!(String::from_utf8_lossy(&compiled.stdout).trim(), expected);
    assert_eq!(
        String::from_utf8_lossy(&compiled.stdout).trim(),
        String::from_utf8_lossy(&interpreted.stdout).trim()
    );

    assert_eq!(
        verified.status.success(),
        Command::new("z3")
            .arg("--version")
            .output()
            .is_ok_and(|output| output.status.success()),
        "verify stdout:\n{}\nverify stderr:\n{}",
        String::from_utf8_lossy(&verified.stdout),
        String::from_utf8_lossy(&verified.stderr)
    );
    let verified_stdout = String::from_utf8_lossy(&verified.stdout);
    assert!(
        !verified_stdout.contains("higher-order function calls are not translatable to SMT")
            && !verified_stdout.contains("calls unsupported function"),
        "qualified calls did not lower directly:\n{verified_stdout}"
    );
    if Command::new("z3").arg("--version").output().is_ok() {
        for invariant in [
            "qualified_root_function_isolated",
            "qualified_module_function_isolated",
            "qualified_private_function_is_internal",
            "qualified_private_rule_is_internal",
            "qualified_root_rule_same_arity",
            "qualified_module_rule_same_arity",
            "qualified_root_rule_different_arity",
            "qualified_module_rule_different_arity",
            "qualified_alias_rule_same_arity",
            "qualified_alias_rule_different_arity",
            "qualified_root_module_families_are_distinct",
            "qualified_alias_families_have_distinct_symbols",
            "qualified_transitive_call_chain_isolated",
        ] {
            assert!(
                verified_stdout.contains(&format!("PROVED: |{invariant}| holds for every input")),
                "missing qualified namespace proof for {invariant}:\n{verified_stdout}"
            );
        }
        let alias_section = verified_stdout
            .split("--- | qualified_alias_families_have_distinct_symbols ---")
            .nth(1)
            .and_then(|section| section.split("--- |").next())
            .expect("qualified alias SMT section");
        assert_eq!(
            alias_section
                .lines()
                .filter(|line| line.trim_start().starts_with("(define-fun "))
                .count(),
            4,
            "both alias owners and both arities need distinct SMT definitions:\n{alias_section}"
        );
    } else {
        assert!(
            verified_stdout.contains("Z3 not found"),
            "missing explicit solver availability diagnostic:\n{verified_stdout}"
        );
    }
}

#[test]
fn verify_rejects_private_and_non_call_qualified_shapes() {
    let private_fixture = qualified_namespace_private_fail_fixture();
    let private = run_runa(&[
        "verify",
        private_fixture.to_str().expect("UTF-8 fixture path"),
    ]);
    assert!(!private.status.success());
    let private_stderr = String::from_utf8_lossy(&private.stderr);
    assert!(
        private_stderr.contains(
            "qualified import `Policy` has no exported member `hidden_step`; add `@ export`"
        ),
        "private qualified callable did not fail closed:\n{private_stderr}"
    );

    let shape_fixture = qualified_namespace_shape_fail_fixture();
    let shape = run_runa(&[
        "verify",
        shape_fixture.to_str().expect("UTF-8 fixture path"),
    ]);
    assert!(!shape.status.success());
    let shape_stderr = String::from_utf8_lossy(&shape.stderr);
    assert!(
        shape_stderr.contains(
            "qualified member `Policy.collide` is not a direct function or rule call; unsupported qualified shapes fail closed"
        ),
        "qualified function value did not fail closed:\n{shape_stderr}"
    );
}

#[test]
fn unused_qualified_nominal_metadata_does_not_perturb_root_smt() {
    let fixture = qualified_namespace_metadata_isolation_fixture();
    let verified = run_runa(&[
        "verify",
        "--smt",
        fixture.to_str().expect("UTF-8 fixture path"),
    ]);

    assert_eq!(
        verified.status.success(),
        Command::new("z3")
            .arg("--version")
            .output()
            .is_ok_and(|output| output.status.success()),
        "verify stdout:\n{}\nverify stderr:\n{}",
        String::from_utf8_lossy(&verified.stdout),
        String::from_utf8_lossy(&verified.stderr)
    );
    let stdout = String::from_utf8_lossy(&verified.stdout);
    assert!(
        stdout.contains("(declare-datatype Collision (RootOnly))"),
        "root nominal metadata was not retained:\n{stdout}"
    );
    assert!(
        !stdout.contains("ModuleOnly"),
        "unused qualified nominal metadata leaked into root SMT:\n{stdout}"
    );
    if Command::new("z3").arg("--version").output().is_ok() {
        assert!(
            stdout
                .contains("PROVED: |unused_qualified_metadata_is_isolated| holds for every input"),
            "missing metadata-isolation proof:\n{stdout}"
        );
    }
}

#[test]
fn verify_rejects_conflicting_rule_returns_before_smt() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/verify/conflicting_rule_returns.runa");
    let output = run_runa(&["verify", fixture.to_str().expect("UTF-8 fixture path")]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{stdout}\n{stderr}");
    assert!(
        stderr.contains(
            "return type mismatch: rule `conflicting_result` (declared at line 1) expects `Int` but expression has `Bool`"
        ),
        "{stdout}\n{stderr}"
    );
    assert!(
        stderr.contains("conflicting_rule_returns.runa:2:"),
        "{stderr}"
    );
    assert!(
        stderr.contains("requires a type-correct program"),
        "{stderr}"
    );
    assert!(!stdout.contains("PROVED:"), "{stdout}");
    assert!(
        !stdout.contains("--- |"),
        "ill-typed program reached SMT: {stdout}"
    );
}

#[test]
fn verify_lowers_scoped_and_imported_rule_dispatch_to_smt() {
    let fixture = fixture();
    let output = run_runa(&["verify", fixture.to_str().expect("UTF-8 fixture path")]);
    assert!(
        !output.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        !stdout.is_empty(),
        "type-correct dispatch fixture must reach SMT; stderr:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        !stdout.contains("higher-order function calls are not translatable to SMT"),
        "rule dispatch was not lowered:\n{stdout}"
    );
    assert!(
        !stdout.contains("calls unsupported function `imported_band`"),
        "imported rule chain was not indexed:\n{stdout}"
    );

    if Command::new("z3").arg("--version").output().is_ok() {
        for invariant in [
            "imported_base_is_retained",
            "imported_condition_is_retained",
            "local_exception_extends_imported_chain",
            "first_overlapping_guard_wins",
            "reversing_guards_changes_dispatch",
            "scoped_first_overlapping_guard_wins",
            "scoped_exception_precedes_conditions",
            "boolean_overload_is_well_sorted",
            "total_integer_overload_is_well_sorted",
            "imported_exception_is_symbolic",
            "first_guard_is_symbolic",
            "constructor_payload_head_is_lowered",
            "named_constructor_head_is_lowered",
            "literal_heads_are_lowered",
            "constructor_payload_is_symbolic",
            "total_sequential_rule_block_is_symbolic",
            // Int arithmetic in a rule body translates with its overflow
            // obligation instead of being rejected as non-total.
            "integer_overload_is_well_sorted",
        ] {
            assert!(
                stdout.contains(&format!("PROVED: |{invariant}| holds for every input")),
                "missing proof for {invariant}:\n{stdout}"
            );
        }
        // `(amount + 1) * 2` overflows for large amounts: refuted, not proved.
        let section = invariant_section(&stdout, "sequential_rule_block_is_symbolic");
        assert!(
            section.contains("COUNTEREXAMPLE found for |sequential_rule_block_is_symbolic|"),
            "{section}"
        );
        assert!(!section.contains("PROVED:"), "{section}");
        assert!(
            stdout.contains("COUNTEREXAMPLE found for |intentional_wrong_order_claim|"),
            "the intentionally false ordering claim should be refuted:\n{stdout}"
        );
        assert!(
            stdout.contains("COUNTEREXAMPLE found for |scoped_intentional_wrong_order_claim|"),
            "the directly scoped false ordering claim should be refuted:\n{stdout}"
        );
        assert!(
            stdout.contains(
                "partial rule dispatch for `partial_value` has no unconditional value for SMT"
            ),
            "partial rules must fail closed with a precise diagnostic:\n{stdout}"
        );
        let section = invariant_section(&stdout, "partial_dispatch_is_rejected");
        assert!(
            section.contains("Gap in partial_value/1: no clause applies to amount = 0"),
            "a skipped partial dispatch must name the input it leaves uncovered:\n{section}"
        );
        assert!(
            stdout.contains(
                "recursive rule dispatch for `recursive_value` is not yet translatable to SMT"
            ),
            "recursive rules must fail closed with a precise diagnostic:\n{stdout}"
        );
        let section = invariant_section(&stdout, "higher_order_dispatch_is_rejected");
        assert!(
            section.contains("SMT fallback skipped") && section.contains("rule `projected`"),
            "higher-order rule parameters must fail closed with a precise diagnostic:\n{section}"
        );
        assert!(stdout.contains("SMT argument 1 to rule `boolean_argument` has type `Int` but its canonical schema is `Bool`"),
            "an unbound invariant Int must not be retyped to fit a Bool parameter: {stdout}");
        assert!(
            stdout.contains(
                "cannot infer every return clause of rule `unresolved_result` with arity 1"
            ),
            "unresolved exact-arity returns must fail closed:\n{stdout}"
        );
        assert!(
            stdout
                .lines()
                .filter(|line| line.contains("SMT fallback skipped"))
                .all(|line| !line.contains("runa_rule_")),
            "SMT diagnostics must not expose internal generated symbols:\n{stdout}"
        );
    } else {
        assert!(
            stdout.contains("Z3 not found"),
            "missing explicit solver availability diagnostic:\n{stdout}"
        );
    }
}

fn z3_available() -> bool {
    Command::new("z3")
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success())
}

/// The report section of one invariant, from its header to the next header.
fn invariant_section<'a>(stdout: &'a str, invariant: &str) -> &'a str {
    let header = format!("--- | {invariant} ---");
    let start = stdout
        .find(&header)
        .unwrap_or_else(|| panic!("missing section for {invariant}:\n{stdout}"));
    let rest = &stdout[start + header.len()..];
    let end = rest
        .find("--- | ")
        .or_else(|| rest.find("Verification: "))
        .unwrap_or(rest.len());
    &rest[..end]
}

/// `None` in a value (a record field, `Some(None)`, a function's result) and
/// compared with, in a query over two Option sorts, names its sort: Z3
/// accepts the claims and proves them.
#[test]
fn none_in_values_over_two_option_sorts_is_proved() {
    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/verify/none_in_values.runa");
    let output = run_runa(&["verify", fixture.to_str().expect("UTF-8 fixture path")]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    if !z3_available() {
        assert!(stdout.contains("Z3 not found"), "{stdout}");
        return;
    }
    assert!(output.status.success(), "{stdout}");
    assert!(!stdout.contains("ambiguous"), "{stdout}");
    assert!(
        stdout.contains("Verification: 3 of 3 invariant(s) proved"),
        "{stdout}"
    );
}

/// A field two constructors give different sorts has no SMT reader by name;
/// a positional and a named match pattern read it by its constructor, so Z3
/// accepts the claims and proves them (before: unknown constants
/// `runa_field_Deposit_f0` and `runa_field_purpose`).
#[test]
fn match_patterns_read_fields_by_constructor() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/verify/field_sorts_by_constructor.runa");
    let output = run_runa(&["verify", fixture.to_str().expect("UTF-8 fixture path")]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    if !z3_available() {
        assert!(stdout.contains("Z3 not found"), "{stdout}");
        return;
    }
    assert!(output.status.success(), "{stdout}");
    assert!(!stdout.contains("unknown constant"), "{stdout}");
    assert!(
        stdout.contains("Verification: 2 of 2 invariant(s) proved"),
        "{stdout}"
    );
}

#[test]
fn nullary_enum_free_variables_range_over_their_constructors() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/verify/order_state_machine.runa");
    let fixture = fixture.to_str().expect("UTF-8 fixture path");

    // The runtime agrees with the witness below: a shipped order stays shipped.
    let interpreted = run_runa(&[fixture]);
    assert!(
        interpreted.status.success(),
        "{}",
        String::from_utf8_lossy(&interpreted.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&interpreted.stdout).trim(),
        "Shipped\nCancelled"
    );

    let verified = run_runa(&["verify", "--smt", fixture]);
    let stdout = String::from_utf8_lossy(&verified.stdout);
    // `wrong_claim` is refuted, so verify fails even though three claims hold.
    assert_eq!(
        verified.status.code(),
        Some(1),
        "stdout:\n{stdout}\nstderr:\n{}",
        String::from_utf8_lossy(&verified.stderr)
    );
    assert!(
        !stdout.contains("SMT fallback skipped"),
        "enum free variables must reach the solver:\n{stdout}"
    );
    // `e` (0x65) ranges over Event and `s` (0x73) over State, not Int.
    assert!(
        stdout.contains("(declare-const runa_v_65 Event)"),
        "{stdout}"
    );
    assert!(
        stdout.contains("(declare-const runa_v_73 State)"),
        "{stdout}"
    );
    for symbol in ["runa_v_65", "runa_v_73"] {
        assert!(
            !stdout.contains(&format!("(<= (- 9223372036854775808) {symbol})")),
            "an enum variable must not receive an Int domain:\n{stdout}"
        );
    }

    if z3_available() {
        for invariant in [
            "shipped_is_final",
            "cancelled_is_final",
            "no_shipping_unpaid",
        ] {
            assert!(
                stdout.contains(&format!("PROVED: |{invariant}| holds for every input")),
                "missing proof for {invariant}:\n{stdout}"
            );
        }
        let wrong = invariant_section(&stdout, "wrong_claim");
        assert!(
            wrong.contains("COUNTEREXAMPLE found for |wrong_claim|"),
            "{wrong}"
        );
        assert!(
            wrong.lines().any(|line| line.trim() == "s = Shipped"),
            "the witness must name the constructor:\n{wrong}"
        );
        assert!(
            stdout.contains("Verification: 3 of 4 invariant(s) proved."),
            "{stdout}"
        );
    } else {
        assert!(stdout.contains("Z3 not found"), "{stdout}");
        assert!(!stdout.contains("PROVED:"), "{stdout}");
    }
}

#[test]
fn enum_free_variable_domains_fail_closed_outside_payload_free_enums() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/verify/enum_free_variable_domains.runa");
    let verified = run_runa(&[
        "verify",
        "--smt",
        fixture.to_str().expect("UTF-8 fixture path"),
    ]);
    let stdout = String::from_utf8_lossy(&verified.stdout);
    assert_eq!(
        verified.status.code(),
        Some(1),
        "stdout:\n{stdout}\nstderr:\n{}",
        String::from_utf8_lossy(&verified.stderr)
    );

    // Comparisons, match patterns, rule parameters, and function parameters
    // each give `l` (0x6c) the Light sort; `x` (0x78) keeps the Int domain.
    for invariant in [
        "compared_light_is_quantified",
        "matched_light_is_quantified",
        "rule_argument_is_quantified",
        "function_parameter_is_quantified",
    ] {
        let section = invariant_section(&stdout, invariant);
        assert!(
            section.contains("(declare-const runa_v_6c Light)"),
            "{invariant}:\n{section}"
        );
    }
    for invariant in ["int_variables_are_unchanged", "int_witness_is_readable"] {
        let section = invariant_section(&stdout, invariant);
        assert!(
            section.contains("(declare-const runa_v_78 Int)")
                && section.contains(
                    "(assert (and (<= (- 9223372036854775808) runa_v_78) (<= runa_v_78 9223372036854775807)))"
                ),
            "{invariant}:\n{section}"
        );
    }

    for (invariant, diagnostic) in [
        (
            "payload_enum_is_unsupported",
            "SMT fallback skipped: free variable `shape` would range over `Shape`, which has constructors that carry payloads",
        ),
        (
            "generic_enum_is_unsupported",
            "SMT fallback skipped: free variable `o` would range over `Option`, which is a generic type",
        ),
        (
            "ambiguous_sort_is_unsupported",
            "SMT fallback skipped: free variable `l` has an ambiguous sort: it is used as both `Int` and `Light`",
        ),
    ] {
        let section = invariant_section(&stdout, invariant);
        assert!(section.contains(diagnostic), "{invariant}:\n{section}");
        assert!(!section.contains("declare-const"), "{invariant}:\n{section}");
    }

    if z3_available() {
        for invariant in [
            "compared_light_is_quantified",
            "matched_light_is_quantified",
            "rule_argument_is_quantified",
            "function_parameter_is_quantified",
            "int_variables_are_unchanged",
        ] {
            assert!(
                stdout.contains(&format!("PROVED: |{invariant}| holds for every input")),
                "missing proof for {invariant}:\n{stdout}"
            );
        }
        let witness = invariant_section(&stdout, "int_witness_is_readable");
        assert!(
            witness.contains("COUNTEREXAMPLE found for |int_witness_is_readable|")
                && witness.lines().any(|line| line.trim() == "x = -7"),
            "{witness}"
        );
        assert!(
            stdout.contains("Verification: 5 of 9 invariant(s) proved, 3 unsupported."),
            "{stdout}"
        );
    }
}

#[test]
fn record_free_variables_range_over_their_field_values() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/verify/record_free_variable_domains.runa");
    let verified = run_runa(&[
        "verify",
        "--smt",
        fixture.to_str().expect("UTF-8 fixture path"),
    ]);
    let stdout = String::from_utf8_lossy(&verified.stdout);
    // Two claims are refuted and one is unsupported.
    assert_eq!(
        verified.status.code(),
        Some(1),
        "stdout:\n{stdout}\nstderr:\n{}",
        String::from_utf8_lossy(&verified.stderr)
    );

    // `a` (0x61) ranges over Fund and `s` (0x73) over Sag; each Int field,
    // nested ones included, is a 64-bit value.
    for invariant in [
        "f_implies_g",
        "rebuilt_record_is_equal",
        "g_implies_f",
        "record_int_field_overflows",
    ] {
        let section = invariant_section(&stdout, invariant);
        assert!(
            section.contains("(declare-const runa_v_61 Fund)")
                && section.contains(
                    "(assert (and (<= (- 9223372036854775808) (runa_acc_Fund_Fund_n runa_v_61)) (<= (runa_acc_Fund_Fund_n runa_v_61) 9223372036854775807)))"
                ),
            "{invariant}:\n{section}"
        );
    }
    let nested = invariant_section(&stdout, "nested_record_is_quantified");
    assert!(
        nested.contains("(declare-const runa_v_73 Sag)")
            && nested.contains(
                "(<= (runa_acc_Fund_Fund_n (runa_acc_Sag_Sag_fund runa_v_73)) 9223372036854775807)"
            ),
        "{nested}"
    );

    let unsupported = invariant_section(&stdout, "string_field_is_unsupported");
    assert!(
        unsupported.contains(
            "SMT fallback skipped: free variable `p` would range over `Navngivet`, which is a record whose field `navn` has type `String`"
        ),
        "{unsupported}"
    );
    assert!(!unsupported.contains("declare-const"), "{unsupported}");

    if z3_available() {
        for invariant in [
            "f_implies_g",
            "nested_record_is_quantified",
            "rebuilt_record_is_equal",
        ] {
            assert!(
                stdout.contains(&format!("PROVED: |{invariant}| holds for every input")),
                "missing proof for {invariant}:\n{stdout}"
            );
        }
        // The witness names every field of the record in source syntax.
        let refuted = invariant_section(&stdout, "g_implies_f");
        assert!(
            refuted.contains("COUNTEREXAMPLE found for |g_implies_f|")
                && refuted
                    .lines()
                    .any(|line| line.trim().starts_with("a = Fund(x: Ja, y: Nej, n: ")),
            "{refuted}"
        );
        let overflow = invariant_section(&stdout, "record_int_field_overflows");
        assert!(
            overflow.contains("COUNTEREXAMPLE found for |record_int_field_overflows|")
                && overflow.lines().any(|line| {
                    let line = line.trim();
                    line.starts_with("a = Fund(x: ") && line.ends_with("n: 9223372036854775807)")
                }),
            "{overflow}"
        );
        assert!(
            stdout.contains("Verification: 3 of 6 invariant(s) proved, 1 unsupported."),
            "{stdout}"
        );
    } else {
        assert!(stdout.contains("Z3 not found"), "{stdout}");
    }
}

#[test]
fn enum_set_free_variables_range_over_every_subset() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/verify/enum_set_free_variable_domains.runa");
    let verified = run_runa(&[
        "verify",
        "--smt",
        fixture.to_str().expect("UTF-8 fixture path"),
    ]);
    let stdout = String::from_utf8_lossy(&verified.stdout);
    // One claim is refuted and one is unsupported.
    assert_eq!(
        verified.status.code(),
        Some(1),
        "stdout:\n{stdout}\nstderr:\n{}",
        String::from_utf8_lossy(&verified.stderr)
    );
    assert!(
        stdout.contains(
            "a variable used as a set of such an enum ranges over every subset of its constructors"
        ),
        "{stdout}"
    );

    // A set of the four factors is a 4-bit vector, bit i for the i-th
    // constructor; `x` (0x78) and `y` (0x79) range over every one of them,
    // and so do the set fields of `p` (0x70).
    let monotone = invariant_section(&stdout, "binding_is_monotone");
    for expected in [
        "(declare-datatype Precedent ((Precedent (runa_acc_Precedent_Precedent_facts (_ BitVec 4)) (runa_acc_Precedent_Precedent_reason (_ BitVec 4)))))",
        "(declare-const runa_v_70 Precedent)",
        "(declare-const runa_v_78 (_ BitVec 4)) ; Set(Factor)",
        "(declare-const runa_v_79 (_ BitVec 4)) ; Set(Factor)",
        "(define-fun runa_set_bit_of_Factor ((runa_x Factor)) (_ BitVec 4) (ite (is-P1 runa_x) #b0001 (ite (is-P2 runa_x) #b0010 (ite (is-D1 runa_x) #b0100 #b1000))))",
        "(define-fun runa_set_subset_of_Factor ((runa_a (_ BitVec 4)) (runa_b (_ BitVec 4))) Bool (= (bvand runa_a (bvnot runa_b)) runa_set_new_of_Factor))",
        // A written-out set is built by insertion.
        "(runa_set_insert_of_Factor (runa_set_insert_of_Factor runa_set_new_of_Factor P1) P2)",
    ] {
        assert!(monotone.contains(expected), "{expected}:\n{monotone}");
    }
    let counted = invariant_section(&stdout, "inclusion_exclusion");
    assert!(
        counted.contains("(define-fun runa_set_len_of_Factor ((runa_s (_ BitVec 4))) Int (+ (ite (= ((_ extract 0 0) runa_s) #b1) 1 0)"),
        "{counted}"
    );

    let unsupported = invariant_section(&stdout, "int_sets_are_unsupported");
    assert!(
        unsupported.contains(
            "SMT fallback skipped: free variable `s` would range over `Set(Int)`, a set of `Int`; verify represents only sets of an enum whose constructors carry no payload"
        ),
        "{unsupported}"
    );
    assert!(!unsupported.contains("declare-const"), "{unsupported}");

    if z3_available() {
        for invariant in [
            "binding_is_monotone",
            "union_commutes",
            "inclusion_exclusion",
            "insert_then_remove",
            "empty_sets",
            "written_out",
        ] {
            assert!(
                stdout.contains(&format!("PROVED: |{invariant}| holds for every input")),
                "missing proof for {invariant}:\n{stdout}"
            );
        }
        // A bound case with a defendant factor: the witness names the sets
        // as `show` prints them.
        let refuted = invariant_section(&stdout, "bound_cases_lack_defendant_factors");
        let witness = |name: &str| {
            refuted
                .lines()
                .find_map(|line| line.trim().strip_prefix(&format!("{name} = ")))
                .unwrap_or_else(|| panic!("no witness for {name}:\n{refuted}"))
        };
        let x = witness("x");
        assert!(
            refuted.contains("COUNTEREXAMPLE found for |bound_cases_lack_defendant_factors|")
                && x.starts_with('{')
                && x.ends_with('}')
                && (x.contains("D1") || x.contains("D2")),
            "{refuted}"
        );
        assert!(witness("p").starts_with("Precedent(facts: {"), "{refuted}");
        assert!(
            stdout.contains("Verification: 6 of 8 invariant(s) proved, 1 unsupported."),
            "{stdout}"
        );
    } else {
        assert!(stdout.contains("Z3 not found"), "{stdout}");
    }
}

#[test]
fn enum_set_claims_outside_the_encoding_are_unsupported_with_a_reason() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/verify/enum_set_unsupported_claims.runa");
    let verified = run_runa(&["verify", fixture.to_str().expect("UTF-8 fixture path")]);
    let stdout = String::from_utf8_lossy(&verified.stdout);
    assert_eq!(verified.status.code(), Some(1), "{stdout}");
    for (invariant, reason) in [
        (
            "listed",
            "`set_to_list` is not translatable to SMT: verify reasons about which members a set has, not about a list of them",
        ),
        (
            "int_literal",
            "`set_contains` on `Set(Int)` is not translatable to SMT: verify represents only sets of an enum whose constructors carry no payload",
        ),
        (
            "mixed_elements",
            "`set_union` takes a `Set(Color)` where `Set(Factor)` is expected, which is not translatable to SMT",
        ),
        (
            "unsorted_empty",
            "SMT cannot tell the element type of the sets `set_is_empty` takes",
        ),
    ] {
        let section = invariant_section(&stdout, invariant);
        assert!(
            section.contains("SMT fallback skipped: predicate ") && section.contains(reason),
            "{invariant}:\n{section}"
        );
    }
    assert!(
        stdout.contains("Verification: 0 of 4 invariant(s) proved, 4 unsupported."),
        "{stdout}"
    );
}

/// `any(values(T), |x| body)` is the disjunction of `body` for each
/// constructor of `T`, and `all(...)` the conjunction: claims over a ruling
/// register read through `values(Ruling)` are proved over every attack, a
/// false one is refuted with an attack, and `any` over a computed list is
/// unsupported with a reason.
#[test]
fn any_and_all_over_enum_values_are_finite_disjunctions_and_conjunctions() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/verify/enum_values_quantifiers.runa");
    let verified = run_runa(&[
        "verify",
        "--smt",
        fixture.to_str().expect("UTF-8 fixture path"),
    ]);
    let stdout = String::from_utf8_lossy(&verified.stdout);
    assert_eq!(
        verified.status.code(),
        Some(1),
        "stdout:\n{stdout}\nstderr:\n{}",
        String::from_utf8_lossy(&verified.stderr)
    );
    // `holds` is one SMT function: the disjunction of `valid` applied to each
    // ruling, so its definition names each ruling once.
    let section = invariant_section(&stdout, "no_level_disagrees");
    let holds = section
        .lines()
        .find(|line| line.contains("(define-fun") && line.contains("(or "))
        .unwrap_or_else(|| panic!("no disjunction over the rulings:\n{section}"));
    for ruling in ["R1", "R2", "R3"] {
        assert_eq!(
            holds.matches(&format!(" {ruling} ")).count(),
            1,
            "{ruling} in {holds}"
        );
    }
    // Over a list the claim computes, `any` is not translated.
    let unsupported = invariant_section(&stdout, "mapped_register");
    assert!(
        unsupported.contains("SMT fallback skipped: predicate ")
            && !unsupported.contains("declare-const"),
        "{unsupported}"
    );
    if z3_available() {
        for invariant in [
            "supreme_covers_only_glass_in_the_face",
            "covered_needs_a_weapon",
            "no_level_disagrees",
            "r1_never_speaks_alone",
            "some_ruling_speaks",
            "covered_by_a_weapon",
            "one_supreme_ruling",
        ] {
            assert!(
                stdout.contains(&format!("PROVED: |{invariant}| holds for every input")),
                "missing proof for {invariant}:\n{stdout}"
            );
        }
        // Appeal covers an attack with a weapon; every attack is one the
        // rulings disagree on.
        for (invariant, witness) in [
            ("appeal_never_covers", "a = Attack(weapon: Yes, face: "),
            ("rulings_agree", "a = Attack(weapon: "),
        ] {
            let refuted = invariant_section(&stdout, invariant);
            assert!(
                refuted.contains(&format!("COUNTEREXAMPLE found for |{invariant}|"))
                    && refuted.lines().any(|line| line.trim().starts_with(witness)),
                "{refuted}"
            );
        }
        assert!(
            stdout.contains("Verification: 7 of 10 invariant(s) proved, 1 unsupported."),
            "{stdout}"
        );
    } else {
        assert!(stdout.contains("Z3 not found"), "{stdout}");
    }
}

#[test]
fn allow_unsupported_accepts_untranslatable_claims_but_not_refuted_ones() {
    let mixed = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/verify/mixed_unsupported_claims.runa");
    let mixed = mixed.to_str().expect("UTF-8 fixture path");
    let strict = run_runa(&["verify", mixed]);
    let stdout = String::from_utf8_lossy(&strict.stdout);
    // Without the flag an unsupported claim is an incomplete check.
    assert_eq!(strict.status.code(), Some(1), "{stdout}");
    for invariant in ["list_total", "float_half", "mapped"] {
        let section = invariant_section(&stdout, invariant);
        assert!(section.contains("  ? "), "{invariant}: {section}");
        assert!(!section.contains("PROVED"), "{invariant}: {section}");
    }
    if !z3_available() {
        return;
    }
    assert!(
        invariant_section(&stdout, "twice_even").contains("PROVED"),
        "{stdout}"
    );
    assert!(
        stdout.contains("Verification: 1 of 4 invariant(s) proved, 3 unsupported."),
        "{stdout}"
    );

    let allowed = run_runa(&["verify", "--allow-unsupported", mixed]);
    let stdout = String::from_utf8_lossy(&allowed.stdout);
    assert_eq!(allowed.status.code(), Some(0), "{stdout}");
    assert!(
        stdout.contains("accepted unchecked by --allow-unsupported"),
        "{stdout}"
    );

    let refuted = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/verify/mixed_unsupported_refuted.runa");
    let refuted = run_runa(&[
        "verify",
        "--allow-unsupported",
        refuted.to_str().expect("UTF-8 fixture path"),
    ]);
    let stdout = String::from_utf8_lossy(&refuted.stdout);
    assert_eq!(refuted.status.code(), Some(1), "{stdout}");
    assert!(
        stdout.contains("COUNTEREXAMPLE found for |twice_positive|"),
        "{stdout}"
    );
}

#[test]
fn skipped_claim_names_the_gap_of_its_own_rule_scope_member() {
    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/verify/rule_scope_gap.runa");
    let output = run_runa(&["verify", fixture.to_str().expect("UTF-8 fixture path")]);
    assert!(
        !output.status.success(),
        "partial dispatch must fail verify"
    );
    let stdout = String::from_utf8_lossy(&output.stdout);

    // `Share.tax` leaves 0 uncovered; the same-named `Flat.tax` covers every
    // input. Each claim names its own scoped family and only that one.
    let share = invariant_section(&stdout, "share_tax_is_signed");
    assert!(
        share.contains("partial rule dispatch for `Share.tax` has no unconditional value"),
        "{share}"
    );
    if z3_available() {
        assert!(
            share.contains("Gap in Share.tax/0: no clause applies to self.own = 0"),
            "{share}"
        );
    } else {
        assert!(
            share.contains("Gaps in Share.tax/0 not checked: Z3 not found"),
            "{share}"
        );
    }
    assert!(!share.contains("Flat.tax"), "{share}");

    let flat = invariant_section(&stdout, "flat_tax_is_positive");
    assert!(
        flat.contains("partial rule dispatch for `Flat.tax` has no unconditional value"),
        "{flat}"
    );
    if z3_available() {
        assert!(
            flat.contains("Every input is covered by a clause of Flat.tax/0"),
            "{flat}"
        );
    } else {
        assert!(
            flat.contains("Gaps in Flat.tax/0 not checked: Z3 not found"),
            "{flat}"
        );
    }
    assert!(!flat.contains("Share.tax"), "{flat}");
}

/// A rule model shaped like a case-law model: `rulings` rulings of three
/// courts, a family keyed on the ruling (two guarded clauses for every third
/// ruling) over a record of findings, a validity predicate, a disjunction of
/// its applications to every ruling, a per-court answer, and a ranking of
/// the courts on top.
fn case_law_model(rulings: usize) -> String {
    const FINDINGS: usize = 22;
    let last = rulings - 1;
    let mut source = String::from(
        "# YesNo = Yes | No\n\
         # Assessment = Covered | NotCovered | Discretion | OpenConflict | NoSource\n\
         # Court = Supreme | Appeal | District | Unregistered\n\
         # Status = Final | Reversed | Unknown\n",
    );
    let names = (0..rulings).map(|i| format!("R{i}")).collect::<Vec<_>>();
    source.push_str(&format!("# Ruling = {}\n", names.join(" | ")));
    let fields = (0..FINDINGS)
        .map(|i| format!("f{i}: YesNo"))
        .collect::<Vec<_>>();
    source.push_str(&format!(
        "# Attack({}, irrelevant: YesNo)\n\n",
        fields.join(", ")
    ));
    source.push_str(
        "| court(r: Ruling): Court -> Unregistered\n| court(r) -> Supreme under r == R0\n",
    );
    for (court, parity) in [("Appeal", 1), ("District", 0)] {
        let members = (1..rulings)
            .filter(|i| i % 2 == parity)
            .map(|i| format!("r == R{i}"))
            .collect::<Vec<_>>();
        source.push_str(&format!(
            "| court(r) -> {court} under {}\n",
            members.join(" || ")
        ));
    }
    source.push_str(&format!(
        "| status(r: Ruling): Status -> Unknown\n| status(r) -> Reversed under r == R{last}\n\n"
    ));
    source.push_str("| says(r: Ruling, a: Attack): Assessment -> NoSource\n");
    for i in 0..rulings {
        let (yes, no) = (i % FINDINGS, (7 * i + 3) % FINDINGS);
        let verdict = if i % 2 == 0 { "Covered" } else { "NotCovered" };
        source.push_str(&format!(
            "| says(R{i}, a) -> {verdict} under a.f{yes} == Yes && a.f{no} == No\n"
        ));
        if i % 3 == 0 {
            source.push_str(&format!(
                "| says(R{i}, a) -> Discretion under a.f{yes} == No && a.f{} == Yes\n",
                (i + 5) % FINDINGS
            ));
        }
    }
    source.push_str(
        "\n| valid(r: Ruling, level: Court, v: Assessment, a: Attack): Bool -> court(r) == level && status(r) != Reversed && says(r, a) == v\n",
    );
    let applications = names
        .iter()
        .map(|name| format!("valid({name}, level, v, a)"))
        .collect::<Vec<_>>();
    source.push_str(&format!(
        "| holds(level: Court, v: Assessment, a: Attack): Bool -> {}\n\n",
        applications.join(" || ")
    ));
    source.push_str(
        "| level_answer(n: Court, a: Attack): Assessment -> NoSource\n\
         | level_answer(n, a) -> OpenConflict under holds(n, Covered, a) && holds(n, NotCovered, a)\n\
         | level_answer(n, a) -> Covered under holds(n, Covered, a) && !holds(n, NotCovered, a)\n\
         | level_answer(n, a) -> NotCovered under holds(n, NotCovered, a) && !holds(n, Covered, a)\n\
         | level_answer(n, a) -> Discretion under holds(n, Discretion, a) && !holds(n, Covered, a) && !holds(n, NotCovered, a)\n\n\
         | law(a: Attack): Assessment -> NoSource\n\
         | law(a) -> Covered under a.f0 == Yes && a.f1 == Yes\n\n\
         | ranking(statute: Assessment, supreme: Assessment, appeal: Assessment, district: Assessment): Assessment -> district\n\
         | ranking(statute, supreme, appeal, district) -> statute under statute != NoSource\n\
         | ranking(statute, supreme, appeal, district) -> supreme under statute == NoSource && supreme != NoSource\n\
         | ranking(statute, supreme, appeal, district) -> appeal under statute == NoSource && supreme == NoSource && appeal != NoSource\n\n\
         | answer(a: Attack): Assessment -> ranking(law(a), level_answer(Supreme, a), level_answer(Appeal, a), level_answer(District, a))\n\n\
         | statute_decides: answer(a) -> law(a) == NoSource || answer(a) == law(a)\n\
         | disagreement_is_open_conflict: level_answer(n, a) -> !(holds(n, Covered, a) && holds(n, NotCovered, a)) || level_answer(n, a) == OpenConflict\n",
    );
    source.push_str(&format!(
        "| reversed_ruling_never_counts: valid(R{last}, n, v, a) -> !valid(R{last}, n, v, a)\n"
    ));
    source.push_str(
        "| appeal_precedes_district: answer(a) -> law(a) != NoSource || level_answer(Supreme, a) != NoSource || level_answer(Appeal, a) == NoSource || answer(a) == level_answer(Appeal, a)\n\
         | irrelevant_finding_changes_nothing: answer(a) -> answer(a) == answer(a with { irrelevant = No })\n",
    );
    source
}

const CASE_LAW_CLAIMS: [&str; 5] = [
    "statute_decides",
    "disagreement_is_open_conflict",
    "reversed_ruling_never_counts",
    "appeal_precedes_district",
    "irrelevant_finding_changes_nothing",
];

/// Run `runa` reading at most `limit` bytes of its stdout. A run that
/// writes more is killed and gives `None`, so a regression fails at once
/// instead of streaming a script of hundreds of megabytes.
fn run_runa_bounded(arguments: &[&str], limit: usize) -> Option<(bool, String)> {
    use std::io::Read;
    let mut child = Command::new(env!("CARGO_BIN_EXE_runa"))
        .args(arguments)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("run Futuruna CLI");
    let mut stdout = Vec::new();
    child
        .stdout
        .take()
        .expect("piped stdout")
        .take(limit as u64 + 1)
        .read_to_end(&mut stdout)
        .expect("read verify output");
    if stdout.len() > limit {
        let _ = child.kill();
        let _ = child.wait();
        return None;
    }
    let status = child.wait().expect("wait for verify");
    Some((
        status.success(),
        String::from_utf8(stdout).expect("UTF-8 report"),
    ))
}

/// Each rule family is one SMT function and a call of it stays a call, so a
/// claim's script grows linearly with the model. Before, every generated
/// function inlined the families it called (`answer` held six copies of
/// `level_answer`, each with nine copies of `holds`), and the definedness
/// guard repeated every earlier operand of a disjunction: a claim's script
/// for ten rulings had up to 16 MB, for the 29 rulings of a legal model
/// over 1 GB.
#[test]
fn smt_scripts_grow_linearly_with_a_case_law_model() {
    // A claim's script may have this many bytes per byte of the model (its
    // symbols are hex-encoded; datatypes and field readers add a constant).
    const BYTES_PER_SOURCE_BYTE: usize = 8;
    let directory = std::env::temp_dir().join(format!(
        "futuruna-verify-case-law-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&directory).unwrap();
    let mut largest_scripts = Vec::new();
    for rulings in [10, 30] {
        let source = case_law_model(rulings);
        let path = directory.join(format!("case_law_{rulings}.runa"));
        std::fs::write(&path, &source).unwrap();
        let path = path.to_str().expect("UTF-8 fixture path");
        let limit = CASE_LAW_CLAIMS.len() * BYTES_PER_SOURCE_BYTE * source.len() + 16 * 1024;
        let (proved, report) =
            run_runa_bounded(&["verify", "--smt", path], limit).unwrap_or_else(|| {
                panic!("verify --smt printed more than {limit} bytes for {rulings} rulings")
            });
        let mut largest = 0;
        for claim in CASE_LAW_CLAIMS {
            let section = invariant_section(&report, claim);
            assert!(
                section.contains("(define-fun "),
                "{claim} printed no script:\n{section}"
            );
            assert!(
                section.len() <= BYTES_PER_SOURCE_BYTE * source.len(),
                "{claim} has a {} byte script for a {} byte model",
                section.len(),
                source.len()
            );
            largest = largest.max(section.len());
        }
        largest_scripts.push((source.len(), largest));

        // Without `--smt` the report holds the results, not the scripts. (When
        // Z3 is missing the report names the script in a `--smt` hint, so
        // match the script's own header and its definitions.)
        let (_, summary) = run_runa_bounded(&["verify", path], 16 * 1024)
            .expect("verify without --smt prints no script");
        assert!(
            !summary.contains("SMT-LIB2:") && !summary.contains("(define-fun "),
            "{summary}"
        );
        if z3_available() {
            assert!(proved, "{report}");
            for claim in CASE_LAW_CLAIMS {
                for output in [&report, &summary] {
                    assert!(
                        output.contains(&format!("PROVED: |{claim}| holds for every input")),
                        "missing proof for {claim}:\n{output}"
                    );
                }
            }
        } else {
            assert!(summary.contains("Z3 not found"), "{summary}");
        }
    }
    std::fs::remove_dir_all(&directory).unwrap();

    // Three times the rulings add at most the same bytes per added byte of
    // the model: the growth is linear, not quadratic or worse.
    let [(small_source, small_script), (large_source, large_script)] = largest_scripts[..] else {
        unreachable!("two model sizes");
    };
    assert!(
        large_script - small_script <= BYTES_PER_SOURCE_BYTE * (large_source - small_source),
        "a {small_source} byte model has a {small_script} byte script, a {large_source} byte model a {large_script} byte script"
    );
}

#[test]
fn an_unknown_in_an_imported_file_leaves_other_claims_provable() {
    if Command::new("z3").arg("--version").output().is_err() {
        return;
    }
    let claim = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/verify/imported_unknown_claim.runa");
    let output = run_runa(&["verify", claim.to_str().unwrap()]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{stdout}");
    assert!(stdout.contains("1 of 1 invariant(s) proved"), "{stdout}");
    assert!(!stdout.contains("unknown sort"), "{stdout}");
}
