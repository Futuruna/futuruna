use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn corpus() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("graph-corpus")
}

fn run_graph(args: &[&str]) -> Output {
    let output = Command::new(env!("CARGO_BIN_EXE_runa"))
        .arg("graph")
        .args(args)
        .arg(corpus())
        .output()
        .expect("run runa graph");
    assert!(
        output.status.success(),
        "stderr:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

fn graph_json(args: &[&str]) -> Value {
    let output = run_graph(&[&["--json"], args].concat());
    serde_json::from_slice(&output.stdout).expect("graph JSON")
}

/// `caller -> callee` by name.
fn calls(graph: &Value) -> Vec<String> {
    let name = |index: &Value| graph["nodes"][index.as_u64().unwrap() as usize]["name"].clone();
    let mut calls: Vec<String> = graph["edges"]
        .as_array()
        .unwrap()
        .iter()
        .map(|edge| {
            format!(
                "{} -> {}",
                name(&edge[0]).as_str().unwrap(),
                name(&edge[1]).as_str().unwrap()
            )
        })
        .collect();
    calls.sort();
    calls
}

#[test]
fn graph_resolves_calls_across_files_and_scopes() {
    let graph = graph_json(&[]);
    assert_eq!(graph["schema"], "futuruna.graph.v1");
    // A scope's members and parameters are local to it: `due`, `net` and
    // `income` are no calls, and the scope is one node. The value `top_rate`
    // is a node because `tax_due` reads it; `rates_note` is read by nothing.
    assert_eq!(
        calls(&graph),
        [
            "ReliefCase -> is_pensioner",
            "TaxCase -> tax_due",
            "bonus -> tax_due",
            "bracket -> relief_cap",
            "net_income -> TaxCase",
            "relief -> is_pensioner",
            "relief -> relief_cap",
            "relief -> relief_floor",
            "tax_due -> base_rate",
            "tax_due -> rounded",
            "tax_due -> top_rate",
        ]
    );
    assert!(graph["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .all(|node| node["name"] != "rates_note"));
    // tax_rates.runa joins `tax`: names split at `-`, `.` and `_`.
    assert_eq!(
        graph["groups"],
        serde_json::json!(["money", "nested", "relief", "tax"])
    );
    assert_eq!(graph["model_group"], Value::Null);
    let tax_due = graph["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|node| node["name"] == "tax_due")
        .expect("tax_due node");
    assert_eq!(tax_due["kind"], "rule");
    assert_eq!(tax_due["line"], 5);
    assert_eq!(tax_due["section"], "tax_rules");
    assert_eq!(
        graph["files"][tax_due["file"].as_u64().unwrap() as usize]["path"],
        "tax.runa"
    );
    // `base_rate` is declared in money.runa and nested/extra.runa: one node.
    assert_eq!(graph["shared_names"], serde_json::json!(["base_rate"]));
    assert_eq!(graph["counts"]["functions"], 1);
    assert_eq!(graph["counts"]["scopes"], 2);
    assert_eq!(graph["counts"]["values"], 1);
    let top_rate = graph["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|node| node["name"] == "top_rate")
        .expect("top_rate node");
    assert_eq!(top_rate["kind"], "value");
    assert_eq!(top_rate["line"], 1);
}

#[test]
fn graph_follows_conditions_and_exceptions_but_not_labels_or_parameters() {
    let graph = graph_json(&["--only", "relief"]);
    // `relief` has an unguarded clause, a clause under a condition and an
    // exception: one node, linked to what each condition reads. The
    // exception's label `pension_bonus` names a rule but reads nothing; the
    // parameter `relief_cap` of `shadowed` hides the rule of that name; an
    // exception inside a scope links the scope.
    assert_eq!(
        calls(&graph),
        [
            "ReliefCase -> is_pensioner",
            "bracket -> relief_cap",
            "relief -> is_pensioner",
            "relief -> relief_cap",
            "relief -> relief_floor",
        ]
    );
    let relief = graph["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|node| node["name"] == "relief")
        .expect("relief node");
    assert_eq!(relief["line"], 6);
}

#[test]
fn graph_records_each_declarations_lines_source_and_entries() {
    let graph = graph_json(&[]);
    let node = |name: &str| {
        graph["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|node| node["name"] == name)
            .unwrap_or_else(|| panic!("{name} node"))
            .clone()
    };
    // Three clauses on lines 6-8 are one range; a scope runs to its closing
    // brace; the `}` closing the `@ section` around `tax_due` is not part of
    // it.
    assert_eq!(node("relief")["ranges"], serde_json::json!([[6, 8]]));
    assert_eq!(node("ReliefCase")["ranges"], serde_json::json!([[12, 15]]));
    assert_eq!(node("tax_due")["ranges"], serde_json::json!([[5, 5]]));
    assert_eq!(node("TaxCase")["ranges"], serde_json::json!([[8, 11]]));
    assert_eq!(node("net_income")["entry"], true);
    assert_eq!(node("tax_due")["entry"], false);
    // The code view reads the lines from the file's source.
    let tax_due = node("tax_due");
    let source = graph["files"][tax_due["file"].as_u64().unwrap() as usize]["source"]
        .as_str()
        .unwrap();
    assert!(source
        .lines()
        .nth(4)
        .unwrap()
        .starts_with("| tax_due(income: Int)"));
}

#[test]
fn graph_groups_files_by_pattern_and_gathers_model_code() {
    let graph = graph_json(&["--group", "money*=finance", "--model", "nested/*"]);
    assert_eq!(
        graph["groups"],
        serde_json::json!(["finance", "model", "relief", "tax"])
    );
    assert_eq!(graph["model_group"], 1);
    let group_of = |path: &str| {
        let file = graph["files"]
            .as_array()
            .unwrap()
            .iter()
            .find(|file| file["path"] == path)
            .expect("file");
        graph["groups"][file["group"].as_u64().unwrap() as usize].clone()
    };
    assert_eq!(group_of("money.runa"), "finance");
    assert_eq!(group_of("nested/extra.runa"), "model");
    assert_eq!(group_of("tax_rates.runa"), "tax");
}

#[test]
fn graph_pagerank_ranks_the_most_called_upon_first() {
    let graph = graph_json(&[]);
    let nodes = graph["nodes"].as_array().unwrap();
    let rank = |name: &str| {
        nodes.iter().find(|node| node["name"] == name).unwrap()["pagerank"]
            .as_f64()
            .unwrap()
    };
    let total: f64 = nodes
        .iter()
        .map(|node| node["pagerank"].as_f64().unwrap())
        .sum();
    assert!((total - 1.0).abs() < 1e-9, "ranks sum to {total}");
    // `tax_due` is called from two places; what it calls shares its rank;
    // entry points nothing calls rank last.
    assert!(rank("tax_due") > rank("rounded"));
    assert_eq!(rank("rounded"), rank("base_rate"));
    assert_eq!(rank("rounded"), rank("top_rate"));
    assert!(rank("base_rate") > rank("TaxCase"));
    assert!(rank("TaxCase") > rank("net_income"));
    assert_eq!(rank("net_income"), rank("bonus"));
}

#[test]
fn graph_leaves_out_test_files_unless_asked_and_filters_paths() {
    assert!(!calls(&graph_json(&[])).contains(&"check_net -> net_income".to_string()));
    assert!(calls(&graph_json(&["--all"])).contains(&"check_net -> net_income".to_string()));

    let only = graph_json(&["--only", "tax"]);
    assert_eq!(only["counts"]["files"], 2);
    // Calls into files left out (`tax_due -> rounded`, `tax_due -> base_rate`)
    // are dropped, not dangling.
    assert_eq!(
        calls(&only),
        [
            "TaxCase -> tax_due",
            "net_income -> TaxCase",
            "tax_due -> top_rate"
        ]
    );
}

#[test]
fn graph_html_embeds_the_graph_json() {
    let output = run_graph(&[]);
    let html = String::from_utf8(output.stdout).expect("UTF-8 HTML");
    let start = html.find("id=\"graph-data\">").expect("data element") + "id=\"graph-data\">".len();
    let end = start + html[start..].find("</script>").expect("data end");
    let embedded: Value = serde_json::from_str(&html[start..end]).expect("embedded JSON");
    assert_eq!(embedded, graph_json(&[]));
    assert!(
        !html.contains("http://") && !html.contains("https://"),
        "the page loads nothing"
    );
}
