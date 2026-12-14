//! Walking the repository tree the way the gate sees it.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Directory names never walked: VCS metadata, build output and reports.
pub const SKIP_DIRS: &[&str] = &[".git", "target", ".reports", ".local", "node_modules"];

/// Returns every regular file under `root`, relative to it and sorted.
///
/// Symbolic links are not followed, so a link to a directory is not walked
/// twice.
///
/// # Errors
///
/// Returns an error when a directory cannot be read.
pub fn walk(root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    let mut stack = vec![PathBuf::new()];
    while let Some(rel) = stack.pop() {
        for entry in fs::read_dir(root.join(&rel))? {
            let entry = entry?;
            let name = entry.file_name();
            let kind = entry.file_type()?;
            let child = rel.join(&name);
            if kind.is_dir() {
                if !SKIP_DIRS.iter().any(|skip| name == *skip) {
                    stack.push(child);
                }
            } else if kind.is_file() {
                out.push(child);
            }
        }
    }
    out.sort();
    Ok(out)
}

/// True when `path` has the extension `ext` (without the dot).
#[must_use]
pub fn has_extension(path: &Path, ext: &str) -> bool {
    path.extension().is_some_and(|e| e == ext)
}

/// The lines of `text` before the first `#[cfg(test)]`: the shipping code of
/// a Rust file whose unit tests sit in a trailing test module.
#[must_use]
pub fn shipping_lines(text: &str) -> Vec<&str> {
    text.lines()
        .take_while(|line| line.trim() != "#[cfg(test)]")
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{has_extension, shipping_lines, walk};
    use std::fs;
    use std::path::{Path, PathBuf};

    #[test]
    fn walk_skips_build_and_vcs_directories() {
        let dir = crate::tests_support::TempDir::new("walk");
        dir.write("src/a.rs", "fn a() {}\n");
        dir.write("target/debug/b.rs", "");
        dir.write(".git/HEAD", "");
        dir.write("README.md", "");
        let files = walk(dir.path()).expect("walk");
        assert_eq!(
            files,
            vec![PathBuf::from("README.md"), PathBuf::from("src/a.rs")]
        );
    }

    #[test]
    fn walk_does_not_follow_symlinks() {
        let dir = crate::tests_support::TempDir::new("walk-links");
        dir.write("real/x.txt", "x");
        std::os::unix::fs::symlink(dir.path().join("real"), dir.path().join("link"))
            .expect("symlink");
        let files = walk(dir.path()).expect("walk");
        assert_eq!(files, vec![PathBuf::from("real/x.txt")]);
        fs::remove_file(dir.path().join("link")).expect("remove link");
    }

    #[test]
    fn walk_reports_a_missing_root() {
        assert!(walk(Path::new("/nonexistent/crust-xtask-root")).is_err());
    }

    #[test]
    fn extension_and_shipping_lines() {
        assert!(has_extension(Path::new("a/b.rs"), "rs"));
        assert!(!has_extension(Path::new("a/b.md"), "rs"));
        assert!(!has_extension(Path::new("Makefile"), "rs"));
        let text = "fn a() {}\n#[cfg(test)]\nmod tests {}\n";
        assert_eq!(shipping_lines(text), vec!["fn a() {}"]);
    }
}
