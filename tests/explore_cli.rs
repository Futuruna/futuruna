#![cfg(target_os = "macos")]

use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

static NEXT_TEMP_DIR_ID: AtomicU64 = AtomicU64::new(0);
// Each public CLI owns a host-resource watchdog. Concurrent test invocations
// compete for the same host runway; serialize these end-to-end transactions,
// without disabling their production admission or containment policy.
static EXPLORE_HOST: Mutex<()> = Mutex::new(());

struct TestDirectory(PathBuf);

impl TestDirectory {
    fn new() -> Self {
        let unique_id = NEXT_TEMP_DIR_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "futuruna-explore-cli-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos(),
            unique_id
        ));
        std::fs::create_dir_all(&path).expect("create Explore CLI test directory");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestDirectory {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

fn runa() -> &'static str {
    env!("CARGO_BIN_EXE_runa")
}

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/relational-explore-stream-smoke.runa")
}

fn dependent_fiber_fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/relational-explore-dependent-fibers.runa")
}

fn replace_once(source: &str, from: &str, to: &str) -> String {
    assert_eq!(source.matches(from).count(), 1, "fixture drift: {from}");
    source.replacen(from, to, 1)
}

fn single_find_fixture(temp: &TestDirectory) -> PathBuf {
    // The automatic typed case-transition projection intentionally requires
    // exactly one FIND. Keep its additive-attachment regression separate from
    // the plural-question public contract exercised below.
    let source = std::fs::read_to_string(fixture()).unwrap();
    let source = replace_once(&source, "    find all_cases = all\n", "");
    let source = replace_once(&source, "    results all_case_summary from find all_cases {\n        group all\n        aggregate [cases = count_distinct(case_id)]\n        select [cases]\n    }\n", "");
    let path = temp.path().join("single-find.runa");
    std::fs::write(&path, source).unwrap();
    path
}

struct ExploreRun {
    invocations: Vec<Output>,
}

impl ExploreRun {
    fn appended(&self, path: &[&str]) -> u64 {
        self.invocations
            .iter()
            .map(|output| {
                let report = parse_invocation(output);
                path.iter()
                    .fold(&report, |value, key| &value[*key])
                    .as_u64()
                    .expect("reported append count")
            })
            .sum()
    }
}

fn run_explore(fixture: &Path, run_state: &Path, output: &Path) -> ExploreRun {
    run_explore_query(
        fixture,
        "relational_stream_nonempty_smoke",
        run_state,
        output,
    )
}

fn refused_before_start(output: &Output) -> bool {
    // UnsafeInitialHost is emitted before the contained child exists. Never
    // retry arbitrary failures or discard a possibly meaningful stdout report.
    const PREFIX: &str = "error: durable Explore process-group watchdog failed: host is not safe for a contained Explore child (";
    let Ok(stderr) = std::str::from_utf8(&output.stderr) else {
        return false;
    };
    let stderr = stderr.trim();
    output.status.code() == Some(1)
        && output.stdout.is_empty()
        && stderr.lines().count() == 1
        && stderr.starts_with(PREFIX)
        && stderr.ends_with(')')
}

fn run_explore_query(fixture: &Path, query: &str, run_state: &Path, output: &Path) -> ExploreRun {
    // Resource pauses are valid public outcomes even on an otherwise idle
    // shared host. Resume them through the real CLI within one bounded test
    // budget, preserving each original report rather than forging a combined
    // report. Assertions sum append counters across every invocation.
    let started = std::time::Instant::now();
    let budget = std::time::Duration::from_secs(300);
    let mut invocations = Vec::new();
    let mut attempts = 0;
    loop {
        attempts += 1;
        let remaining = budget.saturating_sub(started.elapsed());
        let time_limit = format!("{}s", remaining.as_secs().max(1));
        let result = Command::new(runa())
            .args([
                "explore",
                fixture.to_str().expect("UTF-8 Explore fixture path"),
                "--query",
                query,
                "--run-state",
                run_state.to_str().expect("UTF-8 run-state path"),
                "--output",
                output.to_str().expect("UTF-8 output path"),
                "--time-limit",
                &time_limit,
                "--json",
            ])
            .output()
            .expect("run public relational Explore command");
        let refused = refused_before_start(&result);
        let retry = refused
            || (result.status.success() && {
                let report = parse_invocation(&result);
                report["run"]["lifecycle"] == "paused"
                    && matches!(
                        report["run"]["pause_reason"]["code"].as_str(),
                        Some("resource_reserve_backoff" | "telemetry_provider_unavailable")
                    )
            });
        let delay = std::time::Duration::from_secs(5);
        let can_retry = retry && attempts < 6 && budget.saturating_sub(started.elapsed()) > delay;
        if refused && can_retry {
            eprintln!(
                "Explore launch refused on attempt {attempts}: {}",
                String::from_utf8_lossy(&result.stderr).trim()
            );
        } else {
            // Keep every actual run report and every terminal failure. A refused
            // launch has no report or appended rows to include in the counters.
            invocations.push(result);
        }
        if !can_retry {
            return ExploreRun { invocations };
        }
        eprintln!("retrying {query} after host-resource backoff (attempt {attempts})");
        std::thread::sleep(delay);
    }
}

#[test]
fn only_unambiguous_pre_start_resource_refusals_are_retryable() {
    use std::os::unix::process::ExitStatusExt;

    let message = b"error: durable Explore process-group watchdog failed: host is not safe for a contained Explore child (available memory 4193189888 bytes, required floor 1342177280 bytes, pressure level 1, sampled CPU 80.76%, swap-out growth false)\n";
    let refused = Output {
        status: std::process::ExitStatus::from_raw(1 << 8),
        stdout: Vec::new(),
        stderr: message.to_vec(),
    };
    assert!(refused_before_start(&refused));
    for output in [
        Output {
            status: std::process::ExitStatus::from_raw(0),
            ..refused.clone()
        },
        Output {
            status: std::process::ExitStatus::from_raw(9),
            ..refused.clone()
        },
        Output {
            stdout: b"{\"partial_report\":true}".to_vec(),
            ..refused.clone()
        },
        Output {
            stderr: b"error: invalid Explore source\n".to_vec(),
            ..refused.clone()
        },
        Output {
            stderr: [message.as_slice(), b"panic after launch\n"].concat(),
            ..refused.clone()
        },
        Output {
            stderr: vec![0xff],
            ..refused.clone()
        },
    ] {
        assert!(!refused_before_start(&output), "{output:?}");
    }
}

fn parse_stdout(run: &ExploreRun) -> Value {
    parse_invocation(
        run.invocations
            .last()
            .expect("at least one public invocation"),
    )
}

fn parse_invocation(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
        panic!(
            "invalid Explore JSON: {error}\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    })
}

fn assert_success(run: &ExploreRun) {
    for output in &run.invocations {
        assert!(
            output.status.success(),
            "stdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

fn assert_exact_count(count: &Value, expected: &str) {
    assert_eq!(count["status"], "exact", "count was not exact: {count}");
    assert_eq!(count["value"], expected, "unexpected exact count: {count}");
}

fn named_find<'a>(section: &'a Value, name: &str) -> &'a Value {
    section["finds"]
        .as_array()
        .expect("named FIND entries")
        .iter()
        .find(|find| find["name"] == name)
        .unwrap_or_else(|| panic!("missing FIND {name}: {section}"))
}

fn assert_complete(report: &Value) {
    assert_eq!(
        report["run"]["lifecycle"], "complete",
        "Explore did not finish: {}",
        report["run"]
    );
}

fn analysis_layer<'a>(report: &'a Value, kind: &str, name: &str) -> &'a Value {
    report["analysis"]["layers"]
        .as_array()
        .expect("analysis layers")
        .iter()
        .find(|layer| layer["kind"] == kind && layer["name"] == name)
        .unwrap_or_else(|| panic!("missing {kind} analysis layer `{name}`"))
}

fn answer_mechanism<'a>(report: &'a Value, name: &str) -> &'a Value {
    report["answer"]["mechanism_requests"]
        .as_array()
        .expect("answer mechanism requests")
        .iter()
        .find(|request| request["name"] == name)
        .unwrap_or_else(|| panic!("missing answer mechanism request `{name}`"))
}

fn answer_result<'a>(report: &'a Value, name: &str) -> &'a Value {
    report["answer"]["result_views"]
        .as_array()
        .expect("answer result views")
        .iter()
        .find(|result| result["name"] == name)
        .unwrap_or_else(|| panic!("missing answer result view `{name}`"))
}

fn stable_answer(report: &Value) -> Value {
    let mut answer = report["answer"].clone();
    for result in answer["result_views"]
        .as_array_mut()
        .expect("answer results")
    {
        // This is an invocation delta, not part of the durable answer. A
        // fresh publication appends rows; its no-work reopen appends none.
        result["counts"]
            .as_object_mut()
            .expect("result counts")
            .remove("projection_records_appended");
    }
    answer
}

fn read_json(path: &Path) -> Value {
    let bytes = std::fs::read(path).unwrap_or_else(|error| {
        panic!("read {}: {error}", path.display());
    });
    serde_json::from_slice(&bytes).unwrap_or_else(|error| {
        panic!("parse {} as JSON: {error}", path.display());
    })
}

fn read_ndjson(path: &Path) -> Vec<Value> {
    let source = std::fs::read_to_string(path).unwrap_or_else(|error| {
        panic!("read {}: {error}", path.display());
    });
    source
        .lines()
        .enumerate()
        .map(|(line_index, line)| {
            serde_json::from_str(line).unwrap_or_else(|error| {
                panic!(
                    "parse {} line {} as JSON: {error}",
                    path.display(),
                    line_index + 1
                );
            })
        })
        .collect()
}

fn artifact_path(manifest: &Value, output: &Path, kind: &str) -> PathBuf {
    let relative = manifest["artifacts"]
        .as_array()
        .expect("manifest artifacts")
        .iter()
        .find(|artifact| artifact["kind"] == kind)
        .unwrap_or_else(|| panic!("missing `{kind}` publication artifact"))["path"]
        .as_str()
        .expect("artifact path");
    output.join(relative)
}

fn named_artifact_path(manifest: &Value, output: &Path, kind: &str, name: &str) -> PathBuf {
    let relative = manifest["artifacts"]
        .as_array()
        .expect("manifest artifacts")
        .iter()
        .find(|artifact| artifact["kind"] == kind && artifact["name"] == name)
        .unwrap_or_else(|| panic!("missing `{kind}` publication artifact `{name}`"))["path"]
        .as_str()
        .expect("artifact path");
    output.join(relative)
}

fn snapshot_files(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn visit(root: &Path, directory: &Path, files: &mut BTreeMap<PathBuf, Vec<u8>>) {
        let mut entries = std::fs::read_dir(directory)
            .unwrap_or_else(|error| panic!("read {}: {error}", directory.display()))
            .collect::<Result<Vec<_>, _>>()
            .unwrap_or_else(|error| panic!("read {} entry: {error}", directory.display()));
        entries.sort_by_key(std::fs::DirEntry::file_name);
        for entry in entries {
            let path = entry.path();
            if path.is_dir() {
                visit(root, &path, files);
            } else if path.is_file() {
                let relative = path
                    .strip_prefix(root)
                    .expect("published file remains under output root")
                    .to_path_buf();
                files.insert(
                    relative,
                    std::fs::read(&path)
                        .unwrap_or_else(|error| panic!("read {}: {error}", path.display())),
                );
            }
        }
    }

    let mut files = BTreeMap::new();
    visit(root, root, &mut files);
    files
}

