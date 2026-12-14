//! Citations on rule clauses, members, functions, data types and bindings.
//!
//! A law section is `@ section <name> { ... }`; its `@ quote(<document>)`
//! blocks hold the text it implements. An item names the passages, or the
//! words, it encodes with `@ cite(...)` on the line above it:
//!
//! ```text
//! @ cite(§ 9, stk. 3)
//! | excess_levy_ore(excess_days_ore: Int, levy_bp: Int) -> ...
//! @ cite(§ 29, stk. 2, "lov af 25. marts 1953")
//! @ cite("valgretsalder", 2)
//! ```
//!
//! References are separated by `;`. A passage is `§ N` with optional
//! `, stk. N`, `, nr. N` and `, N. pkt.` (a sentence); a paragraph the
//! section quotes from two documents names its document with
//! `in <binding>` (`§ 1 in bek_19_2024`). The checker accepts a citation
//! only when every passage it names appears in the section's quotes, read
//! the way the quote marks them: a line starting `§ N.` opens a paragraph,
//! `Stk. N.` a subsection of it and `N)` a numbered item. A citation may not
//! name a passage and a part of it, or words inside a passage it names.
//!
//! Words are a string literal, after a passage (searched in its text) or
//! alone (searched in every quote of the section), optionally followed by
//! `, N`, the occurrence. Both sides are compared as the quote check
//! compares them, case-sensitively. On a clause, member or function the
//! words must occur once or name their occurrence; on a data type or a
//! binding (a term) words without an occurrence mark every occurrence.
//!
//! A passage reworded by an amending act the section quotes is cited
//! `as amended`: `§ 8 a, stk. 1, 1. pkt. as amended`. In a quote of an
//! amending act, a line `§ N I <act>, jf. lovbekendtgørelse nr. ..., ...
//! foretages følgende ændring(er):` opens amending paragraph `§ N`, and a
//! line `N. <passage>, affattes således:` (or `ændres »x« til: »y«`, or
//! `ophæves`) inside it is instruction `nr. N`. A plain citation of a
//! passage an instruction quoted in the section amends is an error, and
//! words are not searched in such a passage.
//!
//! A citation on the first clause of a rule covers the rule's other clauses
//! unless they carry their own; explanations (`runa call --explain`) show
//! the cited paragraphs' text.

use super::*;
use crate::annotations::{Annotations, Documents};

/// The amending instruction a citation names: `as amended by
/// <document> § N, nr. M`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AmendedBy {
    document: String,
    paragraph: String,
    instruction: Option<u32>,
}

/// One paragraph reference of a citation: `§ 9, stk. 3`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CitationRef {
    section: String,
    subsection: Option<u32>,
    item: Option<u32>,
    sentence: Option<u32>,
    /// The document binding after `in`.
    source: Option<String>,
    /// `as amended`, with the instruction named after `by`.
    amended: Option<Option<AmendedBy>>,
}

impl CitationRef {
    pub(crate) fn label(&self) -> String {
        let mut label = format!("§ {}", self.section);
        if let Some(subsection) = self.subsection {
            label.push_str(&format!(", stk. {subsection}"));
        }
        if let Some(item) = self.item {
            label.push_str(&format!(", nr. {item}"));
        }
        if let Some(sentence) = self.sentence {
            label.push_str(&format!(", {sentence}. pkt."));
        }
        label
    }

    /// The passage, without document or amendment (the paragraph number is
    /// normalized, so `§ 8 a` is `§ 8 A`).
    fn passage(&self) -> (&str, Option<u32>, Option<u32>, Option<u32>) {
        (&self.section, self.subsection, self.item, self.sentence)
    }

    /// Whether this passage contains `other` and is not the same passage.
    fn contains(&self, other: &CitationRef) -> bool {
        if self.section != other.section || self.passage() == other.passage() {
            return false;
        }
        // A paragraph's first subsection is its unnumbered opening: `§ 5,
        // nr. 2` is `§ 5, stk. 1, nr. 2`, and `§ 5` alone is the whole.
        let path = |reference: &CitationRef| {
            let deeper = reference.item.is_some() || reference.sentence.is_some();
            [
                reference.subsection.or(deeper.then_some(1)),
                reference.item,
                reference.sentence,
            ]
        };
        path(self)
            .iter()
            .zip(&path(other))
            .all(|(mine, theirs)| mine.is_none() || mine == theirs)
    }
}

/// The instruction that amended a cited passage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CitedAmendment {
    /// The amending document's binding.
    pub(crate) document: String,
    /// Its saved file.
    pub(crate) file: Option<String>,
    /// Its `identifier`, when the document has one.
    pub(crate) identifier: Option<String>,
    /// `§ 4, nr. 1`.
    pub(crate) paragraph: String,
    /// The instruction line: `1. § 8 a, stk. 1, 1. pkt., affattes således:`.
    pub(crate) instruction: String,
}

/// A cited paragraph and its quoted text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CitedParagraph {
    /// `§ 9, stk. 3`; for words, the smallest passage holding them.
    pub(crate) paragraph: String,
    /// The file of the quoted document it was found in.
    pub(crate) source: Option<String>,
    /// The quoted lines of the paragraph, verbatim; for a passage cited as
    /// amended, the wording in force.
    pub(crate) text: String,
    /// The instruction that gives the wording, for `as amended`.
    pub(crate) as_amended_by: Option<CitedAmendment>,
    /// What the reference marks in the section's text ([`Quote::text`], the
    /// metadata index's section `text` and an explanation's section
    /// `quote`), in UTF-16 code units: the passage, or each marked
    /// occurrence of the words. Empty for a passage cited `as amended`.
    pub(crate) marks: Vec<std::ops::Range<usize>>,
    /// The words the reference names.
    pub(crate) words: Option<CitedWords>,
}

/// The words of a reference, as resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CitedWords {
    /// The words as written.
    pub(crate) words: String,
    pub(crate) occurrence: Occurrence,
    /// The smallest passage holding every marked occurrence; `None` when
    /// no `§` passage of the quote holds them.
    pub(crate) passage: Option<String>,
}

/// Which occurrences of the words a reference marks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Occurrence {
    /// The N-th occurrence (1-based) of the searched text.
    Nth(u32),
    /// Every occurrence: a term on a data type or binding.
    All,
}

/// Words a citation marks in the quoted text: `"valgretsalder"`, with the
/// occurrence (`"valgretsalder", 2`) when they occur more than once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Words {
    pub(crate) text: String,
    pub(crate) occurrence: Option<u32>,
}

/// One reference of a citation: a passage (`§ 29, stk. 1`), words in a
/// passage (`§ 29, stk. 2, "lov af 25. marts 1953"`) or words anywhere in
/// the section's quote (`"valgretsalder", 2`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Reference {
    pub(crate) passage: Option<CitationRef>,
    pub(crate) words: Option<Words>,
}

impl Reference {
    /// The reference as written, normalized: `§ 29, stk. 2, "lov", 2`.
    pub(crate) fn label(&self) -> String {
        let mut parts = Vec::new();
        if let Some(passage) = &self.passage {
            parts.push(passage.label());
        }
        if let Some(words) = &self.words {
            parts.push(string_literal(&words.text));
            if let Some(occurrence) = words.occurrence {
                parts.push(occurrence.to_string());
            }
        }
        parts.join(", ")
    }
}

/// `text` as a Futuruna string literal.
fn string_literal(text: &str) -> String {
    let mut literal = String::from("\"");
    for character in text.chars() {
        match character {
            '\\' => literal.push_str("\\\\"),
            '"' => literal.push_str("\\\""),
            '\n' => literal.push_str("\\n"),
            '\t' => literal.push_str("\\t"),
            '\r' => literal.push_str("\\r"),
            other => literal.push(other),
        }
    }
    literal.push('"');
    literal
}

/// Whether `whole` names a passage that contains the passage `part` names
/// (and is not the same passage), in the same document. References with
/// words are not passages.
pub(crate) fn contains_passage(whole: &Reference, part: &Reference) -> bool {
    match (&whole.passage, &part.passage, &whole.words, &part.words) {
        (Some(whole), Some(part), None, None) => {
            whole.source == part.source && whole.contains(part)
        }
        _ => false,
    }
}

/// Parse the text of a `@ cite(...)` annotation.
pub(crate) fn parse_citation(text: &str) -> Result<Vec<Reference>, String> {
    let mut references = Vec::new();
    for part in split_outside_strings(text, ';') {
        let part = part.trim();
        if part.is_empty() {
            return Err(format!(
                "citation `{}` has an empty paragraph; separate paragraphs with `;`, as in `§ 9, stk. 3; § 20`",
                text.trim()
            ));
        }
        references.push(parse_reference(part)?);
    }
    Ok(references)
}

/// `text` split at every `separator` outside a string literal.
fn split_outside_strings(text: &str, separator: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut in_string = false;
    let mut escaped = false;
    for (at, character) in text.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == '"' {
                in_string = false;
            }
            continue;
        }
        if character == '"' {
            in_string = true;
        } else if character == separator {
            parts.push(&text[start..at]);
            start = at + character.len_utf8();
        }
    }
    parts.push(&text[start..]);
    parts
}

/// `<passage>`, `<passage>, "words"` or `"words"`; words may end with
/// `, N`, the occurrence.
fn parse_reference(text: &str) -> Result<Reference, String> {
    let Some(quote) = text.find('"') else {
        return Ok(Reference {
            passage: Some(parse_citation_ref(text)?),
            words: None,
        });
    };
    let malformed = || {
        format!(
            "citation `{text}` is not a reference; write a passage (`§ 29, stk. 1`), words in quotes (`\"valgretsalder\"`) or a passage and words in it (`§ 29, stk. 1, \"valgretsalder\"`), with the occurrence after the words when they occur more than once (`\"valgretsalder\", 2`)"
        )
    };
    let before = text[..quote].trim_end();
    let passage = if before.is_empty() {
        None
    } else {
        let passage = parse_citation_ref(before.strip_suffix(',').ok_or_else(malformed)?.trim())?;
        if passage.amended.is_some() {
            return Err(format!(
                "citation `{text}`: words are found in the quoted text, but a passage cited `as amended` reads an amending instruction's wording; cite `{} as amended` without words",
                passage.label()
            ));
        }
        Some(passage)
    };
    let mut lexer = Lexer::new(&text[quote..]);
    let (words, closed, error) = lexer.read_string_checked();
    if !closed {
        return Err(format!("citation `{text}`: the words have no closing `\"`"));
    }
    if let Some(error) = error {
        return Err(format!("citation `{text}`: {}", error.text));
    }
    if crate::annotations::normalise_quoted_text(&words).is_empty() {
        return Err(format!(
            "citation `{text}`: the words are empty; write the words of the law the item encodes"
        ));
    }
    let rest: String = lexer.chars[lexer.pos..].iter().collect();
    let rest = rest.trim();
    let occurrence = if rest.is_empty() {
        None
    } else {
        let number = rest.strip_prefix(',').ok_or_else(malformed)?.trim();
        match number.parse::<u32>() {
            Ok(number) if number > 0 => Some(number),
            _ => {
                return Err(format!(
                    "citation `{text}`: the occurrence after the words is a positive integer, as in `{}, 2`",
                    string_literal(&words)
                ))
            }
        }
    };
    Ok(Reference {
        passage,
        words: Some(Words {
            text: words,
            occurrence,
        }),
    })
}

