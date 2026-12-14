use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn runa() -> &'static str {
    env!("CARGO_BIN_EXE_runa")
}

fn fixture_dir(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name)
}

fn run_meta(args: &[&str], target: &Path) -> Output {
    Command::new(runa())
        .arg("meta")
        .args(args)
        .arg(target)
        .output()
        .expect("run runa meta")
}

fn parse_json(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
        panic!(
            "invalid JSON: {error}\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    })
}

#[test]
fn directory_meta_json_sweeps_typed_sources_recursively() {
    let target = fixture_dir("meta-corpus");
    let output = run_meta(&["--json", "--type", "Shape", "--role", "source"], &target);
    assert!(
        output.status.success(),
        "stderr:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let document = parse_json(&output);
    assert_eq!(document["schema"], "futuruna.meta.collection.v1");
    assert_eq!(document["counts"]["files_scanned"], 2);
    assert_eq!(document["counts"]["files_returned"], 2);
    assert_eq!(document["counts"]["references"], 2);
    assert_eq!(document["counts"]["diagnostics"], 0);

    let files = document["files"].as_array().expect("files array");
    assert_eq!(files[0]["schema"], "futuruna.meta.v2");
    assert!(files[0]["file"]
        .as_str()
        .expect("first file")
        .ends_with("meta-corpus/alpha.runa"));
    // A role is a type: the source is written in the file's `MetaRole`
    // wrapper, and the shape is its attachment.
    let reference = &files[0]["references"][0];
    assert_eq!(reference["binding"], "Source(value = circle_source)");
    assert_eq!(reference["type"], "CorpusRole");
    let source = &reference["attachments"][0];
    assert_eq!(source["role"], "source");
    assert_eq!(source["binding"], "circle_source");
    assert_eq!(source["type"], "Shape");
    assert_eq!(source["data"]["kind"], "constructor");
    assert_eq!(source["data"]["name"], "Circle");
    assert_eq!(source["data"]["applied"], false);
    assert_eq!(source["definition_line"], 6);
    assert_eq!(files[0]["anchors"][0]["target"]["name"], "circle_rule");
    assert_eq!(files[0]["anchors"][0]["written"], "on_declaration");
    assert_eq!(files[0]["spans"][0]["symbols"][0]["name"], "circle_rule");
    assert!(files[1]["file"]
        .as_str()
        .expect("second file")
        .ends_with("meta-corpus/nested/beta.runa"));
    assert_eq!(
        files[1]["references"][0]["attachments"][0]["binding"],
        "square_source"
    );
}

#[test]
fn meta_type_filter_finds_values_nested_in_typed_aggregate() {
    let target = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("meta-aggregate.runa");
    let output = run_meta(&["--json", "--type", "Shape"], &target);
    assert!(
        output.status.success(),
        "stderr:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let document = parse_json(&output);
    assert_eq!(document["counts"]["references"], 1);
    assert_eq!(document["counts"]["typed_values"], 2);
    let reference = &document["references"][0];
    assert_eq!(reference["binding"], "geometry_metadata");
    assert_eq!(reference["type"], "Metadata");
    let shape_values = reference["typed_values"]
        .as_array()
        .expect("typed values")
        .iter()
        .filter(|value| value["type"] == "Shape")
        .collect::<Vec<_>>();
    assert_eq!(shape_values.len(), 2);
    assert_eq!(shape_values[0]["path"], "$.shapes[0]");
    assert_eq!(shape_values[0]["data"]["name"], "Circle");
    assert_eq!(shape_values[1]["path"], "$.shapes[1]");
    assert_eq!(shape_values[1]["data"]["name"], "Triangle");
}

#[test]
fn meta_json_preserves_typed_program_references() {
    let target = fixture_dir("meta-refof.runa");
    let output = run_meta(&["--json", "--type", "ProgramReference"], &target);
    assert!(
        output.status.success(),
        "stderr:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let document = parse_json(&output);
    assert_eq!(document["counts"]["diagnostics"], 0);
    assert_eq!(document["counts"]["references"], 1);
    let reference = &document["references"][0];
    let program_reference = reference["typed_values"]
        .as_array()
        .expect("typed values")
        .iter()
        .find(|value| value["type"] == "ProgramReference")
        .expect("nested ProgramReference");
    assert_eq!(program_reference["path"], "$.target");
    assert_eq!(program_reference["data"]["name"], "ProgramSymbolReference");
    assert_eq!(program_reference["data"]["arguments"][0]["field"], "name");
    assert_eq!(
        program_reference["data"]["arguments"][0]["value"]["value"],
        "tax_due"
    );
}

#[test]
fn meta_role_filter_finds_typed_attachments_nested_in_an_aggregate() {
    let target = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("meta-role-aggregate.runa");
    let output = run_meta(&["--json", "--role", "dependency_source"], &target);
    assert!(
        output.status.success(),
        "stderr:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let document = parse_json(&output);
    assert_eq!(document["counts"]["references"], 1);
    assert_eq!(document["counts"]["attachments"], 1);
    assert_eq!(
        document["references"][0]["meta_role_types"][0],
        "SourceMetaRole"
    );
    let attachments = document["references"][0]["attachments"]
        .as_array()
        .expect("attachments");
    let dependency = attachments
        .iter()
        .find(|attachment| attachment["role"] == "dependency_source")
        .expect("dependency source attachment");
    assert_eq!(dependency["path"], "$.attachments[1]");
    assert_eq!(dependency["value_path"], "$.attachments[1].value");
    assert_eq!(dependency["binding"], "dependency_source");
    assert_eq!(dependency["type"], "SourceInfo");
}

#[test]
fn aggregate_meta_resolves_values_through_nested_plain_imports() {
    let target = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("meta-imports")
        .join("aggregate.runa");
    let output = run_meta(&["--json", "--role", "source"], &target);
    assert!(
        output.status.success(),
        "stderr:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let document = parse_json(&output);
    assert_eq!(document["counts"]["diagnostics"], 0);
    assert_eq!(document["counts"]["attachments"], 1);
    let attachment = &document["references"][0]["attachments"][0];
    assert_eq!(attachment["role"], "source");
    assert_eq!(attachment["binding"], "registry_source");
    assert_eq!(attachment["type"], "SourceInfo");
    assert_eq!(
        attachment["data"]["arguments"][1]["value"]["value"],
        "nested"
    );
}

#[test]
fn canonical_meta_accepts_marker_implementation_from_an_import() {
    let target = fixture_dir("meta-imported-marker").join("model.runa");
    let output = run_meta(&["--json"], &target);
    assert!(
        output.status.success(),
        "stderr:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let document = parse_json(&output);
    assert_eq!(document["counts"]["diagnostics"], 0);
    assert_eq!(document["counts"]["references"], 1);
    assert_eq!(document["references"][0]["type"], "ImportedSourceMeta");
    assert_eq!(
        document["references"][0]["typed_values"][1]["type"],
        "SourceInfo"
    );
}

#[test]
fn directory_meta_json_sweeps_warning_roles() {
    let output = run_meta(
        &["--json", "--role", "warning"],
        &fixture_dir("meta-corpus"),
    );
    assert!(output.status.success());

    let document = parse_json(&output);
    assert_eq!(document["counts"]["files_scanned"], 2);
    assert_eq!(document["counts"]["files_returned"], 1);
    assert_eq!(document["counts"]["references"], 1);
    assert_eq!(document["counts"]["attachments"], 1);
    assert_eq!(document["counts"]["anchors"], 1);
    let reference = &document["files"][0]["references"][0];
    assert_eq!(reference["binding"], "Warning(value = shape_warning)");
    assert_eq!(reference["type"], "CorpusRole");
    let warning = &reference["attachments"][0];
    assert_eq!(warning["role"], "warning");
    assert_eq!(warning["type"], "ShapeWarning");
    assert_eq!(warning["binding"], "shape_warning");
    let data = &warning["data"];
    assert_eq!(data["kind"], "constructor");
    assert_eq!(data["name"], "ShapeWarning");
    assert_eq!(data["arguments"][0]["field"], "message");
    assert_eq!(data["arguments"][0]["value"]["kind"], "string");
    assert_eq!(data["arguments"][0]["value"]["value"], "Review this shape");
    // The anchor holds the declaration's warning, not its source.
    let anchor_references = document["files"][0]["anchors"][0]["references"]
        .as_array()
        .expect("anchor references");
    assert_eq!(anchor_references.len(), 1);
    assert_eq!(
        anchor_references[0]["binding"],
        "Warning(value = shape_warning)"
    );
}

#[test]
fn directory_meta_human_output_reports_a_collection_summary() {
    let output = run_meta(&["--role", "warning"], &fixture_dir("meta-corpus"));
    assert!(output.status.success());

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("meta collection:"));
    assert!(stdout.contains(
        "reference square_rule role meta binding Warning(value = shape_warning) type CorpusRole"
    ));
    assert!(stdout.contains(
        "attachment $ role warning value ShapeWarning(message = \"Review this shape\") type ShapeWarning definition 8"
    ));
    assert!(stdout.contains(
        "summary files scanned 2 returned 1 references 1 anchors 1 spans 1 diagnostics 0"
    ));
}

#[test]
fn imported_meta_bindings_retain_types_values_and_definition_locations() {
    let target = fixture_dir("meta-imports").join("model.entry.runa");
    let output = run_meta(&["--json"], &target);
    assert!(
        output.status.success(),
        "stderr:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let document = parse_json(&output);
    assert_eq!(document["counts"]["diagnostics"], 0);
    let references = document["references"].as_array().expect("references");
    assert_eq!(references.len(), 2);

    // Each imported binding is written in the `Source` wrapper; its
    // attachment keeps the binding's type, value and definition.
    let attachment = |binding: &str| {
        references
            .iter()
            .find(|reference| reference["binding"] == format!("Source(value = {binding})"))
            .unwrap_or_else(|| panic!("reference for {binding}"))["attachments"][0]
            .clone()
    };
    let direct = attachment("registry_source");
    assert_eq!(direct["role"], "source");
    assert_eq!(direct["binding"], "registry_source");
    assert_eq!(direct["type"], "SourceInfo");
    assert_eq!(direct["data"]["name"], "SourceInfo");
    assert!(direct["definition_file"]
        .as_str()
        .expect("direct definition file")
        .ends_with("meta-imports/registry.runa"));
    assert_eq!(direct["definition_line"], 3);

    let nested = attachment("imported_source");
    assert_eq!(nested["role"], "source");
    assert_eq!(nested["binding"], "imported_source");
    assert_eq!(nested["type"], "SourceInfo");
    assert_eq!(nested["data"]["arguments"][0]["field"], "url");
    assert_eq!(
        nested["data"]["arguments"][0]["value"]["value"],
        "https://example.invalid/imported"
    );
    assert!(nested["definition_file"]
        .as_str()
        .expect("nested definition file")
        .ends_with("meta-imports/nested/source.runa"));
    assert_eq!(nested["definition_line"], 3);
}

#[test]
fn directory_meta_json_qualifies_diagnostics_with_their_file() {
    let output = run_meta(&["--json"], &fixture_dir("meta-corpus-invalid"));
    assert!(!output.status.success());

    let document = parse_json(&output);
    assert_eq!(document["schema"], "futuruna.meta.collection.v1");
    assert_eq!(document["counts"]["diagnostics"], 1);
    assert!(document["diagnostics"][0]["file"]
        .as_str()
        .expect("diagnostic file")
        .ends_with("meta-corpus-invalid/unresolved.runa"));
    assert!(document["diagnostics"][0]["message"]
        .as_str()
        .expect("diagnostic message")
        .contains("unresolved binding `missing_warning`"));
}

/// The JSON offsets `start..end` of `text`, in UTF-16 code units, as a
/// JavaScript consumer slices them.
fn utf16_slice(text: &str, offsets: &Value) -> String {
    let units: Vec<u16> = text.encode_utf16().collect();
    let start = offsets["start"].as_u64().expect("start") as usize;
    let end = offsets["end"].as_u64().expect("end") as usize;
    String::from_utf16(&units[start..end]).expect("a slice at character boundaries")
}

/// Every passage's `text` is its slice of the section text.
fn assert_passages_slice(text: &str, passages: &Value) {
    for passage in passages.as_array().expect("passages") {
        assert_eq!(utf16_slice(text, passage), passage["text"], "{passage}");
        assert_passages_slice(text, &passage["passages"]);
    }
}

#[test]
fn meta_json_reports_passages_and_the_words_citations_mark() {
    let target = fixture_dir("meta-cite-words").join("valgret.runa");
    let output = run_meta(&["--json"], &target);
    assert!(
        output.status.success(),
        "stderr:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let document = parse_json(&output);
    assert_eq!(document["schema"], "futuruna.meta.v2");
    assert_eq!(document["offset_unit"], "utf16");

    let anchor = &document["anchors"][0];
    let text = anchor["text"].as_str().expect("section text");
    assert!(text.starts_with("[sources/grundloven.txt]\n\n§ 29. Valgret"));
    let paragraph = &anchor["passages"][0];
    assert_eq!(paragraph["label"], "§ 29");
    assert_eq!(paragraph["document"], "grundloven");
    let labels = |passages: &Value| -> Vec<String> {
        passages
            .as_array()
            .expect("passages")
            .iter()
            .map(|passage| passage["label"].as_str().expect("label").to_string())
            .collect()
    };
    assert_eq!(
        labels(&paragraph["passages"]),
        ["§ 29, stk. 1", "§ 29, stk. 2"]
    );
    assert_eq!(
        labels(&paragraph["passages"][1]["passages"]),
        [
            "§ 29, stk. 2, 1. pkt.",
            "§ 29, stk. 2, 2. pkt.",
            "§ 29, stk. 2, 3. pkt."
        ]
    );
    // `§`, `æ`, `ø` and `å` stand before most passages: UTF-8 byte offsets
    // would cut these slices in the wrong place.
    assert_passages_slice(text, &anchor["passages"]);

    let citations = document["citations"].as_array().expect("citations");
    assert_eq!(document["counts"]["citations"], 5);
    let kinds: Vec<&str> = citations
        .iter()
        .map(|citation| citation["item"]["kind"].as_str().expect("kind"))
        .collect();
    assert_eq!(kinds, ["type", "binding", "function", "rule", "exception"]);
    for citation in citations {
        assert_eq!(citation["section"], "grundlov_par29");
    }

    // A term marks every occurrence of its words.
    let term = &citations[0];
    assert_eq!(term["item"]["name"], "Valgretsalder");
    assert_eq!(term["line"], 25);
    let reference = &term["references"][0];
    assert_eq!(reference["words"], "valgretsalder");
    assert_eq!(reference["occurrence"], "all");
    assert_eq!(reference["passage"], "§ 29");
    let marks = reference["marks"].as_array().expect("marks");
    assert_eq!(marks.len(), 3);
    for mark in marks {
        assert_eq!(utf16_slice(text, mark), "valgretsalder");
    }

    // A function names one occurrence; its passage is the sentence.
    let function = &citations[2]["references"][0];
    assert_eq!(citations[2]["item"]["name"], "valgretsalder_år");
    assert_eq!(function["occurrence"], 2);
    assert_eq!(function["passage"], "§ 29, stk. 2, 2. pkt.");
    assert_eq!(function["marks"][0], marks[1]);

    // A passage marks the passage; its offsets skip the `§ 29.` marker.
    let rule = &citations[3];
    assert_eq!(rule["item"]["name"], "valgret");
    assert!(rule["item"].get("label").is_none());
    assert_eq!(rule["references"][0]["passage"], "§ 29, stk. 1, 1. pkt.");
    assert!(rule["references"][0].get("words").is_none());
    assert!(utf16_slice(text, &rule["references"][0]["marks"][0])
        .starts_with("Valgret til folketinget"));

    // The exception is told apart from the rule's default clause.
    let exception = &citations[4];
    assert_eq!(exception["item"]["kind"], "exception");
    assert_eq!(exception["item"]["name"], "valgret");
    assert_eq!(exception["item"]["label"], "umyndig");
    assert_eq!(
        utf16_slice(text, &exception["references"][0]["marks"][0]),
        "medmindre\nvedkommende er umyndiggjort"
    );
}

#[test]
fn a_bare_file_name_resolves_imported_metadata_from_the_current_directory() {
    let output = Command::new(runa())
        .args(["meta", "--json", "aggregate.runa"])
        .current_dir(fixture_dir("meta-imports"))
        .output()
        .expect("run runa meta");
    assert!(
        output.status.success(),
        "stderr:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let document = parse_json(&output);
    assert_eq!(document["counts"]["diagnostics"], 0);
    assert_eq!(document["counts"]["attachments"], 1);
}

#[test]
fn an_exception_clause_is_named_by_its_rule_in_english_and_danish() {
    for (file, rule, label) in [
        ("english.runa", "valgret", "umyndig"),
        ("danish.runa", "opfylder_par29_stk1", "umyndiggjort"),
    ] {
        let target = fixture_dir("meta-exception-names").join(file);
        let output = run_meta(&["--json"], &target);
        assert!(
            output.status.success(),
            "{file} stderr:\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let document = parse_json(&output);
        // The `@ meta` on the exception: an anchor and a code span of the rule,
        // not of the `exception`/`undtagelse` keyword.
        let anchor = document["anchors"]
            .as_array()
            .expect("anchors")
            .iter()
            .find(|anchor| anchor["kind"] != "section")
            .expect("the exception's anchor");
        assert_eq!(anchor["target"]["kind"], "rule", "{file}");
        assert_eq!(anchor["target"]["name"], rule, "{file}");
        assert_eq!(anchor["label"], rule, "{file}");
        assert!(
            document["spans"]
                .as_array()
                .expect("spans")
                .iter()
                .any(|span| span["label"] == rule),
            "{file}: {}",
            document["spans"]
        );
        // The `@ cite` on it: the rule's name and the exception's label.
        let item = &document["citations"][0]["item"];
        assert_eq!(item["kind"], "exception", "{file}");
        assert_eq!(item["name"], rule, "{file}");
        assert_eq!(item["label"], label, "{file}");
    }
}