fn assert_reopened_snapshot(
    actual: &BTreeMap<PathBuf, Vec<u8>>,
    expected: &BTreeMap<PathBuf, Vec<u8>>,
) {
    fn first_difference(actual: &Value, expected: &Value, path: String) -> Option<String> {
        if actual == expected {
            return None;
        }
        match (actual, expected) {
            (Value::Object(a), Value::Object(b)) if a.keys().eq(b.keys()) => a
                .iter()
                .find_map(|(key, value)| first_difference(value, &b[key], format!("{path}.{key}"))),
            (Value::Array(a), Value::Array(b)) if a.len() == b.len() => a
                .iter()
                .zip(b)
                .enumerate()
                .find_map(|(i, (a, b))| first_difference(a, b, format!("{path}[{i}]"))),
            _ => Some(format!("{path}: actual {actual}, expected {expected}")),
        }
    }
    assert!(
        actual.keys().eq(expected.keys()),
        "publication file set changed"
    );
    for (path, bytes) in actual {
        if bytes != &expected[path] {
            let detail = match (
                serde_json::from_slice::<Value>(bytes),
                serde_json::from_slice::<Value>(&expected[path]),
            ) {
                (Ok(a), Ok(mut b)) => {
                    if path == Path::new("manifest.json") {
                        // Reopen authenticates a saved region closure instead
                        // of deriving it again. Only this receipt provenance
                        // changes; roots/counts and every artifact byte must
                        // remain identical.
                        for artifact in b["artifacts"].as_array_mut().unwrap() {
                            if artifact["kind"] == "subject_support_regions" {
                                let restored = a["artifacts"]
                                    .as_array()
                                    .unwrap()
                                    .iter()
                                    .find(|candidate| candidate["key"] == artifact["key"])
                                    .unwrap();
                                assert_eq!(
                                    restored["layer_roots"]["receipt_source"],
                                    "authenticated_artifact_closure"
                                );
                                assert!(matches!(
                                    artifact["layer_roots"]["receipt_source"].as_str(),
                                    Some(
                                        "derived_bounded_projection"
                                            | "authenticated_artifact_closure"
                                    )
                                ));
                                artifact["layer_roots"]["receipt_source"] =
                                    Value::String("authenticated_artifact_closure".into());
                            }
                        }
                        if a == b {
                            continue;
                        }
                    }
                    first_difference(&a, &b, "$".into())
                        .unwrap_or_else(|| "JSON encoding changed".into())
                }
                _ => "published bytes changed".into(),
            };
            panic!("{}: {detail}", path.display());
        }
    }
}

#[test]
fn relational_explore_cli_closes_an_empty_case_transition_graph_exactly() {
    let _host = EXPLORE_HOST
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let fixture = fixture();
    let temp = TestDirectory::new();
    let run_state = temp.path().join("empty-state");
    let output_directory = temp.path().join("empty-output");

    let output = run_explore_query(
        &fixture,
        "relational_stream_empty_smoke",
        &run_state,
        &output_directory,
    );
    assert_success(&output);
    let report = parse_stdout(&output);
    assert_complete(&report);
    assert_exact_count(
        &named_find(&report["counts"], "impossible")["selected"],
        "0",
    );
    assert_eq!(
        named_find(&report["answer"], "impossible")["frontier_closed"],
        true
    );
    assert_exact_count(
        &named_find(&report["answer"], "impossible")["selected_cases"],
        "0",
    );
    assert_eq!(report["publication"]["caught_up"], true);

    let manifest = read_json(&output_directory.join("manifest.json"));
    let records = read_ndjson(&artifact_path(
        &manifest,
        &output_directory,
        "selected_case_transition_graph",
    ));
    assert_eq!(records.len(), 2);
    assert_eq!(records[0]["record"]["kind"], "header");
    let closure = &records[1]["record"];
    assert_eq!(closure["kind"], "closure");
    assert_eq!(closure["frontier"], "exact");
    assert_exact_count(&closure["counts"]["selected_cases"], "0");
    assert_exact_count(&closure["counts"]["state_nodes"], "0");
    assert_exact_count(&closure["counts"]["semantic_transitions"], "0");
}

#[test]
fn relational_explore_cli_closes_a_successor_built_by_a_polymorphic_helper_exactly() {
    let _host = EXPLORE_HOST
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let temp = TestDirectory::new();
    let fixture = temp.path().join("polymorphic-helper-successor.runa");
    // `others` is polymorphic. Its call site in `neighbours` is typed by
    // instantiating `a` from the checked arguments, and the successor builds
    // each neighbour with a constructor call inside a lambda.
    std::fs::write(
        &fixture,
        r#"# Kind = Alpha | Beta | Gamma
# Row(kind: Kind, n: Int)

> others(all: List(a), current: a) -> List(a) {
    filter(all, |x| x != current)
}

> neighbours(row: Row) -> List(Row) {
    map(others([Alpha, Beta, Gamma], row.kind), |kind| Row(kind = kind, n = row.n))
}

? explore polymorphic_helper_successor {
    from {
        vary kind in [Alpha, Beta, Gamma]
        let before = Row(kind = kind, n = 0)
        given context = ()
    }

    transition after in neighbours(before)
    find all_cases = all
    find changed = matches of before.kind != after.kind

    results changed_summary from find changed {
        group all
        aggregate [cases = count_distinct(case_id)]
        select [cases]
    }
}
"#,
    )
    .expect("write polymorphic-helper Explore fixture");
    let run_state = temp.path().join("polymorphic-helper-state");
    let output_directory = temp.path().join("polymorphic-helper-output");

    let output = run_explore_query(
        &fixture,
        "polymorphic_helper_successor",
        &run_state,
        &output_directory,
    );
    assert_success(&output);
    let report = parse_stdout(&output);
    assert_complete(&report);
    // Each of the three Before rows has exactly the two other kinds as
    // neighbours, so every one of the six transitions changes the kind.
    for find in ["all_cases", "changed"] {
        assert_exact_count(&named_find(&report["counts"], find)["selected"], "6");
        assert_eq!(named_find(&report["answer"], find)["frontier_closed"], true);
        assert_exact_count(&named_find(&report["answer"], find)["selected_cases"], "6");
    }
    assert_eq!(report["publication"]["caught_up"], true);
}

#[test]
fn relational_explore_cli_closes_a_successor_built_by_a_record_update_exactly() {
    let _host = EXPLORE_HOST
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let temp = TestDirectory::new();
    let fixture = temp.path().join("record-update-successor.runa");
    // The successor copies `before` with one field replaced. Explore reads
    // the checked program before elaboration: the update is a sealed site
    // over its base and new value, and evaluates to the copied record.
    std::fs::write(
        &fixture,
        r#"# Kind = Alpha | Beta | Gamma
# Row(kind: Kind, n: Int)

> others(all: List(a), current: a) -> List(a) {
    filter(all, |x| x != current)
}

> neighbours(row: Row) -> List(Row) {
    map(others([Alpha, Beta, Gamma], row.kind), |kind| row with { kind = kind })
}

? explore record_update_successor {
    from {
        vary kind in [Alpha, Beta, Gamma]
        let before = Row(kind = kind, n = 0)
        given context = ()
    }

    transition after in neighbours(before)
    find all_cases = all
    find changed = matches of before.kind != after.kind
    find kept = matches of before.n == after.n

    results changed_summary from find changed {
        group all
        aggregate [cases = count_distinct(case_id)]
        select [cases]
    }
}
"#,
    )
    .expect("write record-update Explore fixture");
    let run_state = temp.path().join("record-update-state");
    let output_directory = temp.path().join("record-update-output");

    let output = run_explore_query(
        &fixture,
        "record_update_successor",
        &run_state,
        &output_directory,
    );
    assert_success(&output);
    let report = parse_stdout(&output);
    assert_complete(&report);
    // Each Before row has the two other kinds as neighbours; every update
    // changes the kind and keeps `n`.
    for find in ["all_cases", "changed", "kept"] {
        assert_exact_count(&named_find(&report["counts"], find)["selected"], "6");
        assert_eq!(named_find(&report["answer"], find)["frontier_closed"], true);
        assert_exact_count(&named_find(&report["answer"], find)["selected_cases"], "6");
    }
    assert_eq!(report["publication"]["caught_up"], true);
}

#[test]
fn relational_explore_cli_closes_a_successor_built_from_enum_values_exactly() {
    let _host = EXPLORE_HOST
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let temp = TestDirectory::new();
    let fixture = temp.path().join("enum-values-successor.runa");
    // The successors are the other constructors of `Kind`, read through
    // `values(Kind)` in a helper and in a find. Explore reads the checked
    // program before elaboration: the call is a constant list.
    std::fs::write(
        &fixture,
        r#"# Kind = Alpha | Beta | Gamma
# Row(kind: Kind, n: Int)

> neighbours(row: Row) -> List(Row) {
    map(filter(values(Kind), |kind| kind != row.kind), |kind| Row(kind = kind, n = row.n))
}

? explore enum_values_successor {
    from {
        vary kind in [Alpha, Beta, Gamma]
        let before = Row(kind = kind, n = 0)
        given context = ()
    }

    transition after in neighbours(before)
    find all_cases = all
    find changed = matches of before.kind != after.kind
    find to_alpha = matches of any(values(Kind), |k| k == after.kind && k == Alpha)

    results changed_summary from find changed {
        group all
        aggregate [cases = count_distinct(case_id)]
        select [cases]
    }
}
"#,
    )
    .expect("write enum-values Explore fixture");
    let run_state = temp.path().join("enum-values-state");
    let output_directory = temp.path().join("enum-values-output");

    let output = run_explore_query(
        &fixture,
        "enum_values_successor",
        &run_state,
        &output_directory,
    );
    assert_success(&output);
    let report = parse_stdout(&output);
    assert_complete(&report);
    // Each kind has the two others as neighbours; two of the six moves end
    // at Alpha.
    for (find, selected) in [("all_cases", "6"), ("changed", "6"), ("to_alpha", "2")] {
        assert_exact_count(&named_find(&report["counts"], find)["selected"], selected);
        assert_eq!(named_find(&report["answer"], find)["frontier_closed"], true);
        assert_exact_count(
            &named_find(&report["answer"], find)["selected_cases"],
            selected,
        );
    }
    assert_eq!(report["publication"]["caught_up"], true);
}