fn parse_citation_ref(text: &str) -> Result<CitationRef, String> {
    let malformed = || {
        format!(
            "citation `{text}` is not a paragraph reference; write `§ N` with optional `, stk. M`, `, nr. K` and `, P. pkt.`, followed by `in <document>` or `as amended`, or words in quotes, as in `§ N, \"words\"`"
        )
    };
    let (reference, amended) = match text.split_once(" as amended") {
        Some((reference, rest)) => {
            let rest = rest.trim();
            let by = if rest.is_empty() {
                None
            } else {
                let rest = rest.strip_prefix("by ").ok_or_else(malformed)?.trim();
                let (document, paragraph) = rest.split_once(' ').ok_or_else(malformed)?;
                let paragraph = parse_passage(paragraph.trim()).ok_or_else(malformed)?;
                if paragraph.subsection.is_some() || paragraph.sentence.is_some() {
                    return Err(malformed());
                }
                Some(AmendedBy {
                    document: document.to_string(),
                    paragraph: paragraph.section,
                    instruction: paragraph.item,
                })
            };
            (reference.trim(), Some(by))
        }
        None => (text, None),
    };
    let (reference, source) = match reference.split_once(" in ") {
        Some(_) if amended.is_some() => return Err(malformed()),
        Some((reference, source)) => {
            let source = source.trim();
            if source.contains('/') || source.contains('.') {
                return Err(format!(
                    "citation `{text}` names its document by a path; name the document's binding, as in `§ 1 in bek_19_2024`"
                ));
            }
            if source.is_empty() || source.contains(char::is_whitespace) {
                return Err(malformed());
            }
            (reference.trim(), Some(source.to_string()))
        }
        None => (reference, None),
    };
    let mut parsed = parse_passage(reference).ok_or_else(malformed)?;
    parsed.source = source;
    parsed.amended = amended;
    Ok(parsed)
}

/// `§ 8 a, stk. 1, nr. 2, 1. pkt.`
fn parse_passage(text: &str) -> Option<CitationRef> {
    let rest = text.trim().strip_prefix('§')?;
    let mut parts = rest.split(',').map(str::trim);
    let section = normalize_section_number(parts.next()?)?;
    let mut subsection = None;
    let mut item = None;
    let mut sentence = None;
    for part in parts {
        let lower = part.to_lowercase();
        if sentence.is_some() {
            return None;
        }
        if let Some(number) = lower.strip_prefix("stk.") {
            if subsection.is_some() || item.is_some() {
                return None;
            }
            subsection = Some(number.trim().parse::<u32>().ok()?);
        } else if let Some(number) = lower.strip_prefix("nr.") {
            if item.is_some() {
                return None;
            }
            item = Some(number.trim().parse::<u32>().ok()?);
        } else if let Some(number) = lower.strip_suffix("pkt.") {
            let number = number.trim().strip_suffix('.')?;
            sentence = Some(number.trim().parse::<u32>().ok()?);
        } else {
            return None;
        }
    }
    Some(CitationRef {
        section,
        subsection,
        item,
        sentence,
        source: None,
        amended: None,
    })
}

/// `9`, `16 A`, `8 a` or `8a` as written after `§`, normalized to `9`,
/// `16 A`, `8 A`: a paragraph's letter is shown as a capital, as
/// explanations and needs always showed it.
fn normalize_section_number(text: &str) -> Option<String> {
    let text = text.trim();
    let digits: String = text.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return None;
    }
    let suffix = text[digits.len()..].trim();
    match suffix.chars().count() {
        0 => Some(digits),
        1 if suffix.chars().all(|c| c.is_ascii_alphabetic()) => {
            Some(format!("{digits} {}", suffix.to_uppercase()))
        }
        _ => None,
    }
}

/// One quoted document's text in a section: its binding, file and
/// identifier, and the quoted lines.
pub(crate) struct QuotePart<'a> {
    pub(crate) document: Option<&'a str>,
    pub(crate) file: Option<String>,
    pub(crate) identifier: Option<String>,
    pub(crate) text: &'a str,
}

/// The paragraph markers of a section's quotes: documents, paragraphs,
/// subsections, numbered items and amending instructions, each with the
/// lines it spans; and the section's text, as the metadata index and
/// explanations show it, with its passages.
#[derive(Debug, Default)]
pub(crate) struct Quote {
    lines: Vec<String>,
    documents: Vec<QuotedDocument>,
    /// The section's text: each document's quoted text, after a
    /// `[<file>]` line where the quoted document changes, blank-line
    /// separated.
    pub(crate) text: String,
    /// Where each of `lines` starts in `text`; `None` for the blank lines
    /// around a quote, which `text` leaves out.
    line_offsets: Vec<Option<usize>>,
    /// The text of each `@ quote` block in `text`, and its document's index.
    blocks: Vec<(std::ops::Range<usize>, usize)>,
    /// The UTF-16 offset of every byte offset of `text` (and its end).
    utf16: Vec<usize>,
    /// The passages of the quote, as citations name them.
    pub(crate) passages: Vec<Passage>,
}

/// A passage of a section's quote: a paragraph (`§ 29`), a subsection
/// (`§ 29, stk. 2`) when the paragraph has more than one, a numbered item
/// (`§ 5, nr. 2`) or a sentence (`§ 29, stk. 1, 2. pkt.`) when its
/// subsection or item has more than one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Passage {
    pub(crate) label: String,
    /// The quoted document's binding, on a paragraph.
    pub(crate) document: Option<String>,
    /// Its byte range in [`Quote::text`].
    pub(crate) range: std::ops::Range<usize>,
    sentence: bool,
    pub(crate) passages: Vec<Passage>,
}

/// One occurrence of a citation's words in a section's text.
struct Found {
    /// Its byte range in [`Quote::text`].
    range: std::ops::Range<usize>,
    /// The words with about 30 characters on each side, normalized.
    context: String,
}

/// The words at `start..end` of normalized `text` in quotes, with about 30
/// characters on each side, cut at a space and marked `…` where cut.
fn context(text: &str, start: usize, end: usize) -> String {
    const AROUND: usize = 30;
    let before = &text[..start];
    let after = &text[end..];
    let lead = match before.char_indices().rev().nth(AROUND - 1) {
        Some((cut, _)) if cut > 0 => {
            let kept = &before[cut..];
            let whole_word = before[..cut].ends_with(' ');
            let kept = match kept.split_once(' ') {
                Some((_, rest)) if !whole_word && !rest.is_empty() => rest,
                _ => kept,
            };
            format!("…{}", kept.trim_start())
        }
        _ => before.to_string(),
    };
    let trail = match after.char_indices().nth(AROUND) {
        Some((cut, _)) => {
            let kept = &after[..cut];
            let whole_word = after[cut..].starts_with(' ');
            let kept = match kept.rsplit_once(' ') {
                Some((rest, _)) if !whole_word && !rest.is_empty() => rest,
                _ => kept,
            };
            format!("{}…", kept.trim_end())
        }
        None => after.to_string(),
    };
    format!("\"{lead}{}{trail}\"", &text[start..end])
}

#[derive(Debug)]
struct QuotedDocument {
    binding: Option<String>,
    file: Option<String>,
    identifier: Option<String>,
    paragraphs: Vec<QuotedParagraph>,
    amendments: Vec<AmendingParagraph>,
}

#[derive(Debug)]
struct QuotedParagraph {
    number: String,
    lines: std::ops::Range<usize>,
    subsections: Vec<QuotedPart>,
}

#[derive(Debug)]
struct QuotedPart {
    number: u32,
    lines: std::ops::Range<usize>,
    items: Vec<QuotedItem>,
}

#[derive(Debug)]
struct QuotedItem {
    number: u32,
    lines: std::ops::Range<usize>,
}

/// `§ 4 I personskatteloven, jf. lovbekendtgørelse nr. 1284 af ...,
/// foretages følgende ændringer:`.
#[derive(Debug)]
struct AmendingParagraph {
    number: String,
    /// The number and year of the consolidated act it amends.
    base: Option<(u32, u32)>,
    instructions: Vec<Instruction>,
}

#[derive(Debug)]
struct Instruction {
    number: u32,
    line: String,
    target: CitationRef,
    change: Change,
}

#[derive(Debug)]
enum Change {
    /// `affattes således:` and the new text's lines.
    Reworded(std::ops::Range<usize>),
    /// `ændres »from« til: »to«`.
    Replaced { from: String, to: String },
    /// `ophæves`.
    Repealed,
}

impl Change {
    fn verb(&self) -> &'static str {
        match self {
            Change::Reworded(_) => "rewords",
            Change::Replaced { .. } => "changes",
            Change::Repealed => "repeals",
        }
    }
}

/// `§ 9.`, `§ 16 A.` at the start of a line, and the subsection a
/// `§ 9 Stk. 1.` line (an amending act's rendering) opens.
fn paragraph_marker(line: &str) -> Option<(String, Option<u32>)> {
    let rest = line.trim_start().strip_prefix('§')?.trim_start();
    if let Some((number, after)) = rest.split_once(" Stk.") {
        if let (Some(number), Some(subsection)) = (
            normalize_section_number(number.trim_end_matches('.')),
            subsection_marker(&format!("Stk.{after}")),
        ) {
            return Some((number, Some(subsection)));
        }
    }
    let end = rest.find('.')?;
    let after = &rest[end + 1..];
    if !(after.is_empty() || after.starts_with(char::is_whitespace)) {
        return None;
    }
    normalize_section_number(&rest[..end]).map(|number| (number, None))
}

/// `Stk. 2.` at the start of a line.
fn subsection_marker(line: &str) -> Option<u32> {
    let rest = line.trim_start().strip_prefix("Stk.")?.trim_start();
    let end = rest.find('.')?;
    let after = &rest[end + 1..];
    if !(after.is_empty() || after.starts_with(char::is_whitespace)) {
        return None;
    }
    rest[..end].parse().ok()
}

/// `3)` at the start of a line.
fn item_marker(line: &str) -> Option<u32> {
    let rest = line.trim_start();
    let end = rest.find(')')?;
    let after = &rest[end + 1..];
    if !(after.is_empty() || after.starts_with(char::is_whitespace)) {
        return None;
    }
    let digits = &rest[..end];
    (!digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()))
        .then(|| digits.parse().ok())
        .flatten()
}

/// The number and year in `nr. 1284 af 14. juni 2021` or
/// `nr. 1284 af 14/06/2021`, after `marker`.
fn act_number_and_year(text: &str, marker: &str) -> Option<(u32, u32)> {
    let start = text.find(marker)? + marker.len();
    let rest = &text[start..];
    let number: String = rest
        .trim_start()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    let number = number.parse().ok()?;
    let date = rest.split_once(" af ")?.1;
    let date: String = date.chars().take_while(|c| *c != ',').collect();
    let year = date
        .split(|c: char| !c.is_ascii_digit())
        .filter(|part| part.len() == 4)
        .last()?
        .parse()
        .ok()?;
    Some((number, year))
}

/// A line opening an amending paragraph.
fn amending_marker(line: &str) -> Option<AmendingParagraph> {
    let trimmed = line.trim();
    if !trimmed.contains("foretages følgende ændring") {
        return None;
    }
    let rest = trimmed.strip_prefix('§')?.trim_start();
    let (number, _) = rest.split_once(" I ")?;
    Some(AmendingParagraph {
        number: normalize_section_number(number)?,
        base: act_number_and_year(trimmed, "jf. lovbekendtgørelse nr."),
        instructions: Vec::new(),
    })
}

