//! `runa graph`: the rules, functions, rule scopes and values of a source
//! tree and the calls between them, as JSON or as one self-contained HTML
//! page that draws them as a hierarchical edge bundle (group, file,
//! declaration) above a PageRank listing.
//!
//! A call is a name a declaration reads from outside itself
//! ([`crate::references::statement_references`]) that some declaration of
//! the tree declares. Names are resolved by name alone, as the flat imports
//! of a program merge them: a name declared in several files is one node,
//! placed in the first file, and reported in `shared_names`. A value
//! (`= name = ...`) is a node only when a rule, function or scope reads it,
//! directly or through other values, so the sources and metadata a model
//! keeps for its annotations stay out.

use super::*;
use std::path::PathBuf;

const HTML_TEMPLATE: &str = include_str!("graph.html");
const DATA_MARKER: &str = "/*FUTURUNA_GRAPH_DATA*/";

/// The group of the files that are the model's own plumbing (money and
/// date helpers, metadata) rather than law; the page can hide it.
pub const MODEL_GROUP: &str = "model";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphNodeKind {
    /// `| name(...) -> ...`: every clause of the rule family.
    Rule,
    /// `> name(...) -> ...`.
    Function,
    /// `# Name(...) { ... }`: a rule scope or a type with methods; its
    /// members' calls are its calls.
    Scope,
    /// `= name = ...`, read by a rule, function or scope.
    Value,
}

impl GraphNodeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Rule => "rule",
            Self::Function => "function",
            Self::Scope => "scope",
            Self::Value => "value",
        }
    }
}

/// How [`program_graph`] sorts files into groups. Patterns match a file's
/// path relative to the root, with `/` between directories; `*` matches
/// any run of characters, `/` included.
#[derive(Debug, Clone, Default)]
pub struct GraphGrouping {
    /// Files matching one of these form the group [`MODEL_GROUP`].
    pub model: Vec<String>,
    /// `(pattern, group)`: a file matching the pattern joins the group. The
    /// first match wins, after `model`. Other files are grouped by their
    /// first directory, or for a file directly under the root by its name up
    /// to the first `-`, `.` or `_`.
    pub groups: Vec<(String, String)>,
}

impl GraphGrouping {
    fn group(&self, relative: &str) -> String {
        if self
            .model
            .iter()
            .any(|pattern| glob_matches(pattern, relative))
        {
            return MODEL_GROUP.to_string();
        }
        if let Some((_, group)) = self
            .groups
            .iter()
            .find(|(pattern, _)| glob_matches(pattern, relative))
        {
            return group.clone();
        }
        match relative.split_once('/') {
            Some((directory, _)) => directory.to_string(),
            None => match relative.find(['-', '.', '_']) {
                Some(0) | None => relative.to_string(),
                Some(end) => relative[..end].to_string(),
            },
        }
    }
}