#[test]
fn relational_explore_cli_publishes_an_absent_closed_mechanism_as_exact_empty() {
    let _host = EXPLORE_HOST
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let fixture = fixture();
    let temp = TestDirectory::new();
    let run_state = temp.path().join("absent-mechanism-state");
    let output_directory = temp.path().join("absent-mechanism-output");
    let absent_mechanism_id = "a5".repeat(32);

    let fixture_source = std::fs::read_to_string(&fixture).expect("read Explore fixture");
    let next_query = fixture_source
        .find("\n? explore relational_stream_empty_smoke")
        .expect("second Explore fixture query");
    let closing_brace = fixture_source[..next_query]
        .rfind('}')
        .expect("first Explore fixture query closing brace");
    let projected_source = format!(
        "{}    starters absent_closed_mechanism from mechanisms paths for mechanism \"{}\" using values from selected_cases\n{}",
        &fixture_source[..closing_brace],
        absent_mechanism_id,
        &fixture_source[closing_brace..],
    );
    let projected_fixture = temp
        .path()
        .join("relational-explore-absent-mechanism-starters.runa");
    std::fs::write(&projected_fixture, projected_source)
        .expect("write absent-mechanism Explore fixture");

    let output = run_explore(&projected_fixture, &run_state, &output_directory);
    assert_success(&output);
    let report = parse_stdout(&output);
    assert_complete(&report);
    assert_eq!(report["publication"]["caught_up"], true);

    let manifest = read_json(&output_directory.join("manifest.json"));
    let starter_artifact = manifest["artifacts"]
        .as_array()
        .expect("manifest artifacts")
        .iter()
        .find(|artifact| {
            artifact["kind"] == "subject_starter_support"
                && artifact["name"] == "absent_closed_mechanism"
        })
        .expect("absent subject starter artifact");
    assert_eq!(
        starter_artifact["structural_subject_membership"],
        "absent_from_closed_structural_catalog"
    );
    assert_eq!(
        starter_artifact["availability"],
        serde_json::json!({
            "status": "exact_projection_available",
            "exact_case_count": "0",
        })
    );

    let starter_records = read_ndjson(&named_artifact_path(
        &manifest,
        &output_directory,
        "subject_starter_support",
        "absent_closed_mechanism",
    ));
    assert_eq!(
        starter_records
            .iter()
            .map(|record| record["record"]["kind"]
                .as_str()
                .expect("starter record kind"))
            .collect::<Vec<_>>(),
        vec![
            "subject_starters_header",
            "subject_starters_page",
            "subject_starters_closure",
        ]
    );
    assert_eq!(starter_records[0]["record"]["exact_case_count"], "0");
    assert!(starter_records[1]["record"]["members"]
        .as_array()
        .expect("empty terminal starter page members")
        .is_empty());
    assert_eq!(starter_records[1]["record"]["exhausted"], true);
    assert_eq!(starter_records[2]["record"]["exact_case_count"], "0");
    assert_eq!(
        starter_records[2]["record"]["exact_distinct_starter_count"],
        "0"
    );

    let region_artifact = manifest["artifacts"]
        .as_array()
        .expect("manifest artifacts")
        .iter()
        .find(|artifact| {
            artifact["kind"] == "subject_support_regions"
                && artifact["name"] == "absent_closed_mechanism_regions"
        })
        .expect("absent subject support-region artifact");
    assert_eq!(
        region_artifact["structural_subject_membership"],
        "absent_from_closed_structural_catalog"
    );
    assert_eq!(region_artifact["exact_case_count"], "0");
    assert_eq!(
        region_artifact["availability"]["status"],
        "exact_support_navigation_available"
    );

    let region_records = read_ndjson(&named_artifact_path(
        &manifest,
        &output_directory,
        "subject_support_regions",
        "absent_closed_mechanism_regions",
    ));
    assert_eq!(region_records.len(), 2);
    assert_eq!(
        region_records[0]["record"]["kind"],
        "subject_support_regions_header"
    );
    assert_eq!(
        region_records[1]["record"]["kind"],
        "subject_support_regions_closure"
    );
    assert_eq!(
        region_records[1]["record"]["counts"]["total_cases"]["value"],
        "0"
    );
    assert_eq!(
        region_records[1]["record"]["counts"]["total_distinct_starters"]["value"],
        "0"
    );
}

#[test]
fn relational_explore_cli_recovers_pending_unmaterialized_graph_publication_exactly() {
    let _host = EXPLORE_HOST
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let fixture = fixture();
    let temp = TestDirectory::new();
    let run_state = temp.path().join("transition-graph-recovery-state");
    let output_directory = temp.path().join("transition-graph-recovery-output");

    let fixture_source = std::fs::read_to_string(&fixture).expect("read Explore fixture");
    let query_start = fixture_source
        .find("? explore relational_stream_empty_smoke")
        .expect("small durable publication fixture query");
    let bounded_query = fixture_source[query_start..]
        .replacen("before in range(0, 2)", "before in range(0, 257)", 1)
        .replacen(
            "where transition after == before + 1",
            "where transition before == 0 || before == 2",
            1,
        );
    let bounded_query = replace_once(
        &bounded_query,
        "find impossible = matches of before < 0",
        "find impossible = matches of before == 2",
    );
    let nonuniform_source = format!("{}{bounded_query}", &fixture_source[..query_start]);
    let nonuniform_fixture = temp
        .path()
        .join("relational-explore-nonuniform-admission.runa");
    std::fs::write(&nonuniform_fixture, &nonuniform_source)
        .expect("write nonuniform Explore fixture");
    let initial = run_explore_query(
        &nonuniform_fixture,
        "relational_stream_empty_smoke",
        &run_state,
        &output_directory,
    );
    assert_success(&initial);
    let initial_report = parse_stdout(&initial);
    assert_complete(&initial_report);
    assert_exact_count(&initial_report["counts"]["admitted"], "2");
    assert_exact_count(
        &named_find(&initial_report["counts"], "impossible")["selected"],
        "1",
    );

    let closing_brace = nonuniform_source
        .rfind('}')
        .expect("bounded Explore fixture query closing brace");
    let projected_source = format!(
        "{}    transitions durable_case_graph from all cases\n{}",
        &nonuniform_source[..closing_brace],
        &nonuniform_source[closing_brace..],
    );
    let projected_fixture = temp.path().join("relational-explore-with-full-graph.runa");
    std::fs::write(&projected_fixture, projected_source).expect("write projected Explore fixture");

    let attached = run_explore_query(
        &projected_fixture,
        "relational_stream_empty_smoke",
        &run_state,
        &output_directory,
    );
    assert_success(&attached);
    let attached_report = parse_stdout(&attached);
    assert_complete(&attached_report);
    assert_eq!(
        attached.appended(&["run", "appended", "semantic_events"]),
        0
    );

    let manifest_path = output_directory.join("manifest.json");
    let manifest_before_recovery = read_json(&manifest_path);
    let graph_artifact_before_recovery = manifest_before_recovery["artifacts"]
        .as_array()
        .expect("manifest artifacts")
        .iter()
        .find(|artifact| {
            artifact["kind"] == "semantic_transition_graph"
                && artifact["name"] == "durable_case_graph"
        })
        .expect("full semantic transition graph artifact")
        .clone();
    let graph_path = output_directory.join(
        graph_artifact_before_recovery["path"]
            .as_str()
            .expect("semantic transition graph path"),
    );
    let graph_bytes_before_recovery = std::fs::read(&graph_path).expect("read graph publication");
    let graph_records = read_ndjson(&graph_path);
    assert_eq!(graph_records.len(), 2);
    assert_eq!(graph_records[0]["record"]["kind"], "header");
    let terminal = &graph_records[1]["record"];
    assert_eq!(terminal["kind"], "unmaterialized");
    let counts = terminal["counts"].clone();
    assert_eq!(
        counts
            .as_object()
            .expect("terminal count vector")
            .keys()
            .map(String::as_str)
            .collect::<BTreeSet<_>>(),
        BTreeSet::from([
            "D_C_cases",
            "D_T_transitions",
            "M_by_question",
            "U_C_cases",
            "U_T_transitions",
            "state_nodes",
        ])
    );
    assert_eq!(
        terminal["materialized_universe_cases"], counts["U_C_cases"],
        "the retained U_C count must match the explicit materialized universe"
    );
    assert_eq!(
        graph_artifact_before_recovery["graph_projection"]["frontier"]["counts"],
        counts
    );
    assert_eq!(
        graph_artifact_before_recovery["layer_roots"]["counts"],
        counts
    );
    assert_eq!(
        graph_artifact_before_recovery["graph_projection"]["frontier"]["materialized_content_root"],
        terminal["materialized_content_root"]
    );
    assert_eq!(
        graph_artifact_before_recovery["layer_roots"]["transition_support_root"],
        terminal["materialized_content_root"]
    );

    // Simulate a crash after both graph lines reached disk but before the
    // pending publication cursor committed either line. Reopening must replay
    // the durable journal, reconstruct the projection, authenticate the tail,
    // and adopt the exact bytes without appending or rewriting them.
    let cursor_path = output_directory.join(".publication-cursor-v20.json");
    let mut cursor = read_json(&cursor_path);
    let artifact_key = graph_artifact_before_recovery["key"]
        .as_str()
        .expect("semantic transition graph artifact key");
    let final_graph_cursor = cursor["artifacts"][artifact_key].clone();
    let mut genesis = Sha256::new();
    genesis.update(b"futuruna.explore.publication-prefix.v18");
    genesis.update((artifact_key.len() as u64).to_be_bytes());
    genesis.update(artifact_key.as_bytes());
    let presentation_digest = final_graph_cursor["presentation_digest"]
        .as_str()
        .expect("artifact presentation digest");
    assert_eq!(presentation_digest.len(), 64);
    for index in (0..64).step_by(2) {
        genesis.update([u8::from_str_radix(&presentation_digest[index..index + 2], 16).unwrap()]);
    }
    let genesis = genesis
        .finalize()
        .iter()
        .fold(String::with_capacity(64), |mut encoded, byte| {
            use std::fmt::Write as _;
            write!(&mut encoded, "{byte:02x}").expect("write digest hex");
            encoded
        });
    let checkpoint = cursor["checkpoint"].clone();
    cursor["artifacts"][artifact_key] = serde_json::json!({
        "kind": "semantic_transition_graph",
        "path": graph_artifact_before_recovery["path"].clone(),
        "presentation_digest": presentation_digest,
        "source": {
            "kind": "flat",
            "next_source_ordinal": "0",
        },
        "line_count": "0",
        "byte_len": 0,
        "prefix_digest": genesis,
        "last_line": null,
    });
    cursor["pending"] = serde_json::json!({
        "checkpoint": checkpoint,
        "artifact_key": artifact_key,
        "first_source": {
            "kind": "flat",
            "next_source_ordinal": "0",
        },
        "source_end": {
            "kind": "flat",
            "source_end": "2",
        },
        "first_line_count": "0",
        "first_byte_len": 0,
        "first_prefix_digest": genesis,
        "first_last_line": null,
        "max_line_bytes": 1 << 20,
    });
    std::fs::write(
        &cursor_path,
        serde_json::to_vec(&cursor).expect("serialize pending publication cursor"),
    )
    .expect("install pending publication cursor");

    let resumed = run_explore_query(
        &projected_fixture,
        "relational_stream_empty_smoke",
        &run_state,
        &output_directory,
    );
    assert_success(&resumed);
    let resumed_report = parse_stdout(&resumed);
    assert_complete(&resumed_report);
    assert_eq!(resumed.appended(&["run", "appended", "semantic_events"]), 0);
    assert_eq!(resumed.appended(&["publication", "lines_appended"]), 0);
    assert_eq!(
        std::fs::read(&graph_path).expect("read recovered graph publication"),
        graph_bytes_before_recovery,
        "journal replay and cursor recovery must reproduce byte-identical graph records"
    );
    let recovered_cursor = read_json(&cursor_path);
    assert_eq!(recovered_cursor["pending"], Value::Null);
    assert_eq!(
        recovered_cursor["artifacts"][artifact_key], final_graph_cursor,
        "recovery must restore the same committed graph cursor"
    );
    let manifest_after_recovery = read_json(&manifest_path);
    let graph_artifact_after_recovery = manifest_after_recovery["artifacts"]
        .as_array()
        .expect("recovered manifest artifacts")
        .iter()
        .find(|artifact| {
            artifact["kind"] == "semantic_transition_graph"
                && artifact["name"] == "durable_case_graph"
        })
        .expect("recovered full semantic transition graph artifact");
    assert_eq!(
        graph_artifact_after_recovery, &graph_artifact_before_recovery,
        "record metadata and layer roots must be deterministic after reopen"
    );
    assert_eq!(
        graph_artifact_after_recovery["graph_projection"]["frontier"]["counts"],
        terminal["counts"]
    );
    assert_eq!(
        graph_artifact_after_recovery["layer_roots"]["counts"],
        terminal["counts"]
    );
}

