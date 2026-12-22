//! Snippet files in VS Code's JSON format: `<language>.json` for one
//! language, `global.json` for every one, and `*.code-snippets`, whose
//! entries name their languages in `scope`.

use std::path::Path;
use std::sync::Arc;

use jsonc_parser::ast::{Object, Value};
use jsonc_parser::common::Ranged;
use jsonc_parser::{CollectOptions, ParseOptions, parse_to_ast};

use crate::error::{ConfigError, line_of};

const LANGUAGE_EXTENSION: &str = "json";
const SCOPED_EXTENSION: &str = "code-snippets";
const GLOBAL: &str = "global";

/// One snippet of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snippet {
    /// What is typed to find it; never empty.
    pub prefixes: Vec<String>,
    /// Snippet syntax, its lines joined with `\n`.
    pub body: String,
    /// Its `description`, else its name in the file.
    pub description: String,
    /// The names of the languages it is for; empty for every one.
    pub languages: Vec<String>,
}

impl Snippet {
    /// Whether it is for a document of `language`, `None` for one of no
    /// language.
    #[must_use]
    pub fn is_for(&self, language: Option<&str>) -> bool {
        self.languages.is_empty()
            || language.is_some_and(|language| self.languages.iter().any(|name| name == language))
    }
}

/// Whether `path` is named as a snippet file.
#[must_use]
pub fn is_snippet_file(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext == LANGUAGE_EXTENSION || ext == SCOPED_EXTENSION)
}

/// The snippets of `file`, whose name gives their language, with the
/// problems of the entries left out. `check` says what is wrong with a
/// body's syntax. An entry without a prefix, which VS Code lists in its
/// snippet picker alone, is left out without a problem.
///
/// # Errors
///
/// The file is not JSON with comments or holds no object.
pub fn parse(
    source: &str,
    file: &Path,
    check: &dyn Fn(&str) -> Result<(), String>,
) -> Result<(Vec<Snippet>, Vec<ConfigError>), ConfigError> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let label: Arc<Path> = Arc::from(file);
    let error = |offset: usize, message: String| ConfigError {
        file: Arc::clone(&label),
        line: Some(line_of(source, offset)),
        message,
    };
    let options = ParseOptions {
        allow_comments: true,
        allow_trailing_commas: true,
        allow_loose_object_property_names: false,
        allow_missing_commas: false,
        allow_single_quoted_strings: false,
        allow_hexadecimal_numbers: false,
        allow_unary_plus_numbers: false,
        allow_bare_decimal_point_numbers: false,
        allow_non_finite_numbers: false,
        allow_extended_string_escapes: false,
    };
    let root = parse_to_ast(source, &CollectOptions::default(), &options)
        .map_err(|e| error(e.range().start, e.kind().to_string()))?
        .value;
    let entries = match root {
        None => return Ok((Vec::new(), Vec::new())),
        Some(Value::Object(entries)) => entries,
        Some(other) => {
            return Err(error(
                other.start(),
                "expected an object of snippets".to_owned(),
            ));
        }
    };
    let of_file = file_language(file);
    let mut snippets = Vec::new();
    let mut errors = Vec::new();
    for entry in &entries.properties {
        let name = entry.name.as_str();
        let parsed = match &entry.value {
            Value::Object(object) => snippet(name, object, of_file.as_ref(), check),
            _ => Err("expected an object".to_owned()),
        };
        match parsed {
            Ok(found) => snippets.extend(found),
            Err(message) => errors.push(error(entry.range.start, format!("{name:?}: {message}"))),
        }
    }
    Ok((snippets, errors))
}

/// Which languages a file's name gives its snippets; `None` when each
/// entry's `scope` does.
fn file_language(file: &Path) -> Option<Vec<String>> {
    if file.extension().is_some_and(|ext| ext == SCOPED_EXTENSION) {
        return None;
    }
    let stem = file.file_stem().and_then(|stem| stem.to_str());
    Some(
        stem.filter(|stem| *stem != GLOBAL)
            .map(str::to_owned)
            .into_iter()
            .collect(),
    )
}

fn snippet(
    name: &str,
    entry: &Object<'_>,
    of_file: Option<&Vec<String>>,
    check: &dyn Fn(&str) -> Result<(), String>,
) -> Result<Option<Snippet>, String> {
    let body = strings(entry, "body")?
        .ok_or_else(|| "no body".to_owned())?
        .join("\n");
    check(&body)?;
    let description = strings(entry, "description")?
        .map(|lines| lines.join("\n"))
        .filter(|text| !text.trim().is_empty());
    let prefixes: Vec<String> = strings(entry, "prefix")?
        .unwrap_or_default()
        .into_iter()
        .filter(|prefix| !prefix.is_empty())
        .collect();
    let languages = match of_file {
        Some(languages) => languages.clone(),
        None => strings(entry, "scope")?
            .unwrap_or_default()
            .iter()
            .flat_map(|scope| scope.split(','))
            .map(str::trim)
            .filter(|language| !language.is_empty())
            .map(str::to_owned)
            .collect(),
    };
    Ok((!prefixes.is_empty()).then(|| Snippet {
        prefixes,
        body,
        description: description.unwrap_or_else(|| name.to_owned()),
        languages,
    }))
}

