//! The codes of the messages this server words for a person. A message travels as a
//! code, named values, and an English sentence for whoever does not know the code;
//! the console words it in the operator's language under `server.<code>` of its
//! `solution` locale. See ADR-076.
//!
//! A value never holds words to translate: words among the values are a
//! [`Message`] of their own, and where a sentence differs by more than a name or a
//! number, it is another code.

use std::fmt;

use serde::Serialize;
use serde_json::{Value, json};
use utoipa::openapi::schema::{ObjectBuilder, Type};
use utoipa::openapi::{RefOr, Schema};

use crate::entities::gate_catalog::detail_codes;

/// A live solution has no assembled world pack to run.
pub const LIVE_NEEDS_WORLD_PACK: &str = "live_needs_world_pack";
/// A rollback has no recorded pack to bring back.
pub const ROLLBACK_PACK_MISSING: &str = "rollback_pack_missing";
/// The recorded pack does not read, or does not match its hash.
pub const ROLLBACK_PACK_MISMATCH: &str = "rollback_pack_mismatch";
/// The solution changed while the promotion was judged.
pub const CHANGED_WHILE_PROMOTING: &str = "changed_while_promoting";
/// A solution out of draft keeps its simulation scenarios as they are. Params:
/// `solution`.
pub const SIMULATION_NOT_DRAFT: &str = "simulation_not_draft";
/// A simulation start with neither simulator chosen.
pub const SIMULATORS_MISSING: &str = "solution.simulators_missing";
/// A simulation start with no order simulator chosen.
pub const ORDER_SIMULATOR_MISSING: &str = "solution.order_simulator_missing";
/// A simulation start with no robot simulator chosen.
pub const ROBOT_SIMULATOR_MISSING: &str = "solution.robot_simulator_missing";

/// Every code above: the ones an error answers with.
pub const ERRORS: &[&str] = &[
    LIVE_NEEDS_WORLD_PACK,
    ROLLBACK_PACK_MISSING,
    ROLLBACK_PACK_MISMATCH,
    CHANGED_WHILE_PROMOTING,
    SIMULATION_NOT_DRAFT,
    SIMULATORS_MISSING,
    ORDER_SIMULATOR_MISSING,
    ROBOT_SIMULATOR_MISSING,
];

/// A message: its code, the values it names and its English sentence. A verdict
/// takes one as its reason; among another message's values it is worded the same
/// way and set inside that message, `text` standing in for an unknown code.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Message {
    pub code: &'static str,
    pub params: Value,
    pub text: String,
}

impl Message {
    #[must_use]
    pub fn new(code: &'static str, params: Value, text: impl Into<String>) -> Self {
        Self {
            code,
            params,
            text: text.into(),
        }
    }
}

impl fmt::Display for Message {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

/// An entry of a list a message names: a name or other text no language changes,
/// or a message of its own where the entry says it in words.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Item {
    Name(String),
    Message(Message),
}

impl fmt::Display for Item {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Name(name) => f.write_str(name),
            Self::Message(message) => message.fmt(f),
        }
    }
}

impl From<String> for Item {
    fn from(name: String) -> Self {
        Self::Name(name)
    }
}

impl From<&str> for Item {
    fn from(name: &str) -> Self {
        Self::Name(name.to_owned())
    }
}

impl From<Message> for Item {
    fn from(message: Message) -> Self {
        Self::Message(message)
    }
}

/// How many entries of a list a message names before it only counts the rest.
const IDS_SHOWN: usize = 5;

/// A list as a message carries it and as its English sentence reads it.
#[derive(Debug, Clone)]
pub struct Listed {
    /// The first entries, then the count of the rest where there are more.
    pub value: Vec<Item>,
    /// The same entries as an English run.
    pub text: String,
}

/// Cuts `items` to what a message names. The message's own `count` is the
/// caller's: always the whole number.
#[must_use]
pub fn listed<T: Clone + Into<Item>>(items: &[T]) -> Listed {
    let mut value: Vec<Item> = items
        .iter()
        .take(IDS_SHOWN)
        .cloned()
        .map(Into::into)
        .collect();
    if items.len() > IDS_SHOWN {
        let rest = items.len() - IDS_SHOWN;
        value.push(Item::Message(Message::new(
            detail_codes::AND_MORE,
            json!({ "count": rest }),
            format!("and {rest} more"),
        )));
    }
    let text = value
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    Listed { value, text }
}