#[test]
fn relational_explore_cli_closes_dependent_source_and_successor_fibers_exactly() {
    let _host = EXPLORE_HOST
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let fixture = dependent_fiber_fixture();
    let temp = TestDirectory::new();
    let run_state = temp.path().join("dependent-fibers-state");
    let output_directory = temp.path().join("dependent-fibers-output");

    let output = run_explore_query(
        &fixture,
        "relational_stream_dependent_fibers_smoke",
        &run_state,
        &output_directory,
    );
    assert_success(&output);
    let first = parse_stdout(&output);

    assert_complete(&first);
    assert_eq!(first["coverage"]["relation_closed"], true);
    assert_eq!(named_find(&first["coverage"], "all_cases")["closed"], true);
    assert_eq!(first["coverage"]["analysis_closed"], true);
    assert_exact_count(&first["counts"]["sources"], "4");
    assert_exact_count(&first["counts"]["cases"], "4");
    assert_exact_count(&first["counts"]["admitted"], "4");
    assert_exact_count(&named_find(&first["counts"], "all_cases")["selected"], "4");
    assert_exact_count(
        &named_find(&first["counts"], "all_cases")["not_selected"],
        "0",
    );

    let mechanisms = analysis_layer(&first, "mechanisms", "dependent_paths");
    assert_eq!(mechanisms["status"], "mechanism_closed");
    assert_exact_count(&mechanisms["counts"]["target_cases"], "4");
    assert_exact_count(&mechanisms["counts"]["incidence_cases"], "4");
    assert_exact_count(&mechanisms["counts"]["raw_signatures"], "1");
    assert_exact_count(&mechanisms["counts"]["structural_mechanisms"], "1");
    assert_eq!(mechanisms["support_closure_totals"]["target_cases"], "4");
    assert_eq!(mechanisms["support_closure_totals"]["target_starters"], "3");

    let manifest = read_json(&output_directory.join("manifest.json"));
    let case_rows = read_ndjson(&named_artifact_path(
        &manifest,
        &output_directory,
        "result_view",
        "dependent_cases",
    ));
    let mut cases_by_id = BTreeMap::new();
    let mut extensional_cases = BTreeSet::new();
    for row in case_rows {
        assert_eq!(row["record"]["kind"], "selected_case");
        let values = &row["record"]["values"];
        let case_id = values["case_id"]["value"]
            .as_str()
            .expect("dependent-fiber CaseId")
            .to_owned();
        let action = values["context"]["fields"]["action"]
            .as_i64()
            .expect("dependent-fiber Context action");
        let before = values["before"].as_i64().expect("dependent-fiber Before");
        let after = values["after"].as_i64().expect("dependent-fiber After");
        assert!(
            cases_by_id
                .insert(case_id, (action, before, after))
                .is_none(),
            "duplicate canonical CaseId"
        );
        extensional_cases.insert((action, before, after));
    }
    assert_eq!(
        extensional_cases,
        BTreeSet::from([(0, 1, 2), (0, 2, 3), (0, 2, 4), (1, 2, 3)])
    );

    let transition_records = read_ndjson(&artifact_path(
        &manifest,
        &output_directory,
        "selected_case_transition_graph",
    ));
    let transition_rows = transition_records
        .iter()
        .filter(|row| row["record"]["kind"] == "case_transition")
        .collect::<Vec<_>>();
    assert_eq!(transition_rows.len(), 4);
    let mut same_numeric_transition_ids = BTreeSet::new();
    let mut same_numeric_actions = BTreeSet::new();
    for row in transition_rows {
        let record = &row["record"];
        let case_id = record["case_id"].as_str().expect("transition CaseId");
        let expected = cases_by_id
            .get(case_id)
            .expect("transition must retain exact case support");
        let action = record["context"]["fields"]["action"]
            .as_i64()
            .expect("transition Context action");
        let before = record["before"].as_i64().expect("transition Before");
        let after = record["after"].as_i64().expect("transition After");
        assert_eq!((action, before, after), *expected);
        if before == 2 && after == 3 {
            same_numeric_actions.insert(action);
            same_numeric_transition_ids.insert(
                record["transition_id"]
                    .as_str()
                    .expect("TransitionId")
                    .to_owned(),
            );
        }
    }
    assert_eq!(same_numeric_actions, BTreeSet::from([0, 1]));
    assert_eq!(same_numeric_transition_ids.len(), 2);
    let transition_closure = transition_records
        .iter()
        .find(|row| row["record"]["kind"] == "closure")
        .expect("dependent transition closure");
    assert_exact_count(
        &transition_closure["record"]["counts"]["selected_cases"],
        "4",
    );
    assert_exact_count(&transition_closure["record"]["counts"]["state_nodes"], "4");
    assert_exact_count(
        &transition_closure["record"]["counts"]["semantic_transitions"],
        "4",
    );

    let support_observations = read_ndjson(&artifact_path(
        &manifest,
        &output_directory,
        "mechanism_support_observations",
    ));
    assert!(
        !support_observations.is_empty(),
        "dependent mechanism must publish at least one support observation"
    );
    assert!(support_observations.iter().all(|row| {
        row["schema_version"] == 20 && row["record"]["kind"] == "mechanism_support_observation"
    }));
    let automatic_slice_id = support_observations
        .iter()
        .find(|row| {
            row["record"]["slice"]["subject"]["kind"] == "mechanism"
                && row["record"]["slice"]["selection"]["kind"] == "total"
        })
        .and_then(|row| row["record"]["slice"]["slice_id"].as_str())
        .expect("automatic dependent support-slice ID");
    let mechanism_support = support_observations
        .iter()
        .rev()
        .find(|row| row["record"]["slice"]["slice_id"] == automatic_slice_id)
        .expect("latest dependent mechanism support observation");
    assert_eq!(mechanism_support["record"]["status"]["kind"], "sealed");
    assert_eq!(mechanism_support["record"]["target_frontier"], "closed");
    assert_exact_count(&mechanism_support["record"]["case_support"]["count"], "4");
    assert_exact_count(
        &mechanism_support["record"]["starter_support"]["count"],
        "3",
    );
    assert_eq!(
        mechanism_support["record"]["starter_support"]["starter_set_status"],
        "exact_starter_set"
    );
    assert_eq!(
        mechanism_support["record"]["correlated_support_status"],
        "exact_correlated_support"
    );
    let audit_lineage = &mechanism_support["record"]["audit_lineage"];
    assert_eq!(
        audit_lineage["support_slice_id"],
        mechanism_support["record"]["slice"]["slice_id"]
    );
    assert_eq!(
        audit_lineage["mechanism_request_id"],
        mechanism_support["record"]["request_id"]
    );
    assert_eq!(
        audit_lineage["target_id"],
        mechanism_support["record"]["slice"]["target"]
    );
    assert_eq!(
        audit_lineage["subject"],
        mechanism_support["record"]["slice"]["subject"]
    );
    assert_eq!(
        audit_lineage["route"],
        mechanism_support["record"]["slice"]["selection"]
    );
    assert_eq!(
        audit_lineage["relation_id"],
        manifest["identity"]["relation_id"]
    );
    assert_eq!(
        audit_lineage["admission_id"],
        manifest["identity"]["admission_id"]
    );
    assert_eq!(
        audit_lineage["question_id"],
        named_find(&first["counts"], "all_cases")["question_id"]
    );
    assert_eq!(
        audit_lineage["source_coverage_manifest_digest"],
        manifest["identity"]["source_coverage_manifest_digest"]
    );
    for schema_field in ["state_schema_id", "context_schema_id", "transition_type_id"] {
        assert!(audit_lineage[schema_field]
            .as_str()
            .is_some_and(|digest| digest.len() == 64));
    }

    let checkpoint = first["run"]["checkpoint"].clone();
    let identity = first["query"]["identity"].clone();
    let closure_root = first["analysis"]["analysis_closure_set_root"].clone();
    let resumed_output = run_explore_query(
        &fixture,
        "relational_stream_dependent_fibers_smoke",
        &run_state,
        &output_directory,
    );
    assert_success(&resumed_output);
    let resumed = parse_stdout(&resumed_output);
    assert_complete(&resumed);
    assert_eq!(
        resumed_output.appended(&["run", "appended", "semantic_batches"]),
        0
    );
    assert_eq!(
        resumed_output.appended(&["run", "appended", "semantic_events"]),
        0
    );
    assert_eq!(
        resumed_output.appended(&["publication", "lines_appended"]),
        0
    );
    assert_eq!(resumed["query"]["identity"], identity);
    assert_eq!(resumed["run"]["checkpoint"], checkpoint);
    assert_eq!(
        resumed["analysis"]["analysis_closure_set_root"],
        closure_root
    );
}