/// `*` matches any run of characters; everything else matches itself.
fn glob_matches(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = text.chars().collect();
    let (mut p, mut t) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while t < text.len() {
        if p < pattern.len() && pattern[p] == '*' {
            star = Some((p, t));
            p += 1;
        } else if p < pattern.len() && pattern[p] == text[t] {
            p += 1;
            t += 1;
        } else if let Some((star_p, star_t)) = star {
            p = star_p + 1;
            t = star_t + 1;
            star = Some((star_p, star_t + 1));
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|&character| character == '*')
}

#[derive(Debug, Clone)]
pub struct GraphFile {
    /// The path relative to the graph's root, with `/` between directories.
    pub path: String,
    /// Index into [`ProgramGraph::groups`].
    pub group: usize,
    /// The file's text, for the page's code view.
    pub source: String,
}

#[derive(Debug, Clone)]
pub struct GraphNode {
    pub name: String,
    pub kind: GraphNodeKind,
    /// Index into [`ProgramGraph::files`].
    pub file: usize,
    /// The first line declaring the name in its file.
    pub line: Option<usize>,
    /// The first and last line of each of its declarations in its file (each
    /// clause of a rule), adjacent ones merged.
    pub ranges: Vec<(usize, usize)>,
    /// The `@ section` around `line`.
    pub section: Option<String>,
    /// Whether it is a calculation entry (`@ entry`).
    pub entry: bool,
    /// The node's share of the call graph's PageRank; all shares sum to 1.
    pub pagerank: f64,
}

#[derive(Debug, Clone, Default)]
pub struct ProgramGraph {
    pub root: String,
    /// See [`GraphGrouping`].
    pub groups: Vec<String>,
    /// Index into `groups` of [`MODEL_GROUP`], when a file is in it.
    pub model_group: Option<usize>,
    /// Ordered by group, then path.
    pub files: Vec<GraphFile>,
    /// Ordered by file, then source order.
    pub nodes: Vec<GraphNode>,
    /// `(caller, callee)` indices into `nodes`, sorted; no self-calls.
    pub edges: Vec<(usize, usize)>,
    /// Names declared in more than one file.
    pub shared_names: Vec<String>,
    /// Files that could not be read or parsed, and why.
    pub diagnostics: Vec<String>,
}

/// The graph of `files`, each under `root`.
pub fn program_graph(root: &Path, files: &[PathBuf], grouping: &GraphGrouping) -> ProgramGraph {
    let mut ordered: Vec<(String, String, &PathBuf)> = files
        .iter()
        .map(|path| {
            let relative = path
                .strip_prefix(root)
                .unwrap_or(path)
                .components()
                .map(|component| component.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");
            (grouping.group(&relative), relative, path)
        })
        .collect();
    ordered.sort();

    let mut graph = ProgramGraph {
        root: root.to_string_lossy().into_owned(),
        ..ProgramGraph::default()
    };
    let mut group_index: BTreeMap<String, usize> = BTreeMap::new();
    // Every declaration, values included; values nothing reads are dropped
    // below.
    let mut candidates: Vec<GraphNode> = Vec::new();
    let mut candidate_index: BTreeMap<String, usize> = BTreeMap::new();
    let mut references: Vec<BTreeSet<String>> = Vec::new();
    let mut shared = BTreeSet::new();

    for (group, relative, path) in ordered {
        let module = match parse_source_module_file_cached(path) {
            Ok(module) => module,
            Err(message) => {
                graph.diagnostics.push(format!("{relative}: {message}"));
                continue;
            }
        };
        let group = *group_index.entry(group.clone()).or_insert_with(|| {
            graph.groups.push(group);
            graph.groups.len() - 1
        });
        let file = graph.files.len();
        let source = module.source();
        graph.files.push(GraphFile {
            path: relative,
            group,
            source: source.to_string(),
        });

        let annotations = crate::annotations::read(source);
        let mut lines: BTreeMap<String, usize> = BTreeMap::new();
        for (name, declaration) in crate::annotations::file_declarations(source, &annotations) {
            if declaration.kind != "section" {
                lines.entry(name).or_insert(declaration.line);
            }
        }
        let line_index = LineIndex::new(source);
        let source_lines: Vec<&str> = source.lines().collect();
        // The statements as the file writes them: what the code view shows.
        let statements = module.authored_statements();
        let entries: BTreeSet<&str> = crate::query::calculation_entries(statements)
            .into_iter()
            .collect();
        let qualified_modules: BTreeSet<String> = statements
            .iter()
            .filter_map(|statement| match statement {
                Stmt::QualifiedImport(name, _) => Some(name.clone()),
                _ => None,
            })
            .collect();

        for statement in statements {
            let Some((name, kind)) = declaration(statement) else {
                continue;
            };
            let mut reads = crate::references::statement_references(statement, &qualified_modules);
            if kind == GraphNodeKind::Scope {
                for local in scope_locals(statement) {
                    reads.remove(&local);
                }
            }
            let range = statement_lines(
                statement,
                lines.get(name).copied(),
                &line_index,
                &source_lines,
            );
            if let Some(&index) = candidate_index.get(name) {
                let node = &mut candidates[index];
                if node.file == file {
                    node.ranges.extend(range);
                    node.entry |= entries.contains(name);
                } else {
                    shared.insert(name.to_string());
                }
                references[index].extend(reads);
                continue;
            }
            // `file_declarations` sees `|`, `>` and `#` lines; a value starts
            // where its expression does.
            let line = lines.get(name).copied().or(range.map(|(first, _)| first));
            let section = line
                .and_then(|line| annotations.section_at(line))
                .map(|section| section.name.clone());
            candidate_index.insert(name.to_string(), candidates.len());
            candidates.push(GraphNode {
                name: name.to_string(),
                kind,
                file,
                line,
                ranges: range.into_iter().collect(),
                section,
                entry: entries.contains(name),
                pagerank: 0.0,
            });
            references.push(reads);
        }
    }
    for node in &mut candidates {
        node.ranges = merge_ranges(std::mem::take(&mut node.ranges));
    }

    // Keep the rules, functions and scopes, and the values they read.
    let mut kept: Vec<bool> = candidates
        .iter()
        .map(|node| node.kind != GraphNodeKind::Value)
        .collect();
    let mut pending: Vec<usize> = (0..candidates.len()).filter(|&i| kept[i]).collect();
    while let Some(reader) = pending.pop() {
        for read in &references[reader] {
            if let Some(&read) = candidate_index.get(read) {
                if !kept[read] {
                    kept[read] = true;
                    pending.push(read);
                }
            }
        }
    }
    let mut node_index = vec![usize::MAX; candidates.len()];
    for (candidate, node) in candidates.into_iter().enumerate() {
        if kept[candidate] {
            node_index[candidate] = graph.nodes.len();
            graph.nodes.push(node);
        }
    }
    let mut edges = BTreeSet::new();
    for (caller, reads) in references.iter().enumerate() {
        if !kept[caller] {
            continue;
        }
        for read in reads {
            if let Some(&callee) = candidate_index.get(read) {
                if callee != caller {
                    edges.insert((node_index[caller], node_index[callee]));
                }
            }
        }
    }
    graph.edges = edges.into_iter().collect();
    let ranks = pagerank(graph.nodes.len(), &graph.edges);
    for (node, rank) in graph.nodes.iter_mut().zip(ranks) {
        node.pagerank = rank;
    }
    shared.retain(|name: &String| kept[candidate_index[name]]);
    graph.shared_names = shared.into_iter().collect();
    graph.model_group = graph.groups.iter().position(|group| group == MODEL_GROUP);
    graph
}

/// The line of a character offset in one source text.
struct LineIndex {
    /// The character offset of every newline.
    newlines: Vec<usize>,
}

impl LineIndex {
    fn new(source: &str) -> Self {
        Self {
            newlines: source
                .chars()
                .enumerate()
                .filter(|(_, character)| *character == '\n')
                .map(|(offset, _)| offset)
                .collect(),
        }
    }

    /// The 1-based line of `offset`.
    fn line(&self, offset: usize) -> usize {
        self.newlines.partition_point(|&newline| newline < offset) + 1
    }
}

/// The first and last line of `statement`: from the first of its
/// expressions (or, for a function, scope or value, its declaring line) to
/// the last, then on over lines that only close brackets it left open.
fn statement_lines(
    statement: &Stmt,
    declared: Option<usize>,
    index: &LineIndex,
    lines: &[&str],
) -> Option<(usize, usize)> {
    let (mut start, mut end) = (usize::MAX, 0);
    walk_ast_stmt(statement, &mut |child| {
        if let AstChild::Expr(expr) = child {
            if expr.span.end > expr.span.start {
                start = start.min(expr.span.start);
                end = end.max(expr.span.end);
            }
        }
    });
    if end == 0 {
        return declared.map(|line| (line, line));
    }
    let mut first = index.line(start);
    // A rule family's declaring line is its first clause, not this one.
    if !matches!(statement, Stmt::Rule(_)) {
        first = declared.map_or(first, |declared| declared.min(first));
    }
    let mut last = index.line(end - 1).max(first).min(lines.len());
    let mut open: i64 = lines[first - 1..last]
        .iter()
        .map(|line| open_brackets(line))
        .sum();
    // `lines[last]` is the line after `last`.
    while open > 0
        && lines.get(last).is_some_and(|next| {
            let next = next.trim();
            !next.is_empty()
                && next
                    .chars()
                    .all(|character| matches!(character, '}' | ')' | ']' | ','))
        })
    {
        open += open_brackets(lines[last]);
        last += 1;
    }
    Some((first, last))
}

/// The brackets `line` opens less those it closes, outside strings and a
/// `--` comment.
fn open_brackets(line: &str) -> i64 {
    let (mut open, mut in_string, mut escaped, mut dash) = (0, false, false, false);
    for character in line.chars() {
        if in_string {
            match character {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match character {
            '-' if dash => break,
            '"' => in_string = true,
            '{' | '(' | '[' => open += 1,
            '}' | ')' | ']' => open -= 1,
            _ => {}
        }
        dash = character == '-';
    }
    open
}

/// `ranges` sorted, with overlapping and adjacent ones merged.
fn merge_ranges(mut ranges: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    ranges.sort();
    let mut merged: Vec<(usize, usize)> = Vec::with_capacity(ranges.len());
    for (first, last) in ranges {
        match merged.last_mut() {
            Some(previous) if first <= previous.1 + 1 => previous.1 = previous.1.max(last),
            _ => merged.push((first, last)),
        }
    }
    merged
}

/// PageRank over the calls: each declaration passes its rank on to what it
/// calls, so the most called-upon declarations rank highest. Damping 0.85;
/// a declaration that calls nothing spreads its rank over all of them.
fn pagerank(count: usize, edges: &[(usize, usize)]) -> Vec<f64> {
    const DAMPING: f64 = 0.85;
    if count == 0 {
        return Vec::new();
    }
    let n = count as f64;
    let mut out_degree = vec![0usize; count];
    for &(caller, _) in edges {
        out_degree[caller] += 1;
    }
    let mut rank = vec![1.0 / n; count];
    for _ in 0..200 {
        let dangling: f64 = rank
            .iter()
            .zip(&out_degree)
            .filter(|(_, &degree)| degree == 0)
            .map(|(rank, _)| rank)
            .sum();
        let mut next = vec![(1.0 - DAMPING + DAMPING * dangling) / n; count];
        for &(caller, callee) in edges {
            next[callee] += DAMPING * rank[caller] / out_degree[caller] as f64;
        }
        let change: f64 = next.iter().zip(&rank).map(|(a, b)| (a - b).abs()).sum();
        rank = next;
        if change < 1e-12 {
            break;
        }
    }
    rank
}

/// The name and kind a statement declares, when it is a node.
fn declaration(statement: &Stmt) -> Option<(&str, GraphNodeKind)> {
    match statement {
        Stmt::Rule(
            Rule::Clause { head, .. } | Rule::Default { head, .. } | Rule::Exception { head, .. },
        ) => crate::query::rule_head_name(head).map(|name| (name, GraphNodeKind::Rule)),
        Stmt::Defn(Defn::Fn { name, .. }) => Some((name.as_str(), GraphNodeKind::Function)),
        Stmt::TypeDecl(TypeDecl::RuleScope { name, .. }) => {
            Some((name.as_str(), GraphNodeKind::Scope))
        }
        Stmt::TypeDecl(TypeDecl::ADT { name, methods, .. }) if !methods.is_empty() => {
            Some((name.as_str(), GraphNodeKind::Scope))
        }
        Stmt::Bind(Pat::Var(name), _, _) => Some((name.as_str(), GraphNodeKind::Value)),
        _ => None,
    }
}

/// The names a scope binds for its members: its parameters and the members
/// themselves, which its members read without qualification.
fn scope_locals(statement: &Stmt) -> Vec<String> {
    let (params, members): (&[Param], Vec<&str>) = match statement {
        Stmt::TypeDecl(TypeDecl::RuleScope { params, body, .. }) => (
            params,
            body.iter()
                .filter_map(|member| declaration(member).map(|(name, _)| name))
                .collect(),
        ),
        Stmt::TypeDecl(TypeDecl::ADT {
            params, methods, ..
        }) => (
            params,
            methods
                .iter()
                .filter_map(|method| match method {
                    Defn::Fn { name, .. } => Some(name.as_str()),
                    _ => None,
                })
                .collect(),
        ),
        _ => return Vec::new(),
    };
    params
        .iter()
        .map(|param| param.name.clone())
        .chain(members.into_iter().map(str::to_string))
        .collect()
}

impl ProgramGraph {
    pub fn count(&self, kind: GraphNodeKind) -> usize {
        self.nodes.iter().filter(|node| node.kind == kind).count()
    }

    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "schema": "futuruna.graph.v1",
            "root": self.root,
            "counts": {
                "groups": self.groups.len(),
                "files": self.files.len(),
                "nodes": self.nodes.len(),
                "rules": self.count(GraphNodeKind::Rule),
                "functions": self.count(GraphNodeKind::Function),
                "scopes": self.count(GraphNodeKind::Scope),
                "values": self.count(GraphNodeKind::Value),
                "edges": self.edges.len(),
                "shared_names": self.shared_names.len(),
                "diagnostics": self.diagnostics.len(),
            },
            "groups": self.groups,
            "model_group": self.model_group,
            "files": self.files.iter().map(|file| serde_json::json!({
                "path": file.path,
                "group": file.group,
                "source": file.source,
            })).collect::<Vec<_>>(),
            "nodes": self.nodes.iter().map(|node| serde_json::json!({
                "name": node.name,
                "kind": node.kind.as_str(),
                "file": node.file,
                "line": node.line,
                "ranges": node.ranges.iter().map(|&(first, last)| [first, last]).collect::<Vec<_>>(),
                "section": node.section,
                "entry": node.entry,
                "pagerank": node.pagerank,
            })).collect::<Vec<_>>(),
            "edges": self.edges.iter().map(|&(caller, callee)| [caller, callee]).collect::<Vec<_>>(),
            "shared_names": self.shared_names,
            "diagnostics": self.diagnostics,
        })
    }

    /// One HTML page with the graph's JSON inside; it loads nothing else.
    pub fn to_html(&self) -> String {
        // `<` occurs only inside JSON strings, where `\u003c` reads the
        // same and cannot close the script element.
        let data = serde_json::to_string(&self.to_json())
            .expect("graph is JSON serializable")
            .replace('<', "\\u003c");
        HTML_TEMPLATE.replacen(DATA_MARKER, &data, 1)
    }
}
