//! Repository checks the gate runs through `cargo xtask`, with no dependencies
//! beyond `std` so they run offline in the gate container.
//!
//! Each check returns [`Finding`]s; the gate fails when any check reports one.

pub mod alerts;
pub mod date;
pub mod docs;
pub mod dupes;
pub mod files;
pub mod flags;
pub mod posthog;
pub mod report;
pub mod size;
pub mod test_names;
pub mod workflows;

#[cfg(test)]
mod tests_support;

use std::fmt;
use std::path::PathBuf;

/// One problem a check found, located at a file and optionally a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// The check that reported it, e.g. `file-size`.
    pub check: &'static str,
    /// The file, relative to the repository root.
    pub path: PathBuf,
    /// The 1-based line, when the problem has one.
    pub line: Option<usize>,
    /// What is wrong and how to fix it.
    pub message: String,
}

impl Finding {
    /// Creates a finding for `path`, optionally at `line`.
    #[must_use]
    pub fn new(
        check: &'static str,
        path: impl Into<PathBuf>,
        line: Option<usize>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            check,
            path: path.into(),
            line,
            message: message.into(),
        }
    }
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(line) => write!(
                f,
                "{}: {}:{}: {}",
                self.check,
                self.path.display(),
                line,
                self.message
            ),
            None => write!(
                f,
                "{}: {}: {}",
                self.check,
                self.path.display(),
                self.message
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Finding;

    #[test]
    fn finding_display_includes_line_when_present() {
        let with_line = Finding::new("dupes", "a.rs", Some(3), "copied");
        assert_eq!(with_line.to_string(), "dupes: a.rs:3: copied");
        let without = Finding::new("file-size", "b.rs", None, "too big");
        assert_eq!(without.to_string(), "file-size: b.rs: too big");
    }
}