/// A line `N. <passage>, <verb>` inside an amending paragraph.
fn instruction_marker(line: &str) -> Option<(u32, CitationRef, Option<Change>)> {
    let trimmed = line.trim();
    let (number, rest) = trimmed.split_once(". ")?;
    if number.is_empty() || !number.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let number = number.parse().ok()?;
    let rest = rest.strip_prefix("I ").unwrap_or(rest);
    if !rest.starts_with('§') {
        return None;
    }
    let passage_of = |text: &str| parse_passage(text.trim().trim_end_matches(',').trim());
    if let Some(passage) = rest.strip_suffix("affattes således:") {
        return Some((number, passage_of(passage)?, None));
    }
    if let Some(passage) = rest
        .strip_suffix("ophæves.")
        .or_else(|| rest.strip_suffix("ophæves"))
    {
        return Some((number, passage_of(passage)?, Some(Change::Repealed)));
    }
    let (passage, change) = rest.split_once(" ændres »")?;
    let (from, after) = change.split_once('«')?;
    let to = after.trim().strip_prefix("til:")?.trim();
    let to = to.strip_prefix('»')?;
    let to = to.trim_end_matches('.').strip_suffix('«')?;
    Some((
        number,
        passage_of(passage)?,
        Some(Change::Replaced {
            from: from.to_string(),
            to: to.to_string(),
        }),
    ))
}

const ABBREVIATIONS: &[&str] = &[
    "kr", "pct", "stk", "nr", "pkt", "jf", "m.v", "f.eks", "bl.a",
];

/// Text with its whitespace collapsed (and, as the quote check compares
/// text, invisible characters removed), with the byte offset in the
/// original text of every byte it holds.
pub(crate) struct Normalized {
    pub(crate) text: String,
    origin: Vec<usize>,
}

impl Normalized {
    /// `source` with whitespace runs (no-break spaces included) collapsed to
    /// one space and trimmed; with `invisible`, soft hyphens and zero-width
    /// joiners removed as well.
    pub(crate) fn of(source: &str, invisible: bool) -> Self {
        let mut text = String::with_capacity(source.len());
        let mut origin = Vec::with_capacity(source.len());
        let mut space: Option<usize> = None;
        for (at, character) in source.char_indices() {
            if invisible && matches!(character, '\u{ad}' | '\u{200d}') {
                continue;
            }
            if character.is_whitespace() {
                space.get_or_insert(at);
                continue;
            }
            if let Some(space) = space.take() {
                if !text.is_empty() {
                    text.push(' ');
                    origin.push(space);
                }
            }
            text.push(character);
            origin.resize(text.len(), at);
        }
        Normalized { text, origin }
    }

    /// The range of `source` (the text this was made of) that
    /// `range` of the normalized text came from.
    fn original(&self, source: &str, range: std::ops::Range<usize>) -> std::ops::Range<usize> {
        if range.is_empty() {
            let at = self
                .origin
                .get(range.start)
                .copied()
                .unwrap_or(source.len());
            return at..at;
        }
        let start = self.origin[range.start];
        let last = self.origin[range.end - 1];
        let end = last + source[last..].chars().next().map_or(0, char::len_utf8);
        start..end
    }
}

/// The sentences of a quoted subsection or item: its lines joined, the
/// `§ N.`, `Stk. N.` or `N)` marker removed, split after a full stop
/// followed by a space and a capital letter that does not end an
/// abbreviation.
fn sentences(text: &str) -> Vec<String> {
    sentence_spans(text)
        .into_iter()
        .map(|(sentence, _)| sentence)
        .collect()
}

/// [`sentences`], each with the range of `text` it was read from.
fn sentence_spans(text: &str) -> Vec<(String, std::ops::Range<usize>)> {
    let joined = Normalized::of(text, false);
    let mut body = joined.text.as_str();
    if let Some(rest) = body.strip_prefix('§') {
        body = match rest.split_once(" Stk.") {
            // `§ 29. Stk. 1. ...` (and an amending act's `§ 9 Stk. 1.`):
            // the subsection's label follows the paragraph's.
            Some((number, _))
                if normalize_section_number(number.trim_end_matches('.')).is_some() =>
            {
                &rest[number.len() + 1..]
            }
            _ => rest.split_once(". ").map_or(body, |(_, after)| after),
        };
    }
    if subsection_marker(body).is_some() {
        if let Some((_, after)) = body["Stk.".len()..].trim_start().split_once(". ") {
            body = after;
        }
    } else if item_marker(body).is_some() {
        if let Some((_, after)) = body.split_once(") ") {
            body = after;
        }
    }
    let body_start = joined.text.len() - body.len();
    let piece = |start: usize, end: usize| {
        let raw = &body[start..end];
        let start = start + (raw.len() - raw.trim_start().len());
        let end = end - (raw.len() - raw.trim_end().len());
        let end = end.max(start);
        (
            body[start..end].to_string(),
            joined.original(text, body_start + start..body_start + end),
        )
    };
    let characters: Vec<(usize, char)> = body.char_indices().collect();
    let mut found = Vec::new();
    let mut start = 0;
    for (index, (offset, character)) in characters.iter().enumerate() {
        if *character != '.' {
            continue;
        }
        let (Some((_, ' ')), Some((_, next))) =
            (characters.get(index + 1), characters.get(index + 2))
        else {
            continue;
        };
        let word = body[start..*offset]
            .rsplit(' ')
            .next()
            .unwrap_or_default()
            .to_lowercase();
        // A sentence may open with an ordinal: `1. og 2. pkt. gælder ...`.
        let ordinal = next.is_ascii_digit() && !word.chars().all(|c| c.is_ascii_digit()) && {
            let rest: String = characters[index + 2..].iter().map(|(_, c)| *c).collect();
            let digits = rest.chars().take_while(char::is_ascii_digit).count();
            rest[digits..].starts_with(". ")
        };
        if !next.is_uppercase() && !ordinal {
            continue;
        }
        if ABBREVIATIONS.contains(&word.as_str()) {
            continue;
        }
        found.push(piece(start, offset + 1));
        start = offset + 2;
    }
    if start < body.len() {
        found.push(piece(start, body.len()));
    }
    found
}

