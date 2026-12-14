//! Duplicate code detection: the same run of meaningful lines in two places.
//!
//! Lines are normalised (trimmed, comments and bare punctuation dropped), then
//! every window of [`Options::window`] consecutive normalised lines is
//! compared across the shipping code of every Rust file. Test modules and
//! `tests/` directories are left out: repeated test setup is often clearer
//! than a shared helper.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::Finding;
use crate::files::{has_extension, shipping_lines};

/// Tuning for [`check`].
#[derive(Debug, Clone, Copy)]
pub struct Options {
    /// How many consecutive normalised lines make a duplicate.
    pub window: usize,
}

impl Default for Options {
    fn default() -> Self {
        Self { window: 8 }
    }
}

/// A normalised line and the 1-based source line it came from.
#[derive(Debug, Clone)]
struct Line {
    text: String,
    number: usize,
}

/// Normalises one source line; `None` when it carries no logic of its own.
fn normalise(line: &str) -> Option<String> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with("//") {
        return None;
    }
    let meaningful = trimmed
        .chars()
        .any(|c| !matches!(c, '{' | '}' | '(' | ')' | '[' | ']' | ';' | ',' | ' '));
    meaningful.then(|| trimmed.to_owned())
}

fn is_scanned(rel: &Path) -> bool {
    has_extension(rel, "rs") && !rel.components().any(|c| c.as_os_str() == "tests")
}

/// Reports runs of at least `options.window` normalised lines that appear in
/// two places in the shipping Rust code under `root`.
///
/// # Errors
///
/// Returns an error when a file cannot be read.
pub fn check(root: &Path, files: &[PathBuf], options: Options) -> io::Result<Vec<Finding>> {
    let window = options.window.max(1);
    let mut sources: Vec<(PathBuf, Vec<Line>)> = Vec::new();
    for rel in files.iter().filter(|rel| is_scanned(rel)) {
        let text = fs::read_to_string(root.join(rel))?;
        let lines = shipping_lines(&text)
            .into_iter()
            .enumerate()
            .filter_map(|(i, raw)| {
                normalise(raw).map(|text| Line {
                    text,
                    number: i + 1,
                })
            })
            .collect();
        sources.push((rel.clone(), lines));
    }

    let mut first_seen: HashMap<String, (usize, usize)> = HashMap::new();
    let mut findings = Vec::new();
    for (file_idx, (rel, lines)) in sources.iter().enumerate() {
        // Index of the window after the last reported duplicate in this file,
        // so one copied block is reported once, not once per window.
        let mut skip_until = 0;
        for (start, chunk) in lines.windows(window).enumerate() {
            let key = chunk
                .iter()
                .map(|l| l.text.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            match first_seen.get(&key) {
                Some(&(other_file, other_start))
                    if start >= skip_until
                        && (other_file != file_idx || other_start + window <= start) =>
                {
                    let (other_rel, other_line) =
                        sources
                            .get(other_file)
                            .map_or((rel, 0), |(other_rel, other_lines)| {
                                (
                                    other_rel,
                                    other_lines.get(other_start).map_or(0, |l| l.number),
                                )
                            });
                    findings.push(Finding::new(
                        "dupes",
                        rel,
                        chunk.first().map(|l| l.number),
                        format!(
                            "{window}+ lines duplicate {}:{other_line}; extract a shared function",
                            other_rel.display()
                        ),
                    ));
                    skip_until = start + window;
                }
                Some(_) => {}
                None => {
                    first_seen.insert(key, (file_idx, start));
                }
            }
        }
    }
    Ok(findings)
}

#[cfg(test)]
mod tests {
    use super::{Options, check, normalise};
    use crate::tests_support::TempDir;
    use std::path::PathBuf;

    const BLOCK: &str = "let a = 1;\nlet b = 2;\nlet c = a + b;\nprintln(c);\n";

    fn rs(paths: &[&str]) -> Vec<PathBuf> {
        paths.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn normalise_drops_noise() {
        assert_eq!(normalise("   "), None);
        assert_eq!(normalise("  // note"), None);
        assert_eq!(normalise("    });"), None);
        assert_eq!(normalise("  let x = 1; "), Some("let x = 1;".to_owned()));
    }

    #[test]
    fn reports_a_block_copied_across_files_once() {
        let dir = TempDir::new("dupes");
        dir.write("a.rs", &format!("fn a() {{\n{BLOCK}}}\n"));
        dir.write("b.rs", &format!("fn b() {{\n\n{BLOCK}}}\n"));
        let findings =
            check(dir.path(), &rs(&["a.rs", "b.rs"]), Options { window: 3 }).expect("check");
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].path, PathBuf::from("b.rs"));
        assert_eq!(findings[0].line, Some(3));
        assert!(findings[0].message.contains("a.rs:2"));
    }

    #[test]
    fn reports_a_repeat_within_one_file_but_not_overlap() {
        let dir = TempDir::new("dupes-same");
        dir.write("a.rs", &format!("{BLOCK}x();\n{BLOCK}"));
        let findings = check(dir.path(), &rs(&["a.rs"]), Options { window: 4 }).expect("check");
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].line, Some(6));

        let repeated = "same();\n".repeat(5);
        dir.write("b.rs", &repeated);
        let findings = check(dir.path(), &rs(&["b.rs"]), Options { window: 3 }).expect("check");
        assert!(
            findings.is_empty(),
            "overlapping windows are not copies: {findings:?}"
        );
    }

    #[test]
    fn ignores_tests_and_non_rust_files() {
        let dir = TempDir::new("dupes-tests");
        dir.write(
            "a.rs",
            &format!("{BLOCK}#[cfg(test)]\nmod tests {{\n{BLOCK}}}\n"),
        );
        dir.write("tests/it.rs", BLOCK);
        dir.write("notes.md", BLOCK);
        let findings = check(
            dir.path(),
            &rs(&["a.rs", "tests/it.rs", "notes.md"]),
            Options::default(),
        )
        .expect("check");
        assert!(findings.is_empty(), "{findings:?}");
        assert_eq!(Options::default().window, 8);
    }

    #[test]
    fn unreadable_file_is_an_error() {
        let dir = TempDir::new("dupes-missing");
        assert!(check(dir.path(), &rs(&["gone.rs"]), Options::default()).is_err());
    }
}
