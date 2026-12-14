//! Large file detection: files over a byte budget, Rust sources over a line
//! budget.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::Finding;
use crate::files::has_extension;

/// The budgets [`check`] enforces.
#[derive(Debug, Clone)]
pub struct Limits {
    /// The largest file allowed, in bytes.
    pub max_bytes: u64,
    /// The most lines a `.rs` file may have, tests included.
    pub max_rust_lines: usize,
    /// Files exempt from both budgets (generated files), relative to the root.
    pub exempt: Vec<PathBuf>,
}

impl Default for Limits {
    /// 512 KiB per file, 1500 lines per Rust file; `Cargo.lock` is exempt.
    fn default() -> Self {
        Self {
            max_bytes: 512 * 1024,
            max_rust_lines: 1500,
            exempt: vec![PathBuf::from("Cargo.lock")],
        }
    }
}

/// Reports every file in `files` (relative to `root`) over the `limits`.
///
/// # Errors
///
/// Returns an error when a file cannot be read.
pub fn check(root: &Path, files: &[PathBuf], limits: &Limits) -> io::Result<Vec<Finding>> {
    let mut findings = Vec::new();
    for rel in files {
        if limits.exempt.contains(rel) {
            continue;
        }
        let path = root.join(rel);
        let bytes = fs::metadata(&path)?.len();
        if bytes > limits.max_bytes {
            findings.push(Finding::new(
                "file-size",
                rel,
                None,
                format!(
                    "{bytes} bytes, over the {} byte budget; keep large assets out of git (or in LFS)",
                    limits.max_bytes
                ),
            ));
        }
        if has_extension(rel, "rs") {
            let lines = fs::read_to_string(&path)?.lines().count();
            if lines > limits.max_rust_lines {
                findings.push(Finding::new(
                    "file-size",
                    rel,
                    None,
                    format!(
                        "{lines} lines, over the {} line budget; split the module",
                        limits.max_rust_lines
                    ),
                ));
            }
        }
    }
    Ok(findings)
}

#[cfg(test)]
mod tests {
    use super::{Limits, check};
    use crate::tests_support::TempDir;
    use std::path::PathBuf;

    fn limits() -> Limits {
        Limits {
            max_bytes: 10,
            max_rust_lines: 2,
            exempt: vec![PathBuf::from("big.lock")],
        }
    }

    #[test]
    fn flags_large_files_and_long_rust_sources() {
        let dir = TempDir::new("size");
        dir.write("big.bin", "0123456789abc");
        dir.write("big.lock", "0123456789abcdef");
        dir.write("long.rs", "a\nb\nc\n");
        dir.write("ok.rs", "a\n");
        let files: Vec<PathBuf> = ["big.bin", "big.lock", "long.rs", "ok.rs"]
            .iter()
            .map(PathBuf::from)
            .collect();
        let findings = check(dir.path(), &files, &limits()).expect("check");
        let paths: Vec<_> = findings.iter().map(|f| f.path.clone()).collect();
        assert_eq!(
            paths,
            vec![PathBuf::from("big.bin"), PathBuf::from("long.rs")]
        );
        assert!(findings[1].message.contains("3 lines"));
    }

    #[test]
    fn default_limits_exempt_the_lockfile() {
        let limits = Limits::default();
        assert_eq!(limits.max_bytes, 512 * 1024);
        assert!(limits.exempt.contains(&PathBuf::from("Cargo.lock")));
    }

    #[test]
    fn missing_file_is_an_error() {
        let dir = TempDir::new("size-missing");
        assert!(check(dir.path(), &[PathBuf::from("nope")], &limits()).is_err());
    }
}