impl Quote {
    /// The quote of a section: its documents' texts in order. Consecutive
    /// parts of the same document continue it.
    pub(crate) fn from_parts(parts: &[QuotePart<'_>]) -> Self {
        let mut quote = Quote::default();
        let mut previous: Option<Option<&str>> = None;
        // Pieces of `text` (headers and blocks), blank-line separated.
        let mut pieces = 0usize;
        let separate = |text: &mut String, pieces: &mut usize| {
            if *pieces > 0 {
                text.push_str("\n\n");
            }
            *pieces += 1;
        };
        for part in parts {
            if previous != Some(part.document) {
                quote.documents.push(QuotedDocument {
                    binding: part.document.map(str::to_string),
                    file: part.file.clone(),
                    identifier: part.identifier.clone(),
                    paragraphs: Vec::new(),
                    amendments: Vec::new(),
                });
                previous = Some(part.document);
                let header = part.file.as_deref().or(part.document).unwrap_or_default();
                separate(&mut quote.text, &mut pieces);
                quote.text.push_str(&format!("[{header}]"));
            }
            if !quote.lines.is_empty() {
                // A blank line between quotes ends a paragraph's text.
                quote.lines.push(String::new());
                quote.line_offsets.push(None);
            }
            let start = quote.lines.len();
            let lines: Vec<&str> = part.text.lines().collect();
            let first = lines
                .iter()
                .position(|line| !line.trim().is_empty())
                .unwrap_or(lines.len());
            let last = lines
                .iter()
                .rposition(|line| !line.trim().is_empty())
                .map_or(first, |last| last + 1);
            separate(&mut quote.text, &mut pieces);
            let block_start = quote.text.len();
            for (index, line) in lines.iter().enumerate() {
                if (first..last).contains(&index) {
                    if index > first {
                        quote.text.push('\n');
                    }
                    quote.line_offsets.push(Some(quote.text.len()));
                    quote.text.push_str(line);
                } else {
                    quote.line_offsets.push(None);
                }
                quote.lines.push(line.to_string());
            }
            quote
                .blocks
                .push((block_start..quote.text.len(), quote.documents.len() - 1));
            quote.read_lines(start);
        }
        let mut units = 0;
        quote.utf16.reserve(quote.text.len() + 1);
        for character in quote.text.chars() {
            quote
                .utf16
                .extend(std::iter::repeat_n(units, character.len_utf8()));
            units += character.len_utf16();
        }
        quote.utf16.push(units);
        quote.passages = quote.passage_tree();
        quote
    }

    /// The UTF-16 offset of byte offset `byte` of [`Quote::text`].
    pub(crate) fn utf16(&self, byte: usize) -> usize {
        self.utf16[byte]
    }

    fn utf16_range(&self, range: &std::ops::Range<usize>) -> std::ops::Range<usize> {
        self.utf16(range.start)..self.utf16(range.end)
    }

    /// The byte range in `text` of the quoted lines `lines`, without blank
    /// lines around them.
    fn line_range(&self, lines: &std::ops::Range<usize>) -> Option<std::ops::Range<usize>> {
        let shown = |index: &usize| {
            self.line_offsets[*index].is_some() && !self.lines[*index].trim().is_empty()
        };
        let first = lines.clone().find(shown)?;
        let last = lines.clone().rev().find(shown)?;
        Some(self.line_offsets[first]?..self.line_offsets[last]? + self.lines[last].len())
    }

    /// The paragraphs of every quoted document, with their subsections,
    /// numbered items and sentences.
    fn passage_tree(&self) -> Vec<Passage> {
        let mut tree = Vec::new();
        for document in &self.documents {
            for paragraph in &document.paragraphs {
                let Some(range) = self.line_range(&paragraph.lines) else {
                    continue;
                };
                let label = format!("§ {}", paragraph.number);
                let passages = match paragraph.subsections.as_slice() {
                    [only] if only.number == 1 => self.part_passages(&label, only),
                    subsections => subsections
                        .iter()
                        .filter_map(|part| {
                            let label = format!("{label}, stk. {}", part.number);
                            Some(Passage {
                                range: self.line_range(&part.lines)?,
                                passages: self.part_passages(&label, part),
                                label,
                                document: None,
                                sentence: false,
                            })
                        })
                        .collect(),
                };
                tree.push(Passage {
                    label,
                    document: document.binding.clone(),
                    range,
                    sentence: false,
                    passages,
                });
            }
        }
        tree
    }

    /// The numbered items of a subsection, else its sentences.
    fn part_passages(&self, label: &str, part: &QuotedPart) -> Vec<Passage> {
        if part.items.is_empty() {
            return self
                .line_range(&part.lines)
                .map(|range| self.sentence_passages(label, range))
                .unwrap_or_default();
        }
        part.items
            .iter()
            .filter_map(|item| {
                let label = format!("{label}, nr. {}", item.number);
                let range = self.line_range(&item.lines)?;
                Some(Passage {
                    passages: self.sentence_passages(&label, range.clone()),
                    label,
                    document: None,
                    range,
                    sentence: false,
                })
            })
            .collect()
    }

    /// The sentences of the passage at `range`, when it has more than one.
    fn sentence_passages(&self, label: &str, range: std::ops::Range<usize>) -> Vec<Passage> {
        let spans = sentence_spans(&self.text[range.clone()]);
        if spans.len() < 2 {
            return Vec::new();
        }
        spans
            .into_iter()
            .enumerate()
            .map(|(index, (_, span))| Passage {
                label: format!("{label}, {}. pkt.", index + 1),
                document: None,
                range: range.start + span.start..range.start + span.end,
                sentence: true,
                passages: Vec::new(),
            })
            .collect()
    }

    /// The smallest passage holding `range`.
    fn holder(&self, range: &std::ops::Range<usize>) -> Option<&Passage> {
        fn find<'a>(
            passages: &'a [Passage],
            range: &std::ops::Range<usize>,
        ) -> Option<&'a Passage> {
            let passage = passages.iter().find(|passage| {
                passage.range.start <= range.start && range.end <= passage.range.end
            })?;
            Some(find(&passage.passages, range).unwrap_or(passage))
        }
        find(&self.passages, range)
    }

    /// The quoted document whose block holds byte `at` of `text`.
    fn document_at(&self, at: usize) -> Option<&QuotedDocument> {
        self.blocks
            .iter()
            .find(|(range, _)| range.start <= at && at <= range.end)
            .map(|(_, document)| &self.documents[*document])
    }

    /// The quoted paragraph (lines between blank lines) holding `range`, for
    /// words that no `§` passage holds.
    fn block_around(&self, range: &std::ops::Range<usize>) -> std::ops::Range<usize> {
        let shown = |index: usize| {
            self.line_offsets[index].is_some() && !self.lines[index].trim().is_empty()
        };
        let Some(line) = (0..self.lines.len())
            .rev()
            .find(|index| self.line_offsets[*index].is_some_and(|offset| offset <= range.start))
        else {
            return range.clone();
        };
        let mut first = line;
        while first > 0 && shown(first - 1) {
            first -= 1;
        }
        let mut last = line;
        while last + 1 < self.lines.len() && shown(last + 1) {
            last += 1;
        }
        self.line_range(&(first..last + 1))
            .unwrap_or_else(|| range.clone())
    }

    /// Every occurrence of `words` in the `areas` of `text`, compared as
    /// the quote check compares text, in order.
    fn occurrences(&self, areas: &[std::ops::Range<usize>], words: &str) -> Vec<Found> {
        let needle = crate::annotations::normalise_quoted_text(words);
        let mut found = Vec::new();
        for area in areas {
            let source = &self.text[area.clone()];
            let normalized = Normalized::of(source, true);
            for (at, _) in normalized.text.match_indices(needle.as_str()) {
                let end = at + needle.len();
                let range = normalized.original(source, at..end);
                found.push(Found {
                    range: area.start + range.start..area.start + range.end,
                    context: context(&normalized.text, at, end),
                });
            }
        }
        found
    }

    /// The base passages an amending instruction quoted in the section
    /// supersedes: their byte ranges and labels.
    fn superseded_ranges(&self) -> Vec<(std::ops::Range<usize>, String)> {
        let mut ranges = Vec::new();
        for document in &self.documents {
            let identifier = document
                .identifier
                .as_deref()
                .and_then(|identifier| act_number_and_year(identifier, "nr."));
            for amending in &self.documents {
                if std::ptr::eq(amending, document) {
                    continue;
                }
                for amendment in &amending.amendments {
                    if let (Some(base), Some(identifier)) = (amendment.base, identifier) {
                        if base != identifier {
                            continue;
                        }
                    }
                    for instruction in &amendment.instructions {
                        if let Some(Ok((_, range))) =
                            self.passage_span(document, &instruction.target)
                        {
                            ranges.push((range, instruction.target.label()));
                        }
                    }
                }
            }
        }
        ranges
    }

    fn read_lines(&mut self, start: usize) {
        let document = self.documents.last_mut().expect("a document is open");
        // The rewording after an `affattes således:` instruction.
        let mut rewording: Option<(usize, usize)> = None;
        let mut in_amendment = !document.amendments.is_empty()
            && document
                .paragraphs
                .last()
                .is_none_or(|paragraph| paragraph.lines.end <= start);
        let close_rewording =
            |document: &mut QuotedDocument, rewording: &mut Option<(usize, usize)>, end: usize| {
                if let Some((amendment, instruction)) = rewording.take() {
                    if let Change::Reworded(lines) =
                        &mut document.amendments[amendment].instructions[instruction].change
                    {
                        lines.end = end;
                    }
                }
            };
        for index in start..self.lines.len() {
            let line = self.lines[index].clone();
            if let Some(amendment) = amending_marker(&line) {
                close_rewording(document, &mut rewording, index);
                document.amendments.push(amendment);
                in_amendment = true;
                continue;
            }
            if let Some((number, subsection)) = paragraph_marker(&line) {
                close_rewording(document, &mut rewording, index);
                in_amendment = false;
                document.paragraphs.push(QuotedParagraph {
                    number,
                    lines: index..index + 1,
                    subsections: vec![QuotedPart {
                        number: subsection.unwrap_or(1),
                        lines: index..index + 1,
                        items: Vec::new(),
                    }],
                });
                continue;
            }
            if in_amendment {
                if let Some((number, target, change)) = instruction_marker(&line) {
                    close_rewording(document, &mut rewording, index);
                    let amendment = document.amendments.len() - 1;
                    let change = change.unwrap_or_else(|| {
                        rewording =
                            Some((amendment, document.amendments[amendment].instructions.len()));
                        Change::Reworded(index + 1..index + 1)
                    });
                    document.amendments[amendment]
                        .instructions
                        .push(Instruction {
                            number,
                            line: line.trim().to_string(),
                            target,
                            change,
                        });
                }
                continue;
            }
            let Some(paragraph) = document.paragraphs.last_mut() else {
                continue;
            };
            paragraph.lines.end = index + 1;
            if let Some(number) = subsection_marker(&line) {
                // `§ 29.` on a line of its own, then `Stk. 1.`: one
                // subsection, the one the paragraph's line opened.
                if let [only] = paragraph.subsections.as_mut_slice() {
                    if only.number == number && only.items.is_empty() {
                        only.lines.end = index + 1;
                        continue;
                    }
                }
                paragraph.subsections.push(QuotedPart {
                    number,
                    lines: index..index + 1,
                    items: Vec::new(),
                });
                continue;
            }
            let part = paragraph
                .subsections
                .last_mut()
                .expect("a paragraph has its first subsection");
            part.lines.end = index + 1;
            if let Some(number) = item_marker(&line) {
                part.items.push(QuotedItem {
                    number,
                    lines: index..index + 1,
                });
            } else if let Some(item) = part.items.last_mut() {
                item.lines.end = index + 1;
            }
        }
        close_rewording(document, &mut rewording, self.lines.len());
    }

    fn text(&self, lines: &std::ops::Range<usize>) -> String {
        crate::annotations::trim_blank_lines(&self.lines[lines.clone()].join("\n"))
    }

    /// The paragraph numbers the quote holds, for a diagnostic.
    fn contents(&self) -> String {
        let mut labels = Vec::new();
        for document in &self.documents {
            for paragraph in &document.paragraphs {
                let subsections = paragraph
                    .subsections
                    .iter()
                    .map(|part| part.number.to_string())
                    .collect::<Vec<_>>();
                if subsections.len() > 1 {
                    labels.push(format!(
                        "§ {}, stk. {}",
                        paragraph.number,
                        subsections.join(", ")
                    ));
                } else {
                    labels.push(format!("§ {}", paragraph.number));
                }
            }
        }
        if labels.is_empty() {
            "no `§ N.` paragraph".to_string()
        } else {
            labels.join("; ")
        }
    }

    /// The text of `reference`'s passage in `document`, without its
    /// sentence; `None` when the document does not quote it.
    fn passage_lines(
        document: &QuotedDocument,
        reference: &CitationRef,
    ) -> Option<std::ops::Range<usize>> {
        let mut found = None;
        for paragraph in &document.paragraphs {
            if paragraph.number != reference.section {
                continue;
            }
            let whole = reference.subsection.is_none()
                && reference.item.is_none()
                && reference.sentence.is_none();
            let lines = if whole {
                Some(paragraph.lines.clone())
            } else {
                let part = paragraph
                    .subsections
                    .iter()
                    .find(|part| part.number == reference.subsection.unwrap_or(1));
                match (part, reference.item) {
                    (Some(part), None) => Some(part.lines.clone()),
                    (Some(part), Some(item)) => part
                        .items
                        .iter()
                        .find(|candidate| candidate.number == item)
                        .map(|candidate| candidate.lines.clone()),
                    (None, _) => None,
                }
            };
            if lines.is_some() {
                found = lines;
            }
        }
        found
    }

    /// The passage text of `reference` in `document`, sentence included.
    fn passage_text(
        &self,
        document: &QuotedDocument,
        reference: &CitationRef,
    ) -> Option<Result<String, String>> {
        self.passage_span(document, reference)
            .map(|span| span.map(|(text, _)| text))
    }

    /// The passage text of `reference` in `document`, sentence included,
    /// and its byte range in `text`.
    fn passage_span(
        &self,
        document: &QuotedDocument,
        reference: &CitationRef,
    ) -> Option<Result<(String, std::ops::Range<usize>), String>> {
        let lines = Self::passage_lines(document, reference)?;
        let text = self.text(&lines);
        let range = self.line_range(&lines).unwrap_or(0..0);
        let Some(sentence) = reference.sentence else {
            return Some(Ok((text, range)));
        };
        let found = sentence_spans(&self.text[range.clone()]);
        Some(
            found
                .get(sentence as usize - 1)
                .filter(|_| sentence > 0)
                .map(|(text, span)| {
                    (
                        text.clone(),
                        range.start + span.start..range.start + span.end,
                    )
                })
                .ok_or_else(|| {
                    format!(
                        "{} is not quoted: the passage has {} sentence(s): {}",
                        reference.label(),
                        found.len(),
                        found
                            .iter()
                            .enumerate()
                            .map(|(index, (text, _))| format!("{}. pkt. »{text}«", index + 1))
                            .collect::<Vec<_>>()
                            .join(" ")
                    )
                }),
        )
    }

    fn documents_named<'a>(
        &'a self,
        reference: &'a CitationRef,
    ) -> Result<Vec<&'a QuotedDocument>, String> {
        let documents: Vec<&QuotedDocument> = self
            .documents
            .iter()
            .filter(|document| {
                reference
                    .source
                    .as_ref()
                    .is_none_or(|source| document.binding.as_deref() == Some(source))
            })
            .collect();
        if documents.is_empty() {
            if let Some(source) = &reference.source {
                return Err(format!(
                    "{} names document `{source}`, which this section does not quote",
                    reference.label()
                ));
            }
        }
        Ok(documents)
    }

    /// The quoted text of a reference to a passage; see
    /// [`Quote::resolve_reference`].
    pub(crate) fn resolve(&self, reference: &Reference) -> Result<CitedParagraph, String> {
        self.resolve_reference(reference, false)
    }

    /// The quoted text of `reference` and what it marks. Words without an
    /// occurrence must occur once, unless `term` (the citation stands on a
    /// data type or a binding): then they mark every occurrence.
    pub(crate) fn resolve_reference(
        &self,
        reference: &Reference,
        term: bool,
    ) -> Result<CitedParagraph, String> {
        let Some(words) = &reference.words else {
            let passage = reference
                .passage
                .as_ref()
                .expect("a reference names a passage or words");
            return self.resolve_passage(passage).map(|(cited, _)| cited);
        };
        let literal = string_literal(&words.text);
        let (areas, within) = match &reference.passage {
            Some(passage) => {
                let (cited, range) = self.resolve_passage(passage)?;
                let range = range.expect("words do not combine with `as amended`");
                (vec![range], Some((passage.label(), cited)))
            }
            None => (
                self.blocks.iter().map(|(range, _)| range.clone()).collect(),
                None,
            ),
        };
        let mut found = self.occurrences(&areas, &words.text);
        // A superseded wording is never shown as the cited law.
        let superseded = self.superseded_ranges();
        let mut amended: Vec<String> = Vec::new();
        found.retain(|occurrence| {
            match superseded.iter().find(|(range, _)| {
                range.start < occurrence.range.end && occurrence.range.start < range.end
            }) {
                Some((_, label)) => {
                    if !amended.contains(label) {
                        amended.push(label.clone());
                    }
                    false
                }
                None => true,
            }
        });
        let hull = |ranges: &mut dyn Iterator<Item = &std::ops::Range<usize>>| {
            ranges.fold(None, |hull: Option<std::ops::Range<usize>>, range| {
                Some(match hull {
                    Some(hull) => hull.start.min(range.start)..hull.end.max(range.end),
                    None => range.clone(),
                })
            })
        };
        let place = match &within {
            Some((label, _)) => label.clone(),
            None => hull(&mut found.iter().map(|occurrence| &occurrence.range))
                .and_then(|range| self.holder(&range))
                .map_or_else(
                    || "the quote of this section".to_string(),
                    |passage| passage.label.clone(),
                ),
        };
        let count = found.len();
        let times = |count: usize| match count {
            1 => "once".to_string(),
            count => format!("{count} times"),
        };
        if found.is_empty() {
            if !amended.is_empty() {
                return Err(format!(
                    "{literal} occurs in {place} only in {}, which an amending act quoted in this section rewords; cite the passage `as amended`",
                    amended.join(", ")
                ));
            }
            return Err(format!("{literal} does not occur in {place}"));
        }
        let (chosen, occurrence): (Vec<&Found>, Occurrence) = match words.occurrence {
            Some(number) if number as usize > count => {
                return Err(format!(
                    "{literal} occurs {} in {place}, so there is no occurrence {number}",
                    times(count)
                ))
            }
            Some(number) => (vec![&found[number as usize - 1]], Occurrence::Nth(number)),
            None if term => (found.iter().collect(), Occurrence::All),
            None if count == 1 => (vec![&found[0]], Occurrence::Nth(1)),
            None => {
                let suggestion = Reference {
                    passage: reference.passage.clone(),
                    words: Some(Words {
                        text: words.text.clone(),
                        occurrence: Some(2),
                    }),
                };
                return Err(format!(
                    "{literal} occurs {count} times in {place}: {}; add the occurrence, as in {}",
                    found
                        .iter()
                        .enumerate()
                        .map(|(index, occurrence)| format!("{} {}", index + 1, occurrence.context))
                        .collect::<Vec<_>>()
                        .join(", "),
                    suggestion.label()
                ));
            }
        };
        let marked = hull(&mut chosen.iter().map(|occurrence| &occurrence.range))
            .expect("at least one occurrence is marked");
        let holder = self.holder(&marked);
        let (paragraph, text, source) = match (holder, &within) {
            (Some(holder), _) => {
                let slice = &self.text[holder.range.clone()];
                let text = if holder.sentence {
                    Normalized::of(slice, false).text
                } else {
                    slice.to_string()
                };
                (
                    holder.label.clone(),
                    text,
                    self.document_at(holder.range.start)
                        .and_then(|document| document.file.clone()),
                )
            }
            (None, Some((label, cited))) => {
                (label.clone(), cited.text.clone(), cited.source.clone())
            }
            (None, None) => (
                reference.label(),
                self.text[self.block_around(&marked)].to_string(),
                self.document_at(marked.start)
                    .and_then(|document| document.file.clone()),
            ),
        };
        Ok(CitedParagraph {
            paragraph,
            source,
            text,
            as_amended_by: None,
            marks: chosen
                .iter()
                .map(|occurrence| self.utf16_range(&occurrence.range))
                .collect(),
            words: Some(CitedWords {
                words: words.text.clone(),
                occurrence,
                passage: holder
                    .map(|holder| holder.label.clone())
                    .or_else(|| within.map(|(label, _)| label)),
            }),
        })
    }

    /// The quoted text of a passage, and its byte range in `text` (`None`
    /// for a passage cited `as amended`).
    fn resolve_passage(
        &self,
        reference: &CitationRef,
    ) -> Result<(CitedParagraph, Option<std::ops::Range<usize>>), String> {
        if let Some(by) = &reference.amended {
            return self
                .resolve_amended(reference, by.as_ref())
                .map(|cited| (cited, None));
        }
        let mut found = Vec::new();
        for document in self.documents_named(reference)? {
            if let Some(span) = self.passage_span(document, reference) {
                found.push((document, span?));
            }
        }
        match found.len() {
            1 => {
                let (document, (text, range)) = found.remove(0);
                if let Some((amendment, instruction, contained)) =
                    self.amendment_within(document, reference)
                {
                    let amending = self.amending_document(amendment);
                    let by = format!(
                        "{} § {}, nr. {}",
                        amending.identifier.as_deref().or(amending.binding.as_deref()).unwrap_or("the amending act"),
                        amendment.number,
                        instruction.number
                    );
                    return Err(if contained {
                        format!(
                            "contains {}, which {by} {} (quoted in this section); cite its parts",
                            instruction.target.label(),
                            instruction.change.verb()
                        )
                    } else {
                        format!(
                            "{by} (quoted in this section) {} this passage; cite `{} as amended`",
                            instruction.change.verb(),
                            reference.label()
                        )
                    });
                }
                Ok((
                    CitedParagraph {
                        paragraph: reference.label(),
                        source: document.file.clone(),
                        text,
                        as_amended_by: None,
                        marks: vec![self.utf16_range(&range)],
                        words: None,
                    },
                    Some(range),
                ))
            }
            0 => Err(format!(
                "{} does not appear in the quote of this section{}; the quote holds {}",
                reference.label(),
                reference
                    .source
                    .as_ref()
                    .map(|source| format!(" from `{source}`"))
                    .unwrap_or_default(),
                self.contents()
            )),
            _ => Err(format!(
                "{} appears in more than one quoted document of this section; name the document with `in <document>`, as in `{} in {}`",
                reference.label(),
                reference.label(),
                found
                    .iter()
                    .find_map(|(document, _)| document.binding.clone())
                    .unwrap_or_else(|| "<document>".to_string())
            )),
        }
    }

    fn amending_document(&self, amendment: &AmendingParagraph) -> &QuotedDocument {
        self.documents
            .iter()
            .find(|document| {
                document
                    .amendments
                    .iter()
                    .any(|candidate| std::ptr::eq(candidate, amendment))
            })
            .expect("an amendment belongs to a document")
    }

    /// Whether an instruction quoted in the section amends `reference`'s
    /// passage of `document` (`false`) or a part of it (`true`).
    fn amendment_within(
        &self,
        document: &QuotedDocument,
        reference: &CitationRef,
    ) -> Option<(&AmendingParagraph, &Instruction, bool)> {
        let identifier = document
            .identifier
            .as_deref()
            .and_then(|identifier| act_number_and_year(identifier, "nr."));
        for amending in &self.documents {
            if std::ptr::eq(amending, document) {
                continue;
            }
            for amendment in &amending.amendments {
                if let (Some(base), Some(identifier)) = (amendment.base, identifier) {
                    if base != identifier {
                        continue;
                    }
                }
                for instruction in &amendment.instructions {
                    if instruction.target.passage() == reference.passage() {
                        return Some((amendment, instruction, false));
                    }
                    if reference.contains(&instruction.target) {
                        return Some((amendment, instruction, true));
                    }
                }
            }
        }
        None
    }

    fn resolve_amended(
        &self,
        reference: &CitationRef,
        by: Option<&AmendedBy>,
    ) -> Result<CitedParagraph, String> {
        let mut candidates = Vec::new();
        for document in &self.documents {
            if let Some(by) = by {
                if document.binding.as_deref() != Some(by.document.as_str()) {
                    continue;
                }
            }
            for amendment in &document.amendments {
                if by.is_some_and(|by| by.paragraph != amendment.number) {
                    continue;
                }
                for instruction in &amendment.instructions {
                    if by.is_some_and(|by| {
                        by.instruction
                            .is_some_and(|number| number != instruction.number)
                    }) {
                        continue;
                    }
                    if instruction.target.passage() == reference.passage() {
                        candidates.push((document, amendment, instruction));
                    }
                }
            }
        }
        let label = reference.label();
        let (amending, amendment, instruction) = match candidates.len() {
            1 => candidates[0],
            0 => {
                return Err(format!(
                    "{label} as amended: no instruction quoted in this section amends {label}; quote the amending act's instruction (`N. {label}, affattes således:`) under its amending paragraph line (`§ N I <act>, jf. lovbekendtgørelse nr. ..., foretages følgende ændringer:`)"
                ))
            }
            _ => {
                return Err(format!(
                    "{label} is amended by more than one quoted instruction ({}); name the one you mean, as in `{label} as amended by {} § {}, nr. {}`",
                    candidates
                        .iter()
                        .map(|(document, amendment, instruction)| format!(
                            "{} § {}, nr. {}",
                            document.binding.as_deref().unwrap_or("?"),
                            amendment.number,
                            instruction.number
                        ))
                        .collect::<Vec<_>>()
                        .join(", "),
                    candidates[0].0.binding.as_deref().unwrap_or("<document>"),
                    candidates[0].1.number,
                    candidates[0].2.number
                ))
            }
        };
        let amending_name = amending
            .identifier
            .clone()
            .or_else(|| amending.binding.clone())
            .unwrap_or_else(|| "the amending act".to_string());
        // The base: the other quoted document holding the passage's paragraph.
        let base = self.documents.iter().find(|document| {
            !std::ptr::eq(*document, amending)
                && document
                    .paragraphs
                    .iter()
                    .any(|paragraph| paragraph.number == reference.section)
        });
        if let (Some(base), Some(amended_base)) = (base, amendment.base) {
            if let Some(identifier) = base
                .identifier
                .as_deref()
                .and_then(|identifier| act_number_and_year(identifier, "nr."))
            {
                if identifier != amended_base {
                    return Err(format!(
                        "{label} as amended: {amending_name} § {} amends lovbekendtgørelse nr. {} of {}, but § {} is quoted from `{}` ({})",
                        amendment.number,
                        amended_base.0,
                        amended_base.1,
                        reference.section,
                        base.binding.as_deref().unwrap_or("?"),
                        base.identifier.as_deref().unwrap_or_default()
                    ));
                }
            }
        }
        let text = match &instruction.change {
            Change::Repealed => {
                return Err(format!(
                    "{label} as amended: {amending_name} § {}, nr. {} repeals it; a repealed passage cannot be cited",
                    amendment.number, instruction.number
                ))
            }
            Change::Reworded(lines) => self.text(lines),
            Change::Replaced { from, to } => {
                let Some(base_text) = base.and_then(|base| {
                    self.passage_text(
                        base,
                        &CitationRef {
                            amended: None,
                            source: None,
                            ..reference.clone()
                        },
                    )
                }) else {
                    return Err(format!(
                        "{label} as amended: the instruction changes a passage of the base act; quote {label} from the act it amends in this section"
                    ));
                };
                let base_text = crate::annotations::normalise_quoted_text(&base_text?);
                let from = crate::annotations::normalise_quoted_text(from);
                if base_text.matches(&from).count() != 1 {
                    return Err(format!(
                        "{label} as amended: »{from}« must occur exactly once in the quoted passage, which reads »{base_text}«"
                    ));
                }
                base_text.replacen(&from, to, 1)
            }
        };
        Ok(CitedParagraph {
            paragraph: label,
            source: base.and_then(|base| base.file.clone()),
            text,
            as_amended_by: Some(CitedAmendment {
                document: amending.binding.clone().unwrap_or_default(),
                file: amending.file.clone(),
                identifier: amending.identifier.clone(),
                paragraph: format!("§ {}, nr. {}", amendment.number, instruction.number),
                instruction: instruction.line.clone(),
            }),
            marks: Vec::new(),
            words: None,
        })
    }

    /// The base passages an instruction quoted in the section amends, with
    /// the instruction: `(paragraph, amendment)`.
    pub(crate) fn superseded(&self) -> Vec<(String, CitedAmendment)> {
        let mut superseded = Vec::new();
        for amending in &self.documents {
            for amendment in &amending.amendments {
                for instruction in &amendment.instructions {
                    let quoted = self.documents.iter().any(|document| {
                        !std::ptr::eq(document, amending)
                            && Self::passage_lines(
                                document,
                                &CitationRef {
                                    sentence: None,
                                    ..instruction.target.clone()
                                },
                            )
                            .is_some()
                    });
                    if !quoted {
                        continue;
                    }
                    superseded.push((
                        instruction.target.label(),
                        CitedAmendment {
                            document: amending.binding.clone().unwrap_or_default(),
                            file: amending.file.clone(),
                            identifier: amending.identifier.clone(),
                            paragraph: format!(
                                "§ {}, nr. {}",
                                amendment.number, instruction.number
                            ),
                            instruction: instruction.line.clone(),
                        },
                    ));
                }
            }
        }
        superseded
    }
}