/// Every code worded under `server.<code>`, exported as a schema. A code outside it
/// comes from the managed software a request was passed to, or is worded only by the
/// view that asks for it.
pub struct MessageCode;

impl utoipa::PartialSchema for MessageCode {
    fn schema() -> RefOr<Schema> {
        ObjectBuilder::new()
            .schema_type(Type::String)
            .description(Some(
                "The code of a message worded in the operator's language. See ADR-076.",
            ))
            .enum_values(Some(ERRORS.iter().chain(detail_codes::ALL).copied()))
            .into()
    }
}

impl utoipa::ToSchema for MessageCode {}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;

    /// Seed labels still written in Korean: the schema titles of the equipment
    /// kinds and the power choices of the robot models.
    const EXEMPT: [&str; 2] = ["entities/equipment_kinds.rs", "entities/robot_models.rs"];

    /// What this server words for a person is a code and an English sentence, so
    /// no Korean stands in its code outside comments and tests.
    #[test]
    fn production_code_holds_no_korean() {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        rust_files(&src, &mut files);
        let mut test_modules = Vec::new();
        let mut found = Vec::new();
        for file in &files {
            let text = std::fs::read_to_string(file).expect("source");
            let (code, modules) = production_code(&text);
            let dir = file.parent().expect("a file has a directory");
            test_modules.extend(modules.iter().map(|name| dir.join(format!("{name}.rs"))));
            let name = file
                .strip_prefix(&src)
                .expect("under src")
                .to_string_lossy()
                .replace('\\', "/");
            if EXEMPT.contains(&name.as_str()) {
                continue;
            }
            for (number, line) in code.lines().enumerate() {
                if line.chars().any(is_korean) {
                    let at = format!("{name}:{} {}", number + 1, line.trim());
                    found.push((file.clone(), at));
                }
            }
        }
        let found: Vec<String> = found
            .into_iter()
            .filter(|(file, _)| !test_modules.contains(file))
            .map(|(_, line)| line)
            .collect();
        assert!(
            found.is_empty(),
            "{} line(s) of Korean in production code:\n{}",
            found.len(),
            found.join("\n")
        );
    }

    #[test]
    fn the_scan_reads_strings_and_leaves_comments_and_tests_out() {
        let source = [
            "// 주석",
            "/* 블록 /* 중첩 */ */",
            "const A: &str = \"가 // {\";",
            "#[cfg(test)]",
            "mod tests;",
            "#[cfg(test)]",
            "mod inline { const B: char = '{'; const C: &str = \"나}\"; }",
            "const D: &str = r#\"다\"#;",
        ]
        .join("\n");
        let (code, modules) = production_code(&source);
        let korean: String = code.chars().filter(|c| is_korean(*c)).collect();
        assert_eq!(korean, "가다");
        assert_eq!(modules, ["tests"]);
    }

    fn is_korean(c: char) -> bool {
        matches!(c, '\u{1100}'..='\u{11FF}' | '\u{3130}'..='\u{318F}' | '\u{AC00}'..='\u{D7A3}')
    }

    fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("source directory") {
            let path = entry.expect("source entry").path();
            if path.is_dir() {
                rust_files(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }

    /// `src` with its comments and `#[cfg(test)]` items blanked, line numbers
    /// kept, and the names of the modules it declares for tests only.
    fn production_code(src: &str) -> (String, Vec<String>) {
        let chars: Vec<char> = src.chars().collect();
        // `code` keeps string literals; `shape` blanks them too, so a brace or a
        // semicolon inside one does not close an item.
        let mut code = chars.clone();
        let mut shape = chars.clone();
        let mut i = 0;
        while i < chars.len() {
            let (end, comment) = token(&chars, i);
            if comment {
                blank(&mut code[i..end]);
            }
            if end > i + 1 {
                blank(&mut shape[i..end]);
            }
            i = end;
        }
        let gate: Vec<char> = "#[cfg(test)]".chars().collect();
        let mut modules = Vec::new();
        for start in 0..shape.len() {
            if !shape[start..].starts_with(&gate) {
                continue;
            }
            let mut depth = 0;
            let mut end = start + gate.len();
            while end < shape.len() {
                match shape[end] {
                    '{' | '(' | '[' => depth += 1,
                    '}' | ')' | ']' => {
                        depth -= 1;
                        if depth == 0 && shape[end] == '}' {
                            break;
                        }
                    }
                    ';' if depth == 0 => {
                        let item: String = shape[start + gate.len()..end].iter().collect();
                        let mut words = item.split_whitespace().rev();
                        if let (Some(name), Some("mod")) = (words.next(), words.next()) {
                            modules.push(name.to_owned());
                        }
                        break;
                    }
                    _ => {}
                }
                end += 1;
            }
            let end = (end + 1).min(code.len());
            blank(&mut code[start..end]);
        }
        (code.into_iter().collect(), modules)
    }

    /// Where the token at `start` ends, and whether it is a comment: a comment,
    /// a string or char literal, or else the one char.
    fn token(chars: &[char], start: usize) -> (usize, bool) {
        let at = |i: usize| chars.get(i).copied().unwrap_or('\0');
        let hashes = chars[start + 1..].iter().take_while(|&&c| c == '#').count();
        let mut i = start + 1;
        let mut comment = false;
        if at(start) == 'r' && at(start + 1 + hashes) == '"' {
            i = start + hashes + 2;
            while i < chars.len() && !(at(i) == '"' && (1..=hashes).all(|n| at(i + n) == '#')) {
                i += 1;
            }
            i += hashes + 1;
        } else if at(start) == '"'
            || (at(start) == '\'' && (at(start + 1) == '\\' || at(start + 2) == '\''))
        {
            while i < chars.len() && at(i) != at(start) {
                i += if at(i) == '\\' { 2 } else { 1 };
            }
            i += 1;
        } else if at(start) == '/' && at(start + 1) == '/' {
            comment = true;
            while i < chars.len() && at(i) != '\n' {
                i += 1;
            }
        } else if at(start) == '/' && at(start + 1) == '*' {
            comment = true;
            let mut depth = 1;
            i = start + 2;
            while i < chars.len() && depth > 0 {
                if at(i) == '/' && at(i + 1) == '*' {
                    depth += 1;
                    i += 2;
                } else if at(i) == '*' && at(i + 1) == '/' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
        }
        (i.min(chars.len()), comment)
    }

    fn blank(chars: &mut [char]) {
        for c in chars {
            if *c != '\n' {
                *c = ' ';
            }
        }
    }

    #[test]
    fn a_long_list_names_its_first_entries_and_counts_the_rest() {
        let short = listed(&["a", "b", "c", "d", "e"]);
        assert_eq!(json!(short.value), json!(["a", "b", "c", "d", "e"]));
        let long = listed(&["a", "b", "c", "d", "e", "f", "g"]);
        assert_eq!(long.text, "a, b, c, d, e, and 2 more");
        assert_eq!(
            json!(long.value),
            json!(["a", "b", "c", "d", "e",
                { "code": "gate.and_more", "params": { "count": 2 }, "text": "and 2 more" }])
        );
    }

    #[test]
    fn every_error_code_is_worded_in_every_language() {
        for (lang, locale) in [
            (
                "ko",
                include_str!("../../../client/src/locales/ko/solution.json"),
            ),
            (
                "en",
                include_str!("../../../client/src/locales/en/solution.json"),
            ),
            (
                "zh",
                include_str!("../../../client/src/locales/zh/solution.json"),
            ),
        ] {
            let locale: serde_json::Value = serde_json::from_str(locale).expect("locale json");
            for code in ERRORS {
                let worded = code
                    .split('.')
                    .try_fold(&locale["server"], |node, part| node.get(part))
                    .and_then(serde_json::Value::as_str);
                assert!(worded.is_some(), "{lang}: server.{code}");
            }
        }
    }
}
