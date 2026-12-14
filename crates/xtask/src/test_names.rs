//! Test naming conventions (documented in `AGENTS.md`):
//!
//! - an integration test file is `crates/<crate>/tests/<feature>.rs`, named in
//!   `snake_case`;
//! - a test function is `snake_case`, describes the behaviour it proves, and
//!   does not repeat `test_` (it already sits in a `tests` module or file).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::Finding;
use crate::files::has_extension;

fn is_snake_case(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// The name of the function declared on `line`, if it declares one.
fn fn_name(line: &str) -> Option<&str> {
    let after = line.trim().split_once("fn ")?.1;
    let end = after.find(|c: char| !(c.is_alphanumeric() || c == '_'))?;
    after.get(..end)
}

fn in_tests_dir(rel: &Path) -> bool {
    rel.components().any(|c| c.as_os_str() == "tests")
}

/// Reports badly named test files and test functions among the Rust files.
///
/// # Errors
///
/// Returns an error when a Rust file cannot be read.
pub fn check(root: &Path, files: &[PathBuf]) -> io::Result<Vec<Finding>> {
    let mut findings = Vec::new();
    for rel in files.iter().filter(|rel| has_extension(rel, "rs")) {
        if in_tests_dir(rel) {
            let stem = rel.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
            if !is_snake_case(stem) {
                findings.push(Finding::new(
                    "test-names",
                    rel,
                    None,
                    "integration test files are snake_case: crates/<crate>/tests/<feature>.rs",
                ));
            }
        }
        let text = fs::read_to_string(root.join(rel))?;
        let mut pending_test = false;
        for (i, line) in text.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed == "#[test]" {
                pending_test = true;
                continue;
            }
            if !pending_test || trimmed.starts_with("#[") || trimmed.starts_with("//") {
                continue;
            }
            pending_test = false;
            let Some(name) = fn_name(trimmed) else {
                continue;
            };
            let problem = if !is_snake_case(name) {
                Some("is not snake_case")
            } else if name.starts_with("test_") {
                Some("starts with `test_`; name the behaviour instead")
            } else {
                None
            };
            if let Some(problem) = problem {
                findings.push(Finding::new(
                    "test-names",
                    rel,
                    Some(i + 1),
                    format!("test `{name}` {problem}"),
                ));
            }
        }
    }
    Ok(findings)
}

#[cfg(test)]
mod tests {
    use super::{check, fn_name, is_snake_case};
    use crate::tests_support::TempDir;
    use std::path::PathBuf;

    #[test]
    fn snake_case_and_fn_names() {
        assert!(is_snake_case("undo_restores_pixels_2"));
        assert!(!is_snake_case("UndoRestores"));
        assert!(!is_snake_case("_hidden"));
        assert_eq!(fn_name("fn draws_a_line() {"), Some("draws_a_line"));
        assert_eq!(fn_name("pub async fn x<T>()"), Some("x"));
        assert_eq!(fn_name("let x = 1;"), None);
    }

    #[test]
    fn reports_bad_files_and_functions() {
        let dir = TempDir::new("test-names");
        dir.write(
            "crates/a/src/lib.rs",
            "#[test]\nfn draws_a_line() {}\n#[test]\n#[ignore = \"slow\"]\n// why\nfn test_undo() {}\n#[test]\nfn BadName() {}\n#[test]\nconst X: u8 = 1;\n",
        );
        dir.write("crates/a/tests/PngIo.rs", "");
        dir.write("crates/a/tests/png_io.rs", "");
        let files = vec![
            PathBuf::from("crates/a/src/lib.rs"),
            PathBuf::from("crates/a/tests/PngIo.rs"),
            PathBuf::from("crates/a/tests/png_io.rs"),
            PathBuf::from("README.md"),
        ];
        let findings = check(dir.path(), &files).expect("check");
        let messages: Vec<_> = findings.iter().map(ToString::to_string).collect();
        assert_eq!(
            messages,
            vec![
                "test-names: crates/a/src/lib.rs:6: test `test_undo` starts with `test_`; name the behaviour instead",
                "test-names: crates/a/src/lib.rs:8: test `BadName` is not snake_case",
                "test-names: crates/a/tests/PngIo.rs: integration test files are snake_case: crates/<crate>/tests/<feature>.rs",
            ]
        );
    }

    #[test]
    fn unreadable_file_is_an_error() {
        let dir = TempDir::new("test-names-missing");
        assert!(check(dir.path(), &[PathBuf::from("gone.rs")]).is_err());
    }
}