/// The quote of a section, its documents resolved by `documents`.
pub(crate) fn section_quote(section: &crate::annotations::Section, documents: &Documents) -> Quote {
    let parts: Vec<QuotePart<'_>> = section
        .quotes
        .iter()
        .map(|quote| QuotePart {
            document: Some(&quote.document),
            file: documents.file(&quote.document).ok(),
            identifier: documents.field(&quote.document, "identifier"),
            text: &quote.text,
        })
        .collect();
    Quote::from_parts(&parts)
}

/// One `@ cite(...)` and the item it cites for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ClauseCitation {
    /// The line of the citation.
    pub(crate) comment_line: usize,
    /// The line of the rule clause, member, function, data type or binding
    /// it precedes.
    pub(crate) clause_line: usize,
    /// `rule`, `exception`, `member`, `function`, `type` or `binding`.
    pub(crate) kind: &'static str,
    /// The item's name: the rule's for a clause or exception.
    pub(crate) name: String,
    /// An exception's label.
    pub(crate) exception: Option<String>,
    /// The section around the clause.
    pub(crate) section: String,
    pub(crate) paragraphs: Vec<CitedParagraph>,
}

/// The citations of one source file and the errors among them, by line.
#[derive(Debug, Default)]
pub(crate) struct FileCitations {
    pub(crate) by_clause_line: BTreeMap<usize, ClauseCitation>,
    pub(crate) errors: Vec<(usize, String)>,
}