/// The string or the strings of an array under `key`.
fn strings(entry: &Object<'_>, key: &str) -> Result<Option<Vec<String>>, String> {
    let bad = || format!("{key} must be a string or an array of strings");
    let Some(property) = entry.get(key) else {
        return Ok(None);
    };
    match &property.value {
        Value::StringLit(text) => Ok(Some(vec![text.value.to_string()])),
        Value::Array(items) => items
            .elements
            .iter()
            .map(|item| item.as_string_lit().map(|text| text.value.to_string()))
            .collect::<Option<Vec<_>>>()
            .map(Some)
            .ok_or_else(bad),
        _ => Err(bad()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[allow(clippy::unnecessary_wraps)]
    fn any(_: &str) -> Result<(), String> {
        Ok(())
    }

    fn parsed(file: &str, source: &str) -> (Vec<Snippet>, Vec<String>) {
        let (snippets, errors) =
            parse(source, Path::new(file), &any).unwrap_or_else(|e| panic!("{e}"));
        let errors = errors.iter().map(ToString::to_string).collect();
        (snippets, errors)
    }

    fn failed(source: &str) -> String {
        parse(source, Path::new("rust.json"), &any)
            .err()
            .map_or_else(String::new, |e| e.to_string())
    }

    #[test]
    fn a_language_file_gives_its_language() {
        let (snippets, errors) = parsed(
            "/c/snippets/rust.json",
            r#"{
  // comments and trailing commas are fine
  "Function": {
    "prefix": ["fn", "", "func"],
    "body": ["fn ${1:name}() {", "\t$0", "}"],
    "description": "A function",
    "scope": "go",
  },
  /* one line */
  "Print": { "prefix": "pr", "body": "println!($0);" },
}"#,
        );
        assert_eq!(errors, Vec::<String>::new());
        assert_eq!(
            snippets,
            [
                Snippet {
                    prefixes: vec!["fn".into(), "func".into()],
                    body: "fn ${1:name}() {\n\t$0\n}".into(),
                    description: "A function".into(),
                    languages: vec!["rust".into()],
                },
                Snippet {
                    prefixes: vec!["pr".into()],
                    body: "println!($0);".into(),
                    description: "Print".into(),
                    languages: vec!["rust".into()],
                },
            ]
        );
        assert!(snippets[0].is_for(Some("rust")));
        assert!(!snippets[0].is_for(Some("go")));
        assert!(!snippets[0].is_for(None));
    }

    #[test]
    fn a_scoped_file_gives_each_entry_its_languages() {
        let (snippets, errors) = parsed(
            "mine.code-snippets",
            r#"{
  "a": { "prefix": "a", "body": "a", "scope": "javascript, typescript," },
  "b": { "prefix": "b", "body": "b", "scope": "" },
  "c": { "prefix": "c", "body": "c", "description": ["two", "lines"] }
}"#,
        );
        assert_eq!(errors, Vec::<String>::new());
        assert_eq!(snippets[0].languages, ["javascript", "typescript"]);
        assert!(snippets[0].is_for(Some("typescript")));
        assert_eq!(snippets[1].languages, Vec::<String>::new());
        assert!(snippets[1].is_for(None));
        assert!(snippets[2].is_for(Some("rust")));
        assert_eq!(snippets[2].description, "two\nlines");
    }

    #[test]
    fn global_json_is_for_every_language() {
        let (snippets, _) = parsed("global.json", r#"{"a": {"prefix": "a", "body": "a"}}"#);
        assert!(snippets[0].is_for(Some("rust")));
        assert!(snippets[0].is_for(None));
    }

    #[test]
    fn a_bad_entry_is_reported_and_the_others_load() {
        let check = |body: &str| {
            if body.contains("bad") {
                Err("bad syntax".to_owned())
            } else {
                Ok(())
            }
        };
        let source = r#"{
  "number": 1,
  "bodiless": { "prefix": "a" },
  "prefixes": { "prefix": ["a", 1], "body": "a" },
  "syntax": { "prefix": "a", "body": "bad" },
  "no prefix": { "body": "a" },
  "good": { "prefix": "good", "body": "a" }
}"#;
        let (snippets, errors) =
            parse(source, Path::new("rust.json"), &check).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(snippets.len(), 1);
        assert_eq!(snippets[0].prefixes, ["good"]);
        let errors: Vec<String> = errors.iter().map(ToString::to_string).collect();
        assert_eq!(
            errors,
            [
                r#"rust.json:2: "number": expected an object"#,
                r#"rust.json:3: "bodiless": no body"#,
                r#"rust.json:4: "prefixes": prefix must be a string or an array of strings"#,
                r#"rust.json:5: "syntax": bad syntax"#,
            ]
        );
    }

    #[test]
    fn a_file_that_is_no_object_is_an_error_with_its_line() {
        assert_eq!(
            failed("{\n  \"a\": {\n"),
            "rust.json:2: Unterminated object"
        );
        assert_eq!(
            failed("\n[]"),
            "rust.json:2: expected an object of snippets"
        );
        assert!(failed("{'a': {}}").starts_with("rust.json:1: "));
        assert_eq!(failed("// nothing yet\n"), "");
        assert_eq!(failed("\u{feff}{}"), "");
    }

    #[test]
    fn snippet_files_go_by_their_extension() {
        for name in ["rust.json", "global.json", "my.code-snippets"] {
            assert!(is_snippet_file(Path::new(name)), "{name}");
        }
        for name in ["rust.json~", "rust.toml", ".rust.json.swp", "json"] {
            assert!(!is_snippet_file(Path::new(name)), "{name}");
        }
    }
}