#[test]
fn relational_explore_cli_attaches_route_conditioned_node_starters_without_reexploration() {
    let _host = EXPLORE_HOST
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let temp = TestDirectory::new();
    let fixture = single_find_fixture(&temp);
    let run_state = temp.path().join("state");
    let output_directory = temp.path().join("output");

    let first_output = run_explore(&fixture, &run_state, &output_directory);
    assert_success(&first_output);
    let first = parse_stdout(&first_output);

    assert_eq!(first["schema"], "futuruna.explore.relational-stream.v11");
    assert_eq!(first["schema_version"], 11);
    assert_eq!(first["query"]["name"], "relational_stream_nonempty_smoke");
    assert_complete(&first);
    assert!(first["run"].get("preparation_wall_milliseconds").is_none());
    assert!(first["run"].get("slice_budget_milliseconds").is_none());
    assert!(first_output.appended(&["run", "appended", "semantic_events"]) > 0);
    assert_exact_count(&first["counts"]["cases"], "4");
    assert_exact_count(
        &named_find(&first["counts"], "interesting")["selected"],
        "2",
    );
    assert_exact_count(
        &named_find(&first["counts"], "interesting")["not_selected"],
        "2",
    );

    assert_eq!(first["answer"]["population"], "before_after_cases");
    assert_eq!(
        named_find(&first["answer"], "interesting")["frontier_closed"],
        true
    );
    assert_eq!(first["answer"]["analysis_frontier_closed"], true);
    assert_eq!(first["answer"]["source_coverage_has_gaps"], false);
    assert_exact_count(
        &named_find(&first["answer"], "interesting")["selected_cases"],
        "2",
    );
    assert_exact_count(&first["answer"]["counts"]["admitted_cases"], "4");
    let answer_paths = answer_mechanism(&first, "paths");
    assert_exact_count(&answer_paths["counts"]["structural_mechanisms"], "1");
    assert_exact_count(&answer_paths["counts"]["successful_cases"], "2");
    assert_exact_count(&answer_paths["counts"]["unavailable_cases"], "0");
    assert_eq!(
        answer_paths["sealed_target_support"]["distinct_target_starters"],
        "2"
    );
    assert!(answer_paths["evidence"]["structural_closure_root"]
        .as_str()
        .is_some_and(|root| root.len() == 64));
    assert!(answer_paths["evidence"]["starter_support_closure_root"]
        .as_str()
        .is_some_and(|root| root.len() == 64));

    let selected_cases = analysis_layer(&first, "result", "selected_cases");
    assert_eq!(selected_cases["status"], "result_published");
    assert_exact_count(&selected_cases["counts"]["projection_records"], "2");

    let mechanisms = analysis_layer(&first, "mechanisms", "paths");
    assert_eq!(mechanisms["status"], "mechanism_closed");
    assert_exact_count(&mechanisms["counts"]["target_cases"], "2");
    assert_exact_count(&mechanisms["counts"]["incidence_cases"], "2");
    assert_exact_count(&mechanisms["counts"]["structural_mechanisms"], "1");
    assert_exact_count(&mechanisms["counts"]["execution_profiles"], "1");
    assert_eq!(mechanisms["support_closure_totals"]["target_cases"], "2");
    assert_eq!(
        mechanisms["support_closure_totals"]["successful_cases"],
        "2"
    );
    assert_eq!(
        mechanisms["support_closure_totals"]["signature_fibers"],
        "1"
    );
    assert_eq!(mechanisms["support_closure_totals"]["target_starters"], "2");
    let support_observation_summary = &mechanisms["support_observations"];
    assert_eq!(
        support_observation_summary["total"]["points"],
        support_observation_summary["automatic"]["points"]
    );
    assert_eq!(
        support_observation_summary["explicit"]["demand_registrations"],
        "0"
    );
    assert_eq!(support_observation_summary["explicit"]["points"], "0");
    assert_eq!(
        support_observation_summary["explicit"]["node_edge_scheduler"],
        serde_json::json!({
            "registered_slices": "0",
            "ready_slices": "0",
            "pending_backfill_slices": "0",
            "dirty_slices": "0",
            "unsealed_slices": "0",
            "observed_slices": "0",
            "sealed_slices": "0",
        })
    );

    let structural_incidences = analysis_layer(&first, "result", "structural_incidences");
    assert_eq!(structural_incidences["status"], "result_published");
    assert_exact_count(&structural_incidences["counts"]["projection_records"], "2");
    let mechanism_summary = analysis_layer(&first, "result", "mechanism_summary");
    assert_eq!(mechanism_summary["status"], "result_published");
    assert_exact_count(&mechanism_summary["counts"]["projection_records"], "1");
    let mechanism_preview = &mechanism_summary["grouped_preview"];
    assert_exact_count(&mechanism_preview["counts"]["raw_groups"], "1");
    assert_exact_count(&mechanism_preview["counts"]["output_groups"], "1");
    assert_eq!(mechanism_preview["preview"]["status"]["kind"], "complete");
    assert_eq!(
        mechanism_preview["preview"]["rows"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let mechanism_preview_row = &mechanism_preview["preview"]["rows"][0];
    assert_eq!(mechanism_preview_row["projection_ordinal"], "0");
    assert!(mechanism_preview_row.get("record_id").is_none());
    assert!(mechanism_preview_row.get("member_count").is_none());
    assert_eq!(mechanism_preview_row["values"]["mechanisms"], 1);
    assert_eq!(mechanism_preview_row["values"]["execution_profiles"], 1);
    assert_eq!(mechanism_preview_row["values"]["raw_signatures"], 1);
    assert_eq!(mechanism_preview_row["values"]["explained_cases"], 2);
    let answer_mechanism_summary = answer_result(&first, "mechanism_summary");
    assert_eq!(
        &answer_mechanism_summary["grouped_result"],
        mechanism_preview
    );

    assert_eq!(first["publication"]["caught_up"], true);
    assert_eq!(
        first["publication"]["artifacts_caught_up"],
        first["publication"]["artifact_count"]
    );

    let manifest = read_json(&output_directory.join("manifest.json"));
    assert_eq!(manifest["schema_version"], 20);
    for key in [
        "version",
        "manifest_digest",
        "semantic_dependency_digest",
        "has_gaps",
        "entries",
    ] {
        assert_eq!(
            first["source_coverage"][key], manifest["source_coverage"][key],
            "source-coverage `{key}` diverged between the CLI report and publication manifest"
        );
    }
    assert_eq!(
        first["source_coverage"]["entry_count"],
        serde_json::json!(manifest["source_coverage"]["entries"]
            .as_array()
            .expect("published source-coverage entries")
            .len())
    );
    assert_eq!(
        manifest["publication_cursor"]["file"],
        ".publication-cursor-v20.json"
    );
    let publication_cursor = read_json(&output_directory.join(".publication-cursor-v20.json"));
    assert_eq!(publication_cursor["schema_version"], 20);
    let report_artifacts = first["publication"]["artifacts"]
        .as_array()
        .expect("report publication artifacts");
    let manifest_artifacts = manifest["artifacts"]
        .as_array()
        .expect("manifest artifacts");
    assert_eq!(report_artifacts.len(), manifest_artifacts.len());
    for (reported, manifested) in report_artifacts.iter().zip(manifest_artifacts) {
        for key in [
            "key",
            "name",
            "kind",
            "published_lines",
            "published_bytes",
            "caught_up_to_journal_prefix",
            "prefix_digest",
            "layer_roots",
        ] {
            assert_eq!(reported[key], manifested[key], "artifact `{key}` diverged");
        }
        assert_eq!(reported["relative_path"], manifested["path"]);
    }
    assert!(manifest["artifacts"]
        .as_array()
        .expect("manifest artifacts")
        .iter()
        .all(|artifact| artifact["kind"] != "subject_starter_support"));

    let selected_artifact = manifest["artifacts"]
        .as_array()
        .expect("manifest artifacts")
        .iter()
        .find(|artifact| artifact["kind"] == "result_view" && artifact["name"] == "selected_cases")
        .expect("selected-cases result artifact");
    let selected_path = selected_artifact["path"]
        .as_str()
        .expect("selected-cases artifact path");
    let selected_records = read_ndjson(&output_directory.join(selected_path));
    assert_eq!(selected_records.len(), 2);
    let mut selected_values_by_case = BTreeMap::new();
    for selected in &selected_records {
        assert_eq!(selected["schema_version"], 20);
        assert_eq!(selected["record"]["kind"], "selected_case");
        assert_eq!(selected["record"]["row_id"]["kind"], "case");
        assert_eq!(selected["record"]["values"]["case_id"]["kind"], "case_id");
        assert_eq!(
            selected["record"]["row_id"]["case_id"],
            selected["record"]["values"]["case_id"]["value"]
        );
        assert_eq!(
            selected["record"]["values"]["context"],
            serde_json::json!({ "kind": "unit" })
        );
        let case_id = selected["record"]["row_id"]["case_id"]
            .as_str()
            .expect("selected case ID")
            .to_owned();
        let before = selected["record"]["values"]["before"]
            .as_i64()
            .expect("selected before value");
        let after = selected["record"]["values"]["after"]
            .as_i64()
            .expect("selected after value");
        assert!(
            selected_values_by_case
                .insert(case_id, (before, after))
                .is_none(),
            "duplicate selected case ID"
        );
    }
    let mut selected_transitions = selected_values_by_case
        .values()
        .copied()
        .collect::<Vec<_>>();
    selected_transitions.sort_unstable();
    assert_eq!(selected_transitions, vec![(1, 2), (2, 3)]);

    let structural_incidence_artifact = manifest["artifacts"]
        .as_array()
        .expect("manifest artifacts")
        .iter()
        .find(|artifact| {
            artifact["kind"] == "result_view" && artifact["name"] == "structural_incidences"
        })
        .expect("structural-incidence result artifact");
    let structural_incidence_records = read_ndjson(
        &output_directory.join(
            structural_incidence_artifact["path"]
                .as_str()
                .expect("structural-incidence artifact path"),
        ),
    );
    let incidence_rows = structural_incidence_records
        .iter()
        .filter(|record| record["record"]["kind"] == "result_row")
        .collect::<Vec<_>>();
    assert_eq!(incidence_rows.len(), 2);
    let mut raw_signatures = BTreeSet::new();
    let mut structural_mechanisms = BTreeSet::new();
    let mut execution_profiles = BTreeSet::new();
    let mut mechanism_transition_by_case = BTreeMap::new();
    for row in incidence_rows {
        assert_eq!(row["record"]["row_id"]["kind"], "incidence");
        let values = &row["record"]["values"];
        assert_eq!(values["case_id"]["kind"], "case_id");
        assert_eq!(values["signature_id"]["kind"], "signature_id");
        assert_eq!(
            values["structural_mechanism_id"]["kind"],
            "structural_mechanism_id"
        );
        assert_eq!(
            values["execution_profile_id"]["kind"],
            "execution_profile_id"
        );
        assert_eq!(
            row["record"]["row_id"]["case_id"],
            values["case_id"]["value"]
        );
        assert_eq!(
            row["record"]["row_id"]["signature_id"],
            values["signature_id"]["value"]
        );
        assert!(
            mechanism_transition_by_case
                .insert(
                    row["record"]["row_id"]["case_id"]
                        .as_str()
                        .expect("incidence case ID")
                        .to_owned(),
                    row["record"]["row_id"]["transition_id"]
                        .as_str()
                        .expect("incidence transition ID")
                        .to_owned(),
                )
                .is_none(),
            "smoke query has one mechanism incidence per selected case"
        );
        raw_signatures.insert(
            values["signature_id"]["value"]
                .as_str()
                .expect("raw signature ID"),
        );
        structural_mechanisms.insert(
            values["structural_mechanism_id"]["value"]
                .as_str()
                .expect("structural mechanism ID"),
        );
        execution_profiles.insert(
            values["execution_profile_id"]["value"]
                .as_str()
                .expect("execution profile ID"),
        );
    }
    assert_eq!(raw_signatures.len(), 1);
    assert_eq!(structural_mechanisms.len(), 1);
    assert_eq!(execution_profiles.len(), 1);
    let mechanism_id = structural_mechanisms
        .iter()
        .next()
        .expect("one structural mechanism ID")
        .to_string();

    let case_transitions = read_ndjson(&artifact_path(
        &manifest,
        &output_directory,
        "selected_case_transition_graph",
    ));
    assert_eq!(case_transitions.len(), 4);
    assert_eq!(case_transitions[0]["record"]["kind"], "header");
    assert_eq!(
        case_transitions[0]["record"]["source_order"],
        "journal_selected_discovery"
    );
    assert_eq!(
        case_transitions[0]["record"]["value_authorization"]["authorizing_view_name"],
        "selected_cases"
    );
    let transition_rows = case_transitions
        .iter()
        .filter(|record| record["record"]["kind"] == "case_transition")
        .collect::<Vec<_>>();
    assert_eq!(transition_rows.len(), 2);
    for row in transition_rows {
        let record = &row["record"];
        let case_id = record["case_id"].as_str().expect("case-transition CaseId");
        let &(before, after) = selected_values_by_case
            .get(case_id)
            .expect("case-transition row must name a selected case");
        assert_eq!(record["context"], serde_json::json!({ "kind": "unit" }));
        assert_eq!(record["before"], before);
        assert_eq!(record["after"], after);
        assert_ne!(record["before_state_id"], record["after_state_id"]);
        let expected_transition_id = mechanism_transition_by_case
            .get(case_id)
            .expect("mechanism incidence must join through TransitionId");
        assert_eq!(
            record["transition_id"].as_str(),
            Some(expected_transition_id.as_str())
        );
    }
    let case_transition_closure = &case_transitions[3]["record"];
    assert_eq!(case_transition_closure["kind"], "closure");
    assert_eq!(case_transition_closure["frontier"], "exact");
    assert_exact_count(&case_transition_closure["counts"]["selected_cases"], "2");
    assert_exact_count(&case_transition_closure["counts"]["state_nodes"], "3");
    assert_exact_count(
        &case_transition_closure["counts"]["semantic_transitions"],
        "2",
    );
    let mechanism_summary_artifact = manifest["artifacts"]
        .as_array()
        .expect("manifest artifacts")
        .iter()
        .find(|artifact| {
            artifact["kind"] == "result_view" && artifact["name"] == "mechanism_summary"
        })
        .expect("mechanism-summary result artifact");
    let mechanism_summary_records = read_ndjson(
        &output_directory.join(
            mechanism_summary_artifact["path"]
                .as_str()
                .expect("mechanism-summary artifact path"),
        ),
    );
    let summary = mechanism_summary_records
        .iter()
        .find(|record| record["record"]["kind"] == "result_group")
        .expect("exact mechanism-summary group");
    assert_eq!(summary["record"]["disposition"], "exact");
    assert_eq!(summary["record"]["values"]["mechanisms"], 1);
    assert_eq!(summary["record"]["values"]["execution_profiles"], 1);
    assert_eq!(summary["record"]["values"]["raw_signatures"], 1);
    assert_eq!(summary["record"]["values"]["explained_cases"], 2);

    let structural_support_artifact = manifest["artifacts"]
        .as_array()
        .expect("manifest artifacts")
        .iter()
        .find(|artifact| artifact["kind"] == "mechanism_structural_support")
        .expect("mechanism structural-support artifact");
    assert_eq!(
        structural_support_artifact["record_schema"],
        "futuruna.relational-structural-mechanism-support-v8"
    );
    assert_eq!(structural_support_artifact["record_schema_version"], 8);
    let structural_support = read_ndjson(
        &output_directory.join(
            structural_support_artifact["path"]
                .as_str()
                .expect("mechanism structural-support artifact path"),
        ),
    );
    for required_kind in [
        "structural_assignment",
        "structural_quotient_closure",
        "mechanism_support_closure",
    ] {
        assert!(
            structural_support
                .iter()
                .any(|record| record["record"]["kind"] == required_kind),
            "missing `{required_kind}` structural-support record"
        );
    }
    assert!(structural_support
        .iter()
        .all(|record| record["record"]["kind"] != "structural_subject_support"));

    let support_observation_artifact = manifest["artifacts"]
        .as_array()
        .expect("manifest artifacts")
        .iter()
        .find(|artifact| artifact["kind"] == "mechanism_support_observations")
        .expect("mechanism support-observation artifact");
    assert_eq!(
        support_observation_artifact["record_schema"],
        "futuruna.relational-mechanism-support-observations-v2"
    );
    assert_eq!(support_observation_artifact["record_schema_version"], 2);
    assert_eq!(
        support_observation_artifact["path"],
        "mechanisms/paths.support-observations.ndjson"
    );
    assert_eq!(
        support_observation_artifact["automatic_schedule"],
        "every_discovered_structural_mechanism_total_slice"
    );
    assert_eq!(
        support_observation_artifact["dirty_coalescing"],
        "affected_mechanism_only"
    );
    assert_eq!(
        support_observation_artifact["seal_schedule"],
        "lazy_all_registered_slice_sweep"
    );
    let automatic_support = &support_observation_artifact["layer_roots"]["automatic_core"];
    assert_eq!(automatic_support["registered_slices"], "1");
    assert_eq!(automatic_support["dirty_slices"], "0");
    assert_eq!(automatic_support["observed_slices"], "1");
    assert_eq!(automatic_support["sealed_slices"], "1");
    let support_observation_demand_artifact = manifest["artifacts"]
        .as_array()
        .expect("manifest artifacts")
        .iter()
        .find(|artifact| artifact["kind"] == "mechanism_support_observation_demands")
        .expect("mechanism support-observation demand artifact");
    assert_eq!(
        support_observation_demand_artifact["name"],
        "paths_support_observation_demands"
    );
    assert_eq!(
        support_observation_demand_artifact["path"],
        "mechanisms/paths.support-observation-demands.ndjson"
    );
    assert_eq!(
        support_observation_demand_artifact["record_schema"],
        "futuruna.relational-mechanism-support-observation-demands-v1"
    );
    assert_eq!(
        support_observation_demand_artifact["record_schema_version"],
        1
    );
    assert_eq!(support_observation_demand_artifact["published_lines"], "0");
    assert_eq!(
        support_observation_demand_artifact["available_source_records"],
        "0"
    );
    assert_eq!(
        support_observation_demand_artifact["source_order"],
        "journal_support_observation_demand_registration_ordinal"
    );
    assert_eq!(
        support_observation_demand_artifact["shared_observations"],
        serde_json::json!({
            "artifact_key": support_observation_artifact["key"],
            "path": support_observation_artifact["path"],
            "lookup_identity": "slice.slice_id",
            "contains_automatic_and_explicit_points": true,
        })
    );
    assert_eq!(
        support_observation_demand_artifact["demand_counts"],
        serde_json::json!({
            "authored_declarations": "0",
            "unique_checked_demands": "0",
            "durable_registration_claims": "0",
            "registered_explicit_slices": "0",
            "already_registered_claims": "0",
            "automatic_whole_mechanism_overlaps": "0",
            "explicit_observed_slices": "0",
            "explicit_sealed_slices": "0",
        })
    );
    assert_eq!(
        support_observation_demand_artifact["aliases"],
        serde_json::json!([])
    );
    assert_eq!(
        support_observation_demand_artifact["explicit_scheduler"]["registry"]["registered_slices"],
        "0"
    );
    assert_eq!(
        support_observation_demand_artifact["explicit_scheduler"]["registry"]["ready_slices"],
        "0"
    );
    let support_observations = read_ndjson(
        &output_directory.join(
            support_observation_artifact["path"]
                .as_str()
                .expect("mechanism support-observation artifact path"),
        ),
    );
    assert!(
        !support_observations.is_empty(),
        "mechanism must publish at least one support observation"
    );
    assert!(support_observations.iter().all(|row| {
        row["schema_version"] == 20 && row["record"]["kind"] == "mechanism_support_observation"
    }));
    let automatic_slice_ids = support_observations
        .iter()
        .filter(|row| {
            row["record"]["slice"]["subject"]["kind"] == "mechanism"
                && row["record"]["slice"]["selection"]["kind"] == "total"
        })
        .map(|row| {
            row["record"]["slice"]["slice_id"]
                .as_str()
                .expect("automatic mechanism support-slice ID")
        })
        .collect::<BTreeSet<_>>();
    let automatically_observed_mechanisms = support_observations
        .iter()
        .filter(|row| {
            row["record"]["slice"]["subject"]["kind"] == "mechanism"
                && row["record"]["slice"]["selection"]["kind"] == "total"
        })
        .map(|row| {
            row["record"]["slice"]["subject"]["structural_mechanism_id"]
                .as_str()
                .expect("automatically observed structural mechanism ID")
        })
        .collect::<BTreeSet<_>>();
    assert_eq!(automatic_slice_ids.len(), structural_mechanisms.len());
    assert_eq!(automatically_observed_mechanisms, structural_mechanisms);
    let automatic_slice_id = automatic_slice_ids
        .iter()
        .next()
        .copied()
        .expect("automatic mechanism support-slice ID");
    let mechanism_support = support_observations
        .iter()
        .rev()
        .find(|row| row["record"]["slice"]["slice_id"] == automatic_slice_id)
        .expect("latest mechanism support observation");
    assert_eq!(mechanism_support["record"]["status"]["kind"], "sealed");
    assert_eq!(mechanism_support["record"]["target_frontier"], "closed");
    assert_eq!(
        mechanism_support["record"]["slice"]["subject"]["kind"],
        "mechanism"
    );
    assert_eq!(
        mechanism_support["record"]["slice"]["subject"]["structural_mechanism_id"],
        mechanism_id
    );
    assert_eq!(
        mechanism_support["record"]["slice"]["selection"]["kind"],
        "total"
    );
    assert_exact_count(&mechanism_support["record"]["case_support"]["count"], "2");
    assert_exact_count(
        &mechanism_support["record"]["starter_support"]["count"],
        "2",
    );
    assert_eq!(
        mechanism_support["record"]["case_support"]["bounds_relation"],
        "equal"
    );
    assert_eq!(
        mechanism_support["record"]["starter_support"]["bounds_relation"],
        "equal"
    );
    assert_eq!(
        mechanism_support["record"]["starter_support"]["starter_set_status"],
        "exact_starter_set"
    );
    assert_eq!(
        mechanism_support["record"]["starter_support"]["materialization"],
        "not_materialized"
    );
    assert_eq!(
        mechanism_support["record"]["correlated_support_status"],
        "exact_correlated_support"
    );
    let initial_observation = structural_support
        .iter()
        .find(|record| {
            record["record"]["kind"] == "structural_assignment"
                && record["record"]["assignment_ordinal"] == "0"
        })
        .expect("first structural assignment");
    let initial_observation_link = &initial_observation["record"]["initial_support_observation"];
    assert_eq!(
        initial_observation_link["artifact_key"],
        support_observation_artifact["key"]
    );
    let initial_observation_ordinal = initial_observation_link["observation_ordinal"]
        .as_str()
        .expect("first assignment support-observation ordinal")
        .parse::<usize>()
        .expect("numeric first assignment support-observation ordinal");
    let linked_observation = support_observations
        .get(initial_observation_ordinal)
        .expect("linked first assignment support observation");
    assert_eq!(
        initial_observation_link["point_id"],
        linked_observation["record"]["point_id"]
    );
    assert_eq!(
        initial_observation_link["slice_id"],
        linked_observation["record"]["slice"]["slice_id"]
    );
    assert_eq!(
        initial_observation["record"]["structural_mechanism_id"],
        linked_observation["record"]["slice"]["subject"]["structural_mechanism_id"]
    );
    assert!(support_observations[..initial_observation_ordinal]
        .iter()
        .all(|row| row["record"]["slice"]["slice_id"] != initial_observation_link["slice_id"]));

    let support_closure = structural_support
        .iter()
        .find(|record| record["record"]["kind"] == "mechanism_support_closure")
        .expect("mechanism support closure");
    let expected_automatic_slice_count = structural_mechanisms.len().to_string();
    assert_eq!(
        support_closure["record"]["counts"]["automatic_registered_support_slices"],
        expected_automatic_slice_count
    );
    assert_eq!(
        support_closure["record"]["counts"]["automatic_dirty_support_slices"],
        "0"
    );
    assert_eq!(
        support_closure["record"]["counts"]["automatic_observed_support_slices"],
        expected_automatic_slice_count
    );
    assert_eq!(
        support_closure["record"]["counts"]["automatic_sealed_support_slices"],
        expected_automatic_slice_count
    );

    let structural_definitions = read_ndjson(&artifact_path(
        &manifest,
        &output_directory,
        "mechanism_structural_definitions",
    ));
    for required_kind in [
        "structural_definition_catalog_header",
        "structural_node_definition",
        "structural_edge_definition",
        "structural_mechanism_definition",
        "structural_execution_profile_definition",
        "structural_definition_catalog_closure",
    ] {
        assert!(
            structural_definitions
                .iter()
                .any(|record| record["record"]["kind"] == required_kind),
            "missing `{required_kind}` structural-definition record"
        );
    }
    let node_definition = structural_definitions
        .iter()
        .find(|record| record["record"]["kind"] == "structural_node_definition")
        .expect("structural node definition");
    let node_id = node_definition["record"]["node_id"]
        .as_str()
        .expect("structural node ID")
        .to_owned();
    let node_projection_descriptor = node_definition["record"]["support_slices"]
        .as_array()
        .expect("node support-slice descriptors")
        .iter()
        .find(|descriptor| {
            descriptor["slice"]["subject"]["kind"] == "node"
                && descriptor["slice"]["subject"]["facet"] == "activation"
        })
        .expect("activation-node support-slice descriptor");
    assert_eq!(
        node_projection_descriptor["slice"]["subject"]["structural_node_id"],
        node_id
    );
    assert_eq!(
        node_projection_descriptor["slice"]["selection"]["kind"],
        "total"
    );
    assert_eq!(
        node_projection_descriptor["observations"]["artifact_key"],
        support_observation_artifact["key"]
    );
    assert_eq!(
        node_projection_descriptor["observations"]["path"],
        support_observation_artifact["path"]
    );
    assert_eq!(
        node_projection_descriptor["observations"]["lookup"]["value"],
        node_projection_descriptor["slice"]["slice_id"]
    );

    let case_support = read_ndjson(&artifact_path(
        &manifest,
        &output_directory,
        "case_support_graph",
    ));
    let case_support_closure = case_support
        .iter()
        .find(|record| record["record"]["kind"] == "seal")
        .expect("case-support seal");
    assert_eq!(
        case_support_closure["record"]["exact_logical_case_count"],
        "4"
    );
    assert_eq!(
        case_support_closure["record"]["exact_selected_case_count"],
        "2"
    );

    let first_next_sequence = first["run"]["checkpoint"]["next_sequence"].clone();
    let first_journal_head = first["run"]["checkpoint"]["journal_head"].clone();
    let first_artifact_count = first["publication"]["artifact_count"]
        .as_u64()
        .expect("first artifact count");

    // Model a completed publication-v20 cursor created before the automatic
    // case-transition consumer existed. The cursor remains authenticated by
    // the unchanged journal and prior artifact prefixes; removing the derived
    // graph entry/file and stale manifest exercises the additive-extension
    // path without altering semantic evidence.
    let cursor_path = output_directory.join(".publication-cursor-v20.json");
    let mut legacy_cursor = read_json(&cursor_path);
    assert!(legacy_cursor["artifacts"]
        .as_object_mut()
        .expect("publication cursor artifacts")
        .remove("graph:case-transitions")
        .is_some());
    std::fs::write(
        &cursor_path,
        serde_json::to_vec_pretty(&legacy_cursor).expect("serialize legacy publication cursor"),
    )
    .expect("write legacy publication cursor");
    std::fs::remove_file(artifact_path(
        &manifest,
        &output_directory,
        "selected_case_transition_graph",
    ))
    .expect("remove derived graph for additive attachment simulation");
    std::fs::remove_file(output_directory.join("manifest.json"))
        .expect("remove stale manifest for additive attachment simulation");
    let published_before_attachment = snapshot_files(&output_directory);

    let fixture_source = std::fs::read_to_string(&fixture).expect("read Explore fixture");
    let next_query = fixture_source
        .find("\n? explore relational_stream_empty_smoke")
        .expect("second Explore fixture query");
    let closing_brace = fixture_source[..next_query]
        .rfind('}')
        .expect("first Explore fixture query closing brace");
    let projected_source = format!(
        "{}    starters selected_activation_node_in_path from mechanisms paths for node activation \"{}\" within mechanism \"{}\" using values from selected_cases\n{}",
        &fixture_source[..closing_brace],
        node_id,
        mechanism_id,
        &fixture_source[closing_brace..],
    );
    let projected_fixture = temp
        .path()
        .join("relational-explore-with-node-starters.runa");
    std::fs::write(&projected_fixture, projected_source).expect("write projected Explore fixture");

    let attached_output = run_explore(&projected_fixture, &run_state, &output_directory);
    assert_success(&attached_output);
    let attached = parse_stdout(&attached_output);

    assert_complete(&attached);
    assert_eq!(
        attached_output.appended(&["run", "appended", "semantic_batches"]),
        0
    );
    assert_eq!(
        attached_output.appended(&["run", "appended", "semantic_events"]),
        0
    );
    assert_eq!(
        attached["run"]["checkpoint"]["next_sequence"],
        first_next_sequence
    );
    assert_eq!(
        attached["run"]["checkpoint"]["journal_head"],
        first_journal_head
    );
    assert_eq!(attached["query"]["identity"], first["query"]["identity"]);
    assert_eq!(stable_answer(&attached), stable_answer(&first));
    let attached_manifest = read_json(&output_directory.join("manifest.json"));
    let region_records = read_ndjson(&named_artifact_path(
        &attached_manifest,
        &output_directory,
        "subject_support_regions",
        "selected_activation_node_in_path_regions",
    ));
    assert_eq!(
        region_records.first().unwrap()["record"]["kind"],
        "subject_support_regions_header"
    );
    let region_closure = &region_records.last().unwrap()["record"];
    assert_eq!(region_closure["kind"], "subject_support_regions_closure");
    assert_exact_count(&region_closure["counts"]["total_cases"], "2");
    assert_exact_count(&region_closure["counts"]["total_distinct_starters"], "2");
    assert_eq!(
        attached_output.appended(&["publication", "lines_appended"]),
        7 + region_records.len() as u64
    );
    assert_eq!(
        attached_output.appended(&["publication", "source_ordinals_advanced"]),
        7 + region_records.len() as u64
    );
    assert_eq!(attached["publication"]["caught_up"], true);
    assert_eq!(
        attached["publication"]["artifact_count"],
        first_artifact_count + 2
    );

    assert_eq!(attached_manifest["schema_version"], 20);
    for identity_key in [
        "checked_program",
        "relation_id",
        "admission_id",
        "question_ids",
        "analysis_graph_digest",
        "journal_id",
    ] {
        assert_eq!(
            attached_manifest["identity"][identity_key], manifest["identity"][identity_key],
            "starter attachment changed core identity `{identity_key}`"
        );
    }
    assert_ne!(
        attached_manifest["identity"]["starter_consumer_set_id"],
        manifest["identity"]["starter_consumer_set_id"]
    );
    let attached_case_transition_path = artifact_path(
        &attached_manifest,
        &output_directory,
        "selected_case_transition_graph",
    );
    // Projection payload and order are stable. The envelope authorization is
    // deliberately the checkpoint at which this additive publication occurs,
    // so a completed attachment must name the final checkpoint on every line.
    let attached_case_transitions = read_ndjson(&attached_case_transition_path);
    assert_eq!(
        attached_case_transitions.len(),
        case_transitions.len(),
        "additive attachment changed the case-transition record count"
    );
    for (record_index, (attached_record, original_record)) in attached_case_transitions
        .iter()
        .zip(&case_transitions)
        .enumerate()
    {
        for stable_key in [
            "artifact",
            "name",
            "record",
            "schema_version",
            "source_ordinal",
        ] {
            assert_eq!(
                attached_record[stable_key], original_record[stable_key],
                "case-transition graph record {record_index} changed stable field `{stable_key}` during additive attachment"
            );
        }
        assert_eq!(
            attached_record["authorized_at"]["next_sequence"],
            first_next_sequence
        );
        assert_eq!(
            attached_record["authorized_at"]["journal_head"],
            first_journal_head
        );
    }

    let starter_artifact = attached_manifest["artifacts"]
        .as_array()
        .expect("attached manifest artifacts")
        .iter()
        .find(|artifact| {
            artifact["kind"] == "subject_starter_support"
                && artifact["name"] == "selected_activation_node_in_path"
        })
        .expect("explicit node starter artifact");
    assert_eq!(
        starter_artifact["path"],
        "starters/selected_activation_node_in_path.ndjson"
    );
    assert_eq!(starter_artifact["published_lines"], "3");
    assert_eq!(starter_artifact["scope"], "one_explicit_structural_subject");
    assert_eq!(
        starter_artifact["record_schema"],
        "futuruna.relational-subject-starters-v3"
    );
    assert_eq!(starter_artifact["record_schema_version"], 3);
    assert_eq!(
        starter_artifact["availability"]["status"],
        "exact_projection_available"
    );
    assert_eq!(starter_artifact["subject"]["kind"], "node");
    assert_eq!(starter_artifact["subject"]["facet"], "activation");
    assert_eq!(starter_artifact["subject"]["structural_node_id"], node_id);
    assert_eq!(
        starter_artifact["support_slice"]["kind"],
        "within_mechanism"
    );
    assert_eq!(
        starter_artifact["support_slice"]["structural_mechanism_id"],
        mechanism_id
    );
    assert_eq!(starter_artifact["contains_node_edge_projections"], true);
    assert_eq!(starter_artifact["contains_typed_values"], true);
    assert_eq!(
        starter_artifact["authorization"]["authorizing_view_name"],
        "selected_cases"
    );

    let starter_records = read_ndjson(
        &output_directory.join(
            starter_artifact["path"]
                .as_str()
                .expect("starter artifact path"),
        ),
    );
    assert_eq!(starter_records.len(), 3);
    assert!(starter_records
        .iter()
        .all(|record| record["schema_version"] == 20));
    assert!(starter_records
        .iter()
        .all(|record| record["artifact"] == starter_artifact["key"]));
    assert_eq!(
        starter_records
            .iter()
            .map(|record| record["record"]["kind"]
                .as_str()
                .expect("starter record kind"))
            .collect::<Vec<_>>(),
        vec![
            "subject_starters_header",
            "subject_starters_page",
            "subject_starters_closure",
        ]
    );
    let starter_header = &starter_records[0]["record"];
    assert!(starter_header["projection_plan_id"]
        .as_str()
        .is_some_and(|id| id.len() == 64));
    assert_eq!(
        starter_header["subject"], node_projection_descriptor["slice"]["subject"],
        "the explicit projection must retain the definition-side node identity"
    );
    assert_ne!(
        starter_header["support_slice"], node_projection_descriptor["slice"]["selection"],
        "the explicit route-conditioned slice must differ from the definition's total slice"
    );
    assert_eq!(
        starter_header["support_slice"],
        starter_artifact["support_slice"]
    );
    assert_eq!(starter_header["exact_case_count"], "2");
    assert_eq!(starter_header["exact_distinct_starter_count"], Value::Null);
    assert_eq!(
        starter_header["starter_support"]["materialization"],
        "pending"
    );
    assert_eq!(
        starter_header["starter_support"]["starter_set_status"],
        "exact_starter_set"
    );
    assert_eq!(
        starter_header["correlated_support_status"],
        "exact_correlated_support"
    );

    let starter_page = &starter_records[1]["record"];
    assert_eq!(
        starter_page["support_slice"],
        starter_artifact["support_slice"]
    );
    assert_eq!(starter_page["page_ordinal"], "0");
    assert_eq!(starter_page["start_after"], Value::Null);
    assert_eq!(starter_page["exhausted"], true);
    let starter_members = starter_page["members"]
        .as_array()
        .expect("starter page members");
    assert_eq!(starter_members.len(), 2);
    assert!(
        starter_members.windows(2).all(|window| {
            window[0]["source_key"]
                .as_str()
                .expect("prior starter source key")
                < window[1]["source_key"]
                    .as_str()
                    .expect("next starter source key")
        }),
        "starter members must use canonical SourceKey order"
    );
    for member in starter_members {
        assert_eq!(member["context"], serde_json::json!({ "kind": "unit" }));
        let case_id = member["case_id"].as_str().expect("starter member case ID");
        let &(before, after) = selected_values_by_case
            .get(case_id)
            .expect("starter member must be a selected case");
        assert_eq!(member["before"], before);
        assert_eq!(member["after"], after);
    }
    let last_member = starter_members.last().expect("last starter member");
    assert_eq!(
        starter_page["end_cursor"]["source_key"],
        last_member["source_key"]
    );
    assert_eq!(
        starter_page["end_cursor"]["successor_key"],
        last_member["successor_key"]
    );

    let starter_closure = &starter_records[2]["record"];
    assert_eq!(
        starter_closure["support_slice"],
        starter_artifact["support_slice"]
    );
    assert_eq!(starter_closure["exact_case_count"], "2");
    assert_eq!(starter_closure["exact_distinct_starter_count"], "2");
    assert_eq!(starter_closure["page_count"], "1");
    assert_eq!(
        starter_closure["starter_support"]["materialization"],
        "materialized"
    );
    assert_eq!(
        starter_closure["case_support"]["inner_root"],
        starter_header["case_support"]["inner_root"]
    );
    assert_eq!(
        starter_closure["starter_support"]["inner_root"],
        starter_header["starter_support"]["inner_root"]
    );
    assert_eq!(
        starter_closure["correlated_support_status"],
        "exact_correlated_support"
    );
    assert!(starter_records
        .iter()
        .all(|record| { record["record"]["audit_lineage"] == starter_header["audit_lineage"] }));

    let published_after_attachment = snapshot_files(&output_directory);
    for (path, before) in &published_before_attachment {
        if path == Path::new("manifest.json") || path == Path::new(".publication-cursor-v20.json") {
            continue;
        }
        assert_eq!(
            published_after_attachment.get(path),
            Some(before),
            "starter attachment rewrote prior artifact {}",
            path.display()
        );
    }
    let added_paths = published_after_attachment
        .keys()
        .filter(|path| !published_before_attachment.contains_key(*path))
        .cloned()
        .collect::<Vec<_>>();
    assert_eq!(
        added_paths,
        vec![
            PathBuf::from("graphs/case-transitions.ndjson"),
            PathBuf::from("manifest.json"),
            PathBuf::from("starters/selected_activation_node_in_path.ndjson"),
            PathBuf::from("starters/selected_activation_node_in_path.regions.ndjson"),
        ]
    );

    let resumed_output = run_explore(&projected_fixture, &run_state, &output_directory);
    assert_success(&resumed_output);
    let resumed = parse_stdout(&resumed_output);
    assert_complete(&resumed);
    assert_eq!(
        resumed_output.appended(&["run", "appended", "semantic_batches"]),
        0
    );
    assert_eq!(
        resumed_output.appended(&["run", "appended", "semantic_events"]),
        0
    );
    assert_eq!(
        resumed["run"]["checkpoint"]["next_sequence"],
        first_next_sequence
    );
    assert_eq!(
        resumed["run"]["checkpoint"]["journal_head"],
        first_journal_head
    );
    assert_eq!(resumed["query"]["identity"], first["query"]["identity"]);
    assert_eq!(resumed["answer"], attached["answer"]);
    assert_eq!(
        resumed_output.appended(&["publication", "lines_appended"]),
        0
    );
    assert_eq!(
        resumed_output.appended(&["publication", "source_ordinals_advanced"]),
        0
    );
    assert_eq!(resumed["publication"]["caught_up"], true);
    assert_reopened_snapshot(
        &snapshot_files(&output_directory),
        &published_after_attachment,
    );
}

#[test]
fn relational_explore_cli_attaches_and_resumes_explicit_node_support_observation() {
    let _host = EXPLORE_HOST
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let fixture = fixture();
    let temp = TestDirectory::new();
    let run_state = temp.path().join("explicit-observation-state");
    let output_directory = temp.path().join("explicit-observation-output");

    let baseline_output = run_explore(&fixture, &run_state, &output_directory);
    assert_success(&baseline_output);
    let baseline = parse_stdout(&baseline_output);
    assert_complete(&baseline);
    let baseline_manifest = read_json(&output_directory.join("manifest.json"));
    assert_eq!(baseline["schema_version"], 11);
    assert_eq!(baseline_manifest["schema_version"], 20);
    assert_eq!(baseline["counts"]["finds"].as_array().unwrap().len(), 2);
    let artifacts = baseline_manifest["artifacts"].as_array().unwrap();
    assert!(artifacts
        .iter()
        .all(|artifact| artifact["kind"] != "selected_case_transition_graph"));
    assert_eq!(
        artifacts
            .iter()
            .filter(|artifact| artifact["kind"] == "case_support_graph")
            .count(),
        2
    );
    for (name, selected, not_selected) in [("all_cases", "4", "0"), ("interesting", "2", "2")] {
        let find = named_find(&baseline["counts"], name);
        assert_exact_count(&find["selected"], selected);
        assert_exact_count(&find["not_selected"], not_selected);
        let answer = named_find(&baseline["answer"], name);
        assert_eq!(answer["frontier_closed"], true);
        assert_eq!(answer["question_id"], find["question_id"]);
        assert_exact_count(&answer["selected_cases"], selected);
        let support = artifacts
            .iter()
            .find(|artifact| {
                artifact["kind"] == "case_support_graph"
                    && artifact["question_id"] == find["question_id"]
            })
            .unwrap();
        assert_eq!(support["record_schema_version"], 5);
        assert_eq!(support["graph_projection"]["frontier"]["status"], "exact");
        assert_exact_count(
            &support["graph_projection"]["counts"]["selected_cases"],
            selected,
        );
    }

    let structural_support = read_ndjson(&artifact_path(
        &baseline_manifest,
        &output_directory,
        "mechanism_structural_support",
    ));
    let mechanism_id = structural_support
        .iter()
        .find(|row| row["record"]["kind"] == "structural_assignment")
        .and_then(|row| row["record"]["structural_mechanism_id"].as_str())
        .expect("smoke structural mechanism ID")
        .to_owned();
    let structural_definitions = read_ndjson(&artifact_path(
        &baseline_manifest,
        &output_directory,
        "mechanism_structural_definitions",
    ));
    let node_id = structural_definitions
        .iter()
        .find(|row| row["record"]["kind"] == "structural_node_definition")
        .and_then(|row| row["record"]["node_id"].as_str())
        .expect("smoke structural node ID")
        .to_owned();

    let fixture_source = std::fs::read_to_string(&fixture).expect("read Explore fixture");
    let next_query = fixture_source
        .find("\n? explore relational_stream_empty_smoke")
        .expect("second Explore fixture query");
    let closing_brace = fixture_source[..next_query]
        .rfind('}')
        .expect("first Explore fixture query closing brace");
    let demand_name = "selected_activation_node_support";
    let demanded_source = format!(
        "{}    observations {demand_name} from mechanisms paths for node activation \"{node_id}\" within mechanism \"{mechanism_id}\"\n{}",
        &fixture_source[..closing_brace],
        &fixture_source[closing_brace..],
    );
    let demanded_fixture = temp
        .path()
        .join("relational-explore-with-node-observation.runa");
    std::fs::write(&demanded_fixture, demanded_source)
        .expect("write explicit-observation Explore fixture");

    let attached_output = run_explore(&demanded_fixture, &run_state, &output_directory);
    assert_success(&attached_output);
    let attached = parse_stdout(&attached_output);
    assert_complete(&attached);
    assert!(
        attached_output.appended(&["run", "appended", "semantic_events"]) > 0,
        "late demand must durably register, backfill, and seal"
    );
    assert_eq!(attached["query"]["identity"], baseline["query"]["identity"]);
    assert_eq!(
        attached["analysis"]["analysis_closure_set_root"],
        baseline["analysis"]["analysis_closure_set_root"],
        "an explicit reader must not rename closed analysis evidence"
    );

    let baseline_paths = analysis_layer(&baseline, "mechanisms", "paths");
    let attached_paths = analysis_layer(&attached, "mechanisms", "paths");
    assert_eq!(
        attached_paths["support_closure_root"], baseline_paths["support_closure_root"],
        "an explicit reader must not rename automatic support closure"
    );
    assert_eq!(
        attached_paths["support_observations"]["automatic"],
        baseline_paths["support_observations"]["automatic"],
        "late explicit observation must leave automatic closure authority unchanged"
    );
    assert_eq!(
        attached_paths["support_observations"]["explicit"],
        serde_json::json!({
            "demand_registrations": "1",
            "points": "1",
            "node_edge_scheduler": {
                "registered_slices": "1",
                "ready_slices": "1",
                "pending_backfill_slices": "0",
                "dirty_slices": "0",
                "unsealed_slices": "0",
                "observed_slices": "1",
                "sealed_slices": "1",
            },
        })
    );

    let attached_manifest = read_json(&output_directory.join("manifest.json"));
    for identity_key in [
        "checked_program",
        "relation_id",
        "admission_id",
        "question_ids",
        "analysis_graph_digest",
        "journal_id",
    ] {
        assert_eq!(
            attached_manifest["identity"][identity_key],
            baseline_manifest["identity"][identity_key],
            "observation demand changed core identity `{identity_key}`"
        );
    }
    assert_ne!(
        attached_manifest["identity"]["support_observation_demand_set_id"],
        baseline_manifest["identity"]["support_observation_demand_set_id"]
    );

    let demand_artifact = attached_manifest["artifacts"]
        .as_array()
        .expect("attached manifest artifacts")
        .iter()
        .find(|artifact| {
            artifact["kind"] == "mechanism_support_observation_demands"
                && artifact["name"] == "paths_support_observation_demands"
        })
        .expect("paths support-observation demand artifact");
    assert_eq!(
        demand_artifact["path"],
        "mechanisms/paths.support-observation-demands.ndjson"
    );
    assert_eq!(
        demand_artifact["record_schema"],
        "futuruna.relational-mechanism-support-observation-demands-v1"
    );
    assert_eq!(demand_artifact["record_schema_version"], 1);
    assert_eq!(demand_artifact["published_lines"], "1");
    assert_eq!(demand_artifact["available_source_records"], "1");
    assert_eq!(
        demand_artifact["demand_counts"],
        serde_json::json!({
            "authored_declarations": "1",
            "unique_checked_demands": "1",
            "durable_registration_claims": "1",
            "registered_explicit_slices": "1",
            "already_registered_claims": "0",
            "automatic_whole_mechanism_overlaps": "0",
            "explicit_observed_slices": "1",
            "explicit_sealed_slices": "1",
        })
    );
    assert_eq!(
        demand_artifact["explicit_scheduler"]["registry"]["registered_slices"],
        "1"
    );
    assert_eq!(
        demand_artifact["explicit_scheduler"]["registry"]["ready_slices"],
        "1"
    );
    for scheduler_set in ["pending_backfill", "dirty", "unsealed"] {
        assert_eq!(
            demand_artifact["explicit_scheduler"][scheduler_set]["slices"], "0",
            "explicit scheduler set `{scheduler_set}` was not retired"
        );
    }

    let aliases = demand_artifact["aliases"]
        .as_array()
        .expect("support-observation aliases");
    assert_eq!(aliases.len(), 1);
    let alias = &aliases[0];
    assert_eq!(alias["name"], demand_name);
    assert_eq!(alias["status"], "sealed");
    assert_eq!(alias["slice"]["subject"]["kind"], "node");
    assert_eq!(alias["slice"]["subject"]["facet"], "activation");
    assert_eq!(alias["slice"]["subject"]["structural_node_id"], node_id);
    assert_eq!(alias["slice"]["selection"]["kind"], "within_mechanism");
    assert_eq!(
        alias["slice"]["selection"]["structural_mechanism_id"],
        mechanism_id
    );
    assert_eq!(alias["registration"]["ordinal"], "0");
    assert_eq!(alias["registration"]["disposition"], "registered_explicit");
    assert_eq!(alias["registration"]["phase"]["kind"], "sealed");
    assert_eq!(
        alias["shared_observation"]["lookup"]["value"],
        alias["slice_id"]
    );
    assert_eq!(
        alias["shared_observation"]["latest_status"]["kind"],
        "sealed"
    );

    let demand_records = read_ndjson(
        &output_directory.join(
            demand_artifact["path"]
                .as_str()
                .expect("support-observation demand artifact path"),
        ),
    );
    assert_eq!(demand_records.len(), 1);
    let demand_record = &demand_records[0];
    assert_eq!(demand_record["schema_version"], 20);
    assert_eq!(demand_record["source_ordinal"], "0");
    assert_eq!(
        demand_record["record"]["kind"],
        "mechanism_support_observation_demand_registration"
    );
    assert_eq!(demand_record["record"]["registration_ordinal"], "0");
    assert_eq!(demand_record["record"]["slice"], alias["slice"]);
    assert_eq!(
        demand_record["record"]["disposition"],
        "registered_explicit"
    );
    assert_eq!(
        demand_record["record"]["registration_phase"]["kind"],
        "sealed"
    );
    assert_eq!(
        demand_record["record"]["next_explicit_scheduler"]["registry"]["registered_slices"],
        "1"
    );

    let observation_artifact = attached_manifest["artifacts"]
        .as_array()
        .expect("attached manifest artifacts")
        .iter()
        .find(|artifact| artifact["kind"] == "mechanism_support_observations")
        .expect("shared support-observation artifact");
    assert_eq!(
        demand_artifact["shared_observations"]["artifact_key"],
        observation_artifact["key"]
    );
    let observations = read_ndjson(
        &output_directory.join(
            observation_artifact["path"]
                .as_str()
                .expect("shared support-observation artifact path"),
        ),
    );
    let explicit_points = observations
        .iter()
        .filter(|row| row["record"]["slice"]["slice_id"] == alias["slice_id"])
        .collect::<Vec<_>>();
    assert_eq!(explicit_points.len(), 1);
    let explicit_point = explicit_points[0];
    assert_eq!(explicit_point["schema_version"], 20);
    assert_eq!(explicit_point["record"]["status"]["kind"], "sealed");
    assert_eq!(explicit_point["record"]["target_frontier"], "closed");
    assert_exact_count(&explicit_point["record"]["case_support"]["count"], "2");
    assert_eq!(
        explicit_point["record"]["starter_support"]["starter_set_status"],
        "exact_starter_set"
    );
    assert_eq!(
        explicit_point["record"]["correlated_support_status"],
        "exact_correlated_support"
    );
    assert_eq!(
        alias["shared_observation"]["latest_point_id"],
        explicit_point["record"]["point_id"]
    );

    let attached_checkpoint = attached["run"]["checkpoint"].clone();
    let published_after_attachment = snapshot_files(&output_directory);
    let resumed_output = run_explore(&demanded_fixture, &run_state, &output_directory);
    assert_success(&resumed_output);
    let resumed = parse_stdout(&resumed_output);
    assert_complete(&resumed);
    assert_eq!(
        resumed_output.appended(&["run", "appended", "semantic_batches"]),
        0
    );
    assert_eq!(
        resumed_output.appended(&["run", "appended", "semantic_events"]),
        0
    );
    assert_eq!(resumed["run"]["checkpoint"], attached_checkpoint);
    assert_eq!(
        resumed_output.appended(&["publication", "lines_appended"]),
        0
    );
    assert_reopened_snapshot(
        &snapshot_files(&output_directory),
        &published_after_attachment,
    );
}