/// Read and check every citation of a file's annotations.
pub(crate) fn file_citations_from(
    annotations: &Annotations,
    documents: &Documents,
) -> FileCitations {
    let mut result = FileCitations::default();
    let mut quotes: BTreeMap<&str, Quote> = BTreeMap::new();
    for citation in &annotations.citations {
        let line = citation.line;
        let mut fail = |message: String| result.errors.push((line, message));
        let references = match parse_citation(&citation.text) {
            Ok(references) => references,
            Err(message) => {
                fail(message);
                continue;
            }
        };
        // Passages are compared by label here; words, which only their
        // occurrences place, after they are resolved.
        let mut overlapping = false;
        for (index, reference) in references.iter().enumerate() {
            let (Some(passage), None) = (&reference.passage, &reference.words) else {
                continue;
            };
            for other_reference in &references[index + 1..] {
                let (Some(other), None) = (&other_reference.passage, &other_reference.words) else {
                    continue;
                };
                if passage.source != other.source {
                    continue;
                }
                let (whole, part) = if passage.contains(other) {
                    (passage, other)
                } else if other.contains(passage) {
                    (other, passage)
                } else if passage.passage() == other.passage() {
                    fail(format!(
                        "citation `{}` names {} twice",
                        citation.text,
                        passage.label()
                    ));
                    overlapping = true;
                    continue;
                } else {
                    continue;
                };
                fail(format!(
                    "citation `{}`: `{}` already contains `{}`; cite `{}` or its parts",
                    citation.text,
                    whole.label(),
                    part.label(),
                    whole.label()
                ));
                overlapping = true;
            }
        }
        if overlapping {
            continue;
        }
        let Some(section_name) = &citation.section else {
            fail(format!(
                "citation `{}` is outside a law section; cite inside `@ section <name> {{ ... }}`",
                citation.text
            ));
            continue;
        };
        let Some(section) = annotations.section(section_name) else {
            continue;
        };
        if section.quotes.is_empty() {
            fail(format!(
                "citation `{}` is in section `{section_name}`, which quotes no document; add `@ quote(<document>)` with the passage",
                citation.text
            ));
            continue;
        }
        let quote = quotes
            .entry(section_name.as_str())
            .or_insert_with(|| section_quote(section, documents));
        let term = matches!(citation.kind, "type" | "binding");
        let mut paragraphs = Vec::new();
        let mut failed = false;
        for reference in &references {
            match quote.resolve_reference(reference, term) {
                Ok(paragraph) => paragraphs.push(paragraph),
                Err(message) => {
                    failed = true;
                    fail(format!(
                        "citation `{}`: {} (section `{section_name}`)",
                        reference.label(),
                        message
                    ));
                }
            }
        }
        if failed {
            continue;
        }
        // No marked text is cited twice: a passage already holds the words
        // inside it, and two references may not mark the same words.
        for (index, cited) in paragraphs.iter().enumerate() {
            for (other_index, other) in paragraphs.iter().enumerate().skip(index + 1) {
                if cited.words.is_none() && other.words.is_none() {
                    continue;
                }
                let overlaps = cited.marks.iter().any(|mark| {
                    other
                        .marks
                        .iter()
                        .any(|theirs| mark.start < theirs.end && theirs.start < mark.end)
                });
                if !overlaps {
                    continue;
                }
                let (label, other_label) =
                    (references[index].label(), references[other_index].label());
                let whole = match (&cited.words, &other.words) {
                    (None, _) => Some((&label, &other_label)),
                    (_, None) => Some((&other_label, &label)),
                    _ => None,
                };
                fail(match whole {
                    Some((whole, part)) => format!(
                        "citation `{}`: `{whole}` already contains `{part}`; cite `{whole}` or its parts",
                        citation.text
                    ),
                    None => format!(
                        "citation `{}`: `{label}` and `{other_label}` mark the same words; cite them once",
                        citation.text
                    ),
                });
                failed = true;
            }
        }
        if failed {
            continue;
        }
        result.by_clause_line.insert(
            citation.clause_line,
            ClauseCitation {
                comment_line: line,
                clause_line: citation.clause_line,
                kind: citation.kind,
                name: citation.name.clone(),
                exception: citation.exception.clone(),
                section: section_name.clone(),
                paragraphs,
            },
        );
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    const CEILING: &str = "# SourceInfo(file: String, identifier: String)
# impl Document for SourceInfo {}
# TaxMeta(a) = Source(value: a) | Guidance(value: a)
= law = SourceInfo(file = \"sources/01-aktiesparekontoloven.txt\", identifier = \"Aktiesparekontoloven, LBK nr. 281 af 13/03/2025\")
= guide = SourceInfo(file = \"sources/08-DJV.md\", identifier = \"DJV\")

@ section ask_ceiling {

@ quote(Source(value = law))
----
§ 9. Personer, der er fuldt skattepligtige, kan foretage indskud,
jf. dog stk. 2.

Værdien opgøres pr. 31. december.

Stk. 2. Der kan uanset bestemmelsen i stk. 1 foretages indskud.

Stk. 3. Foretages indskud i strid med stk. 1, skal det overskydende beløb
udloddes. Endvidere skal der betales en afgift på 3 pct. p.a. af det
overskydende beløb. 1. og 2. pkt. gælder dog ikke for indskud som nævnt i § 13,
stk. 2, 3. pkt.
----

@ quote(Guidance(value = guide))
----
Endvidere skal der betales en afgift på 3 pct. p.a.
----

-- The levy.
@ cite(§ 9, stk. 3)
-- A comment between.
| excess_levy_ore(days: Int) -> days * 3
@ cite(§ 9, stk. 4)
| other(days: Int) -> days

}
";

    fn citations_of(source: &str) -> FileCitations {
        let stmts = Parser::new(Lexer::new(source).tokenize(), source)
            .parse_program()
            .expect("the test model parses");
        let documents = Documents::collect(source, &stmts, None);
        file_citations_from(&crate::annotations::read(source), &documents)
    }

    #[test]
    fn a_citation_resolves_to_the_quoted_paragraph() {
        let citations = citations_of(CEILING);
        let cited = &citations.by_clause_line[&32];
        assert_eq!(cited.section, "ask_ceiling");
        assert_eq!(cited.paragraphs[0].paragraph, "§ 9, stk. 3");
        assert_eq!(
            cited.paragraphs[0].source.as_deref(),
            Some("sources/01-aktiesparekontoloven.txt")
        );
        assert!(cited.paragraphs[0]
            .text
            .starts_with("Stk. 3. Foretages indskud"));
        assert!(cited.paragraphs[0].text.ends_with("stk. 2, 3. pkt."));
    }

    #[test]
    fn a_paragraph_missing_from_the_quote_is_rejected() {
        let citations = citations_of(CEILING);
        assert_eq!(citations.errors.len(), 1, "{:?}", citations.errors);
        let (line, message) = &citations.errors[0];
        assert_eq!(*line, 33);
        assert!(
            message.contains("§ 9, stk. 4 does not appear in the quote")
                && message.contains("§ 9, stk. 1, 2, 3"),
            "{message}"
        );
    }

    #[test]
    fn sentences_are_split_after_a_full_stop_and_a_capital() {
        let source = CEILING.replace("@ cite(§ 9, stk. 4)", "@ cite(§ 9, stk. 3, 2. pkt.)");
        let citations = citations_of(&source);
        assert!(citations.errors.is_empty(), "{:?}", citations.errors);
        assert_eq!(
            citations.by_clause_line[&34].paragraphs[0].text,
            "Endvidere skal der betales en afgift på 3 pct. p.a. af det overskydende beløb."
        );
        let missing = CEILING.replace("@ cite(§ 9, stk. 4)", "@ cite(§ 9, stk. 3, 4. pkt.)");
        let errors = citations_of(&missing).errors;
        assert!(errors[0].1.contains("has 3 sentence(s)"), "{errors:?}");
        assert!(
            errors[0].1.contains("1. pkt. »Foretages indskud"),
            "{errors:?}"
        );
    }

    #[test]
    fn a_paragraph_and_a_part_of_it_are_not_cited_together() {
        let source = CEILING.replace("@ cite(§ 9, stk. 4)", "@ cite(§ 9; § 9, stk. 2)");
        let errors = citations_of(&source).errors;
        assert!(
            errors[0]
                .1
                .contains("`§ 9` already contains `§ 9, stk. 2`; cite `§ 9` or its parts"),
            "{errors:?}"
        );
        let siblings = CEILING.replace("@ cite(§ 9, stk. 4)", "@ cite(§ 9, stk. 1; § 9, stk. 2)");
        assert!(citations_of(&siblings).errors.is_empty());
    }

    #[test]
    fn containment_follows_the_paragraph_structure() {
        let cite = |text: &str| parse_citation(text).unwrap().remove(0);
        let contains = |whole: &str, part: &str| contains_passage(&cite(whole), &cite(part));
        assert!(!contains("§ 5, nr. 2", "§ 5, nr. 3"));
        assert!(!contains("§ 5, stk. 2", "§ 5, nr. 3"));
        assert!(!contains("§ 5, 1. pkt.", "§ 5, 2. pkt."));
        assert!(contains("§ 5", "§ 5, nr. 3"));
        assert!(contains("§ 5, stk. 1", "§ 5, nr. 3"));
        assert!(contains("§ 5, stk. 2", "§ 5, stk. 2, nr. 1"));
        assert!(contains("§ 8 a", "§ 8 A, stk. 1, 1. pkt."));
        assert!(!contains("§ 5", "§ 5"));
    }

    #[test]
    fn whole_paragraphs_items_and_documents() {
        let a = "§ 11. Første.\n\nStk. 2. Herunder:\n1) Værdien.\n2) Negativ\nskat.\n3) Skat.";
        let b = "§ 1. Begæres.\n\n§ 16 A. Udbytte.";
        let quote = Quote::from_parts(&[
            QuotePart {
                document: Some("a"),
                file: Some("sources/a.txt".to_string()),
                identifier: None,
                text: a,
            },
            QuotePart {
                document: Some("b"),
                file: Some("sources/b.txt".to_string()),
                identifier: None,
                text: b,
            },
        ]);
        let item = parse_citation("§ 11, stk. 2, nr. 2").unwrap();
        assert_eq!(quote.resolve(&item[0]).unwrap().text, "2) Negativ\nskat.");
        let whole = parse_citation("§ 11").unwrap();
        assert_eq!(quote.resolve(&whole[0]).unwrap().text, a);
        let other = parse_citation("§ 1 in b; §16A").unwrap();
        assert_eq!(quote.resolve(&other[0]).unwrap().text, "§ 1. Begæres.");
        assert_eq!(other[1].label(), "§ 16 A");
        assert_eq!(quote.resolve(&other[1]).unwrap().text, "§ 16 A. Udbytte.");
        assert!(quote
            .resolve(&parse_citation("§ 1 in a").unwrap()[0])
            .is_err());
        assert!(parse_citation("§ 1 in sources/b.txt")
            .unwrap_err()
            .contains("name the document's binding"));
    }

    const AMENDED: &str = "§ 4 I personskatteloven, jf. lovbekendtgørelse nr. 1284 af 14. juni 2021, som ændret senest ved § 1 i lov nr. 482 af 22. maj 2024, foretages følgende ændringer:

1. § 8 a, stk. 1, 1. pkt., affattes således:

Skat af aktieindkomst, der ikke overstiger et grundbeløb på 51.500 kr.
(2010-niveau), beregnes som en endelig skat på 27 pct.

2. I § 8 a, stk. 2, 1. pkt., ændres »42 pct.« til: »43 pct.«

3. § 8 a, stk. 3, ophæves.";

    const BASE: &str =
        "§ 8 a. Skat af aktieindkomst, der ikke overstiger et grundbeløb på 48.300 kr.
(2010-niveau), beregnes som en endelig skat på 27 pct., jf. dog stk. 2. Andet punktum.

Stk. 2. Skat af aktieindkomst, der overstiger grundbeløbet, beregnes med 42 pct.

Stk. 3. Ophævet tekst.";

    fn amended_quote(base_identifier: &str) -> Quote {
        Quote::from_parts(&[
            QuotePart {
                document: Some("aendring"),
                file: Some("sources/04b.txt".to_string()),
                identifier: Some("LOV nr. 1691 af 30/12/2024".to_string()),
                text: AMENDED,
            },
            QuotePart {
                document: Some("psl"),
                file: Some("sources/04.txt".to_string()),
                identifier: Some(base_identifier.to_string()),
                text: BASE,
            },
        ])
    }

    #[test]
    fn a_passage_cited_as_amended_reads_the_instruction() {
        let quote = amended_quote("Personskatteloven, LBK nr. 1284 af 14/06/2021");
        let reworded = quote
            .resolve(&parse_citation("§ 8 a, stk. 1, 1. pkt. as amended").unwrap()[0])
            .unwrap();
        assert!(reworded.text.contains("51.500 kr."), "{}", reworded.text);
        assert_eq!(reworded.source.as_deref(), Some("sources/04.txt"));
        let by = reworded.as_amended_by.unwrap();
        assert_eq!(by.paragraph, "§ 4, nr. 1");
        assert_eq!(
            by.instruction,
            "1. § 8 a, stk. 1, 1. pkt., affattes således:"
        );
        let replaced = quote
            .resolve(
                &parse_citation("§ 8 a, stk. 2, 1. pkt. as amended by aendring § 4, nr. 2")
                    .unwrap()[0],
            )
            .unwrap();
        assert!(
            replaced.text.ends_with("beregnes med 43 pct."),
            "{}",
            replaced.text
        );
        let repealed = quote
            .resolve(&parse_citation("§ 8 a, stk. 3 as amended").unwrap()[0])
            .unwrap_err();
        assert!(repealed.contains("repeals it"), "{repealed}");
    }

    #[test]
    fn an_amended_passage_is_not_cited_plainly() {
        let quote = amended_quote("Personskatteloven, LBK nr. 1284 af 14/06/2021");
        let plain = quote
            .resolve(&parse_citation("§ 8 a, stk. 1, 1. pkt.").unwrap()[0])
            .unwrap_err();
        assert!(
            plain.contains("LOV nr. 1691 af 30/12/2024 § 4, nr. 1 (quoted in this section) rewords this passage; cite `§ 8 A, stk. 1, 1. pkt. as amended`"),
            "{plain}"
        );
        let container = quote
            .resolve(&parse_citation("§ 8 a, stk. 1").unwrap()[0])
            .unwrap_err();
        assert!(
            container.contains("contains § 8 A, stk. 1, 1. pkt."),
            "{container}"
        );
        assert!(quote
            .resolve(&parse_citation("§ 8 a, stk. 1, 2. pkt.").unwrap()[0])
            .is_ok());
    }

    #[test]
    fn an_amended_citation_needs_its_instruction_and_base() {
        let quote = amended_quote("Personskatteloven, LBK nr. 1284 af 14/06/2021");
        let missing = quote
            .resolve(&parse_citation("§ 8 a, stk. 4, 1. pkt. as amended").unwrap()[0])
            .unwrap_err();
        assert!(
            missing.contains("no instruction quoted in this section amends"),
            "{missing}"
        );
        let other_act = amended_quote("Kildeskatteloven, LBK nr. 460 af 01/04/2024");
        let mismatch = other_act
            .resolve(&parse_citation("§ 8 a, stk. 1, 1. pkt. as amended").unwrap()[0])
            .unwrap_err();
        assert!(
            mismatch.contains("amends lovbekendtgørelse nr. 1284 of 2021"),
            "{mismatch}"
        );
        assert_eq!(quote.superseded().len(), 3);
    }

    #[test]
    fn malformed_and_misplaced_citations_are_rejected() {
        assert!(parse_citation("stk. 3").is_err());
        assert!(parse_citation("§ 9;").is_err());
        assert!(parse_citation("§ 9, pkt. 2").is_err());
        let outside = "@ cite(§ 9)\n| f(x: Int) -> x\n";
        assert!(citations_of(outside).errors[0]
            .1
            .contains("outside a law section"));
    }

    /// Grundloven § 29, quoted with line breaks inside sentences.
    const PAR29: &str = "# SourceInfo(file: String)
# impl Document for SourceInfo {}
= grundloven = SourceInfo(file = \"sources/grundloven.txt\")

@ section grundlov_par29 {

@ quote(grundloven)
----
§ 29. Valgret til folketinget har enhver, der har dansk indfødsret, har fast
bopæl i riget og har nået den i stk. 2 omhandlede valgretsalder, medmindre
vedkommende er umyndiggjort. Det bestemmes ved lov, i hvilket omfang straf og
understøttelse, der efter lovgivningen betragtes som fattighjælp, medfører tab
af valgret.

Stk. 2. Valgretsalderen er den, der er fastsat ved folkeafstemning i henhold
til lov af 25. marts 1953. Ændring af den til enhver tid gældende
valgretsalder kan ske ved lov. Et af folketinget vedtaget forslag til sådan
lov får dog kun gyldighed, når bestemmelsen om ændring af valgretsalderen ved
folkeafstemning i henhold til § 42, stk. 5, er godkendt.
----

@ cite(CITE)
ITEM

}
";

    /// § 29 with `CITE` on the item `ITEM`.
    fn par29(cite: &str, item: &str) -> String {
        PAR29.replace("CITE", cite).replace("ITEM", item)
    }

    const CLAUSE: &str = "| valgret(alder: Int) -> alder >= 18";

    /// The one citation of `source`, or its errors.
    fn cited(source: &str) -> Result<ClauseCitation, Vec<String>> {
        let citations = citations_of(source);
        if !citations.errors.is_empty() {
            return Err(citations
                .errors
                .into_iter()
                .map(|(_, message)| message)
                .collect());
        }
        Ok(citations
            .by_clause_line
            .into_values()
            .next()
            .expect("a citation"))
    }

    /// The section text of the first section of `source`.
    fn section_text(source: &str) -> String {
        let stmts = Parser::new(Lexer::new(source).tokenize(), source)
            .parse_program()
            .expect("the test model parses");
        let documents = Documents::collect(source, &stmts, None);
        let annotations = crate::annotations::read(source);
        section_quote(&annotations.sections[0], &documents).text
    }

    /// `text[range]`, the range in UTF-16 code units as JavaScript slices.
    fn utf16_slice(text: &str, range: &std::ops::Range<usize>) -> String {
        let units: Vec<u16> = text.encode_utf16().collect();
        String::from_utf16(&units[range.clone()]).unwrap()
    }

    #[test]
    fn words_that_occur_once_mark_their_place_in_the_smallest_passage() {
        let source = par29("\"medmindre vedkommende er umyndiggjort\"", CLAUSE);
        let citation = cited(&source).unwrap();
        let words = &citation.paragraphs[0];
        assert_eq!(words.paragraph, "§ 29, stk. 1, 1. pkt.");
        assert!(
            words.text.starts_with("Valgret til folketinget"),
            "{}",
            words.text
        );
        assert!(words.text.ends_with("er umyndiggjort."), "{}", words.text);
        let cited_words = words.words.as_ref().unwrap();
        assert_eq!(cited_words.occurrence, Occurrence::Nth(1));
        assert_eq!(
            cited_words.passage.as_deref(),
            Some("§ 29, stk. 1, 1. pkt.")
        );
        // The words span a line break of the quote; the mark is the text as
        // quoted.
        let text = section_text(&source);
        assert_eq!(
            utf16_slice(&text, &words.marks[0]),
            "medmindre\nvedkommende er umyndiggjort"
        );
        assert_eq!(citation.kind, "rule");
        assert_eq!(citation.name, "valgret");
    }

    #[test]
    fn words_that_occur_more_than_once_need_their_occurrence() {
        let errors = cited(&par29("\"valgretsalder\"", CLAUSE)).unwrap_err();
        assert_eq!(errors.len(), 1, "{errors:?}");
        let message = &errors[0];
        assert!(
            message.starts_with(
                "citation `\"valgretsalder\"`: \"valgretsalder\" occurs 3 times in § 29: 1 \"…nået den i stk. 2 omhandlede valgretsalder, medmindre vedkommende er…\", 2 \"…den til enhver tid gældende valgretsalder kan ske ved lov. Et af…\", 3 \"…bestemmelsen om ændring af valgretsalderen ved folkeafstemning i…\""
            ),
            "{message}"
        );
        assert!(
            message.ends_with(
                "; add the occurrence, as in \"valgretsalder\", 2 (section `grundlov_par29`)"
            ),
            "{message}"
        );
    }

    #[test]
    fn an_occurrence_names_one_of_them() {
        let source = par29("\"valgretsalder\", 2", CLAUSE);
        let citation = cited(&source).unwrap();
        let words = &citation.paragraphs[0];
        assert_eq!(words.paragraph, "§ 29, stk. 2, 2. pkt.");
        assert_eq!(words.words.as_ref().unwrap().occurrence, Occurrence::Nth(2));
        let text = section_text(&source);
        let second = text.match_indices("valgretsalder").nth(1).unwrap().0;
        assert_eq!(
            words.marks,
            vec![
                text[..second].encode_utf16().count()
                    ..text[..second + "valgretsalder".len()]
                        .encode_utf16()
                        .count()
            ]
        );
        let beyond = cited(&par29("\"valgretsalder\", 4", CLAUSE)).unwrap_err();
        assert!(
            beyond[0]
                .contains("\"valgretsalder\" occurs 3 times in § 29, so there is no occurrence 4"),
            "{beyond:?}"
        );
        let once = cited(&par29("\"fattighjælp\", 2", CLAUSE)).unwrap_err();
        assert!(
            once[0].contains(
                "\"fattighjælp\" occurs once in § 29, stk. 1, 2. pkt., so there is no occurrence 2"
            ),
            "{once:?}"
        );
    }

    #[test]
    fn words_not_found_name_where_they_were_searched() {
        let anywhere = cited(&par29("\"tab af stemmeret\"", CLAUSE)).unwrap_err();
        assert_eq!(
            anywhere,
            vec!["citation `\"tab af stemmeret\"`: \"tab af stemmeret\" does not occur in the quote of this section (section `grundlov_par29`)"]
        );
        let in_passage = cited(&par29("§ 29, stk. 2, \"fattighjælp\"", CLAUSE)).unwrap_err();
        assert!(
            in_passage[0].contains("\"fattighjælp\" does not occur in § 29, stk. 2 (section"),
            "{in_passage:?}"
        );
        // Matching is case-sensitive.
        assert!(cited(&par29("\"Medmindre\"", CLAUSE)).is_err());
    }

    #[test]
    fn words_in_a_passage_are_searched_in_its_text() {
        let source = par29("§ 29, stk. 2, \"lov af 25. marts 1953\"", CLAUSE);
        let words = &cited(&source).unwrap().paragraphs[0];
        assert_eq!(words.paragraph, "§ 29, stk. 2, 1. pkt.");
        assert_eq!(
            utf16_slice(&section_text(&source), &words.marks[0]),
            "lov af 25. marts 1953"
        );
        // Counted in the passage: stk. 2 holds two of the three.
        let twice = cited(&par29("§ 29, stk. 2, \"valgretsalder\"", CLAUSE)).unwrap_err();
        assert!(
            twice[0].contains("\"valgretsalder\" occurs 2 times in § 29, stk. 2: 1 ")
                && twice[0].contains("as in § 29, stk. 2, \"valgretsalder\", 2"),
            "{twice:?}"
        );
        assert!(cited(&par29("§ 29, stk. 2, \"valgretsalder\", 2", CLAUSE)).is_ok());
    }

    #[test]
    fn a_passage_and_words_inside_it_are_not_cited_together() {
        let inside = cited(&par29(
            "§ 29, stk. 1; \"medmindre vedkommende er umyndiggjort\"",
            CLAUSE,
        ))
        .unwrap_err();
        assert!(
            inside[0].contains("`§ 29, stk. 1` already contains `\"medmindre vedkommende er umyndiggjort\"`; cite `§ 29, stk. 1` or its parts"),
            "{inside:?}"
        );
        let same = cited(&par29(
            "\"dansk indfødsret\"; § 29, \"dansk indfødsret\"",
            CLAUSE,
        ))
        .unwrap_err();
        assert!(
            same[0].contains("mark the same words; cite them once"),
            "{same:?}"
        );
        // Words outside the cited passage are a separate reference.
        assert!(cited(&par29("§ 29, stk. 2; \"dansk indfødsret\"", CLAUSE)).is_ok());
    }

    #[test]
    fn a_term_marks_every_occurrence() {
        let source = par29("\"valgretsalder\"", "# Valgretsalder(år: Int)");
        let citation = cited(&source).unwrap();
        assert_eq!(citation.kind, "type");
        let words = &citation.paragraphs[0];
        assert_eq!(words.words.as_ref().unwrap().occurrence, Occurrence::All);
        assert_eq!(words.paragraph, "§ 29");
        let text = section_text(&source);
        assert_eq!(words.marks.len(), 3);
        for mark in &words.marks {
            assert_eq!(utf16_slice(&text, mark), "valgretsalder");
        }
        // With an occurrence, a term marks that one.
        let binding = par29("\"valgretsalder\", 3", "= valgretsalder_ref = 18");
        let one = cited(&binding).unwrap();
        assert_eq!(one.kind, "binding");
        assert_eq!(one.paragraphs[0].paragraph, "§ 29, stk. 2, 3. pkt.");
    }

    #[test]
    fn offsets_count_utf16_code_units() {
        let source = par29("\"dansk indfødsret\"", CLAUSE);
        let text = section_text(&source);
        let mark = cited(&source).unwrap().paragraphs[0].marks[0].clone();
        let bytes = text.find("dansk indfødsret").unwrap();
        // `§` and `ø` are two bytes in UTF-8 and one code unit in UTF-16.
        assert_eq!(mark, bytes - 1..bytes - 1 + "dansk indfødsret".len() - 1);
        assert_eq!(utf16_slice(&text, &mark), "dansk indfødsret");
        // A character outside the Basic Multilingual Plane is two units.
        let quote = Quote::from_parts(&[QuotePart {
            document: Some("a"),
            file: None,
            identifier: None,
            text: "§ 1. 𝔄 æ.",
        }]);
        let æ = quote.text.find('æ').unwrap();
        assert_eq!(quote.utf16(æ), "[a]\n\n§ 1. 𝔄 ".encode_utf16().count());
    }

    #[test]
    fn the_passage_tree_follows_the_citation_parser() {
        let source = par29("§ 29", CLAUSE);
        let stmts = Parser::new(Lexer::new(&source).tokenize(), &source)
            .parse_program()
            .unwrap();
        let documents = Documents::collect(&source, &stmts, None);
        let quote = section_quote(&crate::annotations::read(&source).sections[0], &documents);
        assert!(quote
            .text
            .starts_with("[sources/grundloven.txt]\n\n§ 29. Valgret"));
        let labels = |passages: &[Passage]| {
            passages
                .iter()
                .map(|passage| passage.label.clone())
                .collect::<Vec<_>>()
        };
        let paragraph = &quote.passages[0];
        assert_eq!(paragraph.label, "§ 29");
        assert_eq!(paragraph.document.as_deref(), Some("grundloven"));
        assert_eq!(
            labels(&paragraph.passages),
            ["§ 29, stk. 1", "§ 29, stk. 2"]
        );
        assert_eq!(
            labels(&paragraph.passages[1].passages),
            [
                "§ 29, stk. 2, 1. pkt.",
                "§ 29, stk. 2, 2. pkt.",
                "§ 29, stk. 2, 3. pkt."
            ]
        );
        // Each passage is the text a citation of its label quotes.
        for passage in &paragraph.passages[1].passages {
            let reference = &parse_citation(&passage.label).unwrap()[0];
            assert_eq!(
                quote.resolve(reference).unwrap().text,
                Normalized::of(&quote.text[passage.range.clone()], false).text
            );
        }
        // A paragraph with one subsection lists its items without `stk.`.
        let items = Quote::from_parts(&[QuotePart {
            document: Some("a"),
            file: None,
            identifier: None,
            text: "§ 5. Som:\n1) Første.\n2) Anden. Mere.",
        }]);
        assert_eq!(
            labels(&items.passages[0].passages),
            ["§ 5, nr. 1", "§ 5, nr. 2"]
        );
        assert_eq!(
            labels(&items.passages[0].passages[1].passages),
            ["§ 5, nr. 2, 1. pkt.", "§ 5, nr. 2, 2. pkt."]
        );
    }

    #[test]
    fn a_first_subsection_label_after_the_paragraph_is_no_sentence() {
        let stk2 = "\n\nStk. 2. Valgretsalderen er den. Ændring kan ske ved lov.";
        // Retsinformation's layout puts `Stk. 1.` on the paragraph's line;
        // a model may also write it on a line of its own.
        for first in [
            "§ 29. Stk. 1. Valgret har enhver. Det bestemmes ved lov.",
            "§ 29.\nStk. 1. Valgret har enhver. Det bestemmes ved lov.",
        ] {
            let text = format!("{first}{stk2}");
            let quote = Quote::from_parts(&[QuotePart {
                document: Some("a"),
                file: None,
                identifier: None,
                text: &text,
            }]);
            let paragraph = &quote.passages[0];
            let labels: Vec<&str> = paragraph
                .passages
                .iter()
                .map(|passage| passage.label.as_str())
                .collect();
            assert_eq!(labels, ["§ 29, stk. 1", "§ 29, stk. 2"], "{first:?}");
            let sentences = &paragraph.passages[0].passages;
            assert_eq!(sentences.len(), 2, "{first:?}");
            assert_eq!(sentences[0].label, "§ 29, stk. 1, 1. pkt.");
            assert_eq!(
                &quote.text[sentences[0].range.clone()],
                "Valgret har enhver."
            );
            let reference = &parse_citation("§ 29, stk. 1, 1. pkt.").unwrap()[0];
            assert_eq!(
                quote.resolve(reference).unwrap().text,
                "Valgret har enhver."
            );
        }
    }

    #[test]
    fn words_are_string_literals() {
        let references = parse_citation("\"a; b\"; § 9, \"say \\\"x\\\"\", 2").unwrap();
        assert_eq!(references.len(), 2);
        assert_eq!(references[0].words.as_ref().unwrap().text, "a; b");
        assert_eq!(references[1].label(), "§ 9, \"say \\\"x\\\"\", 2");
        let error = |text: &str| parse_citation(text).unwrap_err();
        assert!(error("\"x\", 0").contains("the occurrence after the words is a positive integer"));
        assert!(error("\"x\" 2").contains("is not a reference"));
        assert!(error("\"x").contains("have no closing"));
        assert!(error("\"\"").contains("the words are empty"));
        assert!(error("\"\\q\"").contains("unknown string escape"));
        assert!(error("§ 8 a, stk. 1 as amended, \"x\"").contains("without words"));
    }

    #[test]
    fn words_compare_as_the_quote_check_compares_text() {
        let quote = Quote::from_parts(&[QuotePart {
            document: Some("a"),
            file: None,
            identifier: None,
            text: "§ 1. Et  ord\u{a0}med blød\u{ad}bin-\nde streg.",
        }]);
        let reference = &parse_citation("\"ord med blødbin- de\"").unwrap()[0];
        let cited = quote.resolve(reference).unwrap();
        let units: Vec<u16> = quote.text.encode_utf16().collect();
        assert_eq!(
            String::from_utf16(&units[cited.marks[0].clone()]).unwrap(),
            "ord\u{a0}med blød\u{ad}bin-\nde"
        );
        for text in ["a\u{a0} \u{ad} b", " x\u{200d}y\n", "§ 1.\u{a0}"] {
            assert_eq!(
                Normalized::of(text, true).text,
                crate::annotations::normalise_quoted_text(text)
            );
        }
    }
}
