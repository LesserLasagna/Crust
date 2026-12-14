//! Dead feature flag detection for `crates/crust-app/src/flags.rs`.
//!
//! Every variant of `enum Flag` must be read somewhere in the shipping code
//! outside the registry (`Flag::Name`), and its `expires: "YYYY-MM-DD"` date
//! must not have passed. A flag past its date is a cleanup deadline: remove
//! the flag and its dead branch, or move the date with a reason in the PR.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::Finding;
use crate::date::Date;
use crate::files::{has_extension, shipping_lines};

/// Where the flag registry lives, relative to the repository root.
pub const REGISTRY: &str = "crates/crust-app/src/flags.rs";

/// One flag as declared in the registry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declared {
    /// The variant name, e.g. `PixelGrid`.
    pub name: String,
    /// The line of the variant in the registry.
    pub line: usize,
    /// The `expires` date of its spec, if one was found.
    pub expires: Option<Date>,
}

/// Parses the variants of `enum Flag` and their `expires` dates.
#[must_use]
pub fn declared(registry: &str) -> Vec<Declared> {
    let lines = shipping_lines(registry);
    let mut flags = Vec::new();
    let mut in_enum = false;
    for (i, raw) in lines.iter().enumerate() {
        let line = raw.trim();
        if line.starts_with("pub enum Flag") || line.starts_with("enum Flag") {
            in_enum = true;
            continue;
        }
        if !in_enum {
            continue;
        }
        if line.starts_with('}') {
            break;
        }
        if line.starts_with("//") || line.starts_with('#') || line.is_empty() {
            continue;
        }
        let name = line.trim_end_matches(',');
        if name.chars().all(|c| c.is_ascii_alphanumeric()) {
            flags.push(Declared {
                name: name.to_owned(),
                line: i + 1,
                expires: None,
            });
        }
    }
    let text = lines.join("\n");
    for flag in &mut flags {
        let marker = format!("flag: Flag::{},", flag.name);
        flag.expires = text.find(&marker).and_then(|at| {
            let rest = text.get(at + marker.len()..)?;
            let rest = rest.split("flag: Flag::").next()?;
            let start = rest.find("expires: \"")? + "expires: \"".len();
            let date = rest.get(start..)?.split('"').next()?;
            Date::parse(date)
        });
    }
    flags
}

/// Checks the registry under `root` against the shipping Rust code in
/// `files`, as of `today`. No registry means no flags and no findings.
///
/// # Errors
///
/// Returns an error when a Rust file cannot be read.
pub fn check(root: &Path, files: &[PathBuf], today: Date) -> io::Result<Vec<Finding>> {
    let registry = match fs::read_to_string(root.join(REGISTRY)) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let flags = declared(&registry);
    let mut code = String::new();
    for rel in files.iter().filter(|rel| has_extension(rel, "rs")) {
        let in_tests_dir = rel.components().any(|c| c.as_os_str() == "tests");
        if rel == Path::new(REGISTRY) || in_tests_dir {
            continue;
        }
        let text = fs::read_to_string(root.join(rel))?;
        code.push_str(&shipping_lines(&text).join("\n"));
        code.push('\n');
    }
    let mut findings = Vec::new();
    for flag in flags {
        let used = code
            .match_indices(&format!("Flag::{}", flag.name))
            .any(|(at, matched)| {
                code.get(at + matched.len()..)
                    .and_then(|rest| rest.chars().next())
                    .is_none_or(|c| !c.is_ascii_alphanumeric())
            });
        if !used {
            findings.push(Finding::new(
                "flags",
                REGISTRY,
                Some(flag.line),
                format!(
                    "flag {} is never read outside the registry; remove it",
                    flag.name
                ),
            ));
        }
        match flag.expires {
            None => findings.push(Finding::new(
                "flags",
                REGISTRY,
                Some(flag.line),
                format!("flag {} has no `expires: \"YYYY-MM-DD\"` date", flag.name),
            )),
            Some(expires) if expires < today => findings.push(Finding::new(
                "flags",
                REGISTRY,
                Some(flag.line),
                format!(
                    "flag {} expired on {expires}; roll it out or remove it",
                    flag.name
                ),
            )),
            Some(_) => {}
        }
    }
    Ok(findings)
}

#[cfg(test)]
mod tests {
    use super::{REGISTRY, check, declared};
    use crate::date::Date;
    use crate::tests_support::TempDir;
    use std::path::PathBuf;

    const REG: &str = "pub enum Flag {\n    /// Grid.\n    PixelGrid,\n    Old,\n    NoDate,\n}\nconst SPECS: [FlagSpec; 3] = [\n    FlagSpec {\n        flag: Flag::PixelGrid,\n        expires: \"2027-06-30\",\n    },\n    FlagSpec {\n        flag: Flag::Old,\n        expires: \"2026-01-01\",\n    },\n    FlagSpec { flag: Flag::NoDate, key: \"x\" },\n];\n#[cfg(test)]\nmod tests {}\n";

    fn today() -> Date {
        Date::parse("2026-12-14").expect("date")
    }

    #[test]
    fn parses_variants_and_dates() {
        let flags = declared(REG);
        let names: Vec<_> = flags.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, vec!["PixelGrid", "Old", "NoDate"]);
        assert_eq!(flags[0].line, 3);
        assert_eq!(flags[0].expires, Date::parse("2027-06-30"));
        assert_eq!(flags[2].expires, None);
    }

    #[test]
    fn reports_unused_expired_and_undated_flags() {
        let dir = TempDir::new("flags");
        dir.write(REGISTRY, REG);
        dir.write(
            "crates/crust-app/src/app.rs",
            "if flags.enabled(Flag::PixelGrid) {}\nlet _ = Flag::Old;\nlet _ = Flag::NoDateX;\n#[cfg(test)]\nmod tests { Flag::NoDate }\n",
        );
        dir.write("crates/crust-app/tests/t.rs", "Flag::NoDate");
        let files = vec![
            PathBuf::from(REGISTRY),
            PathBuf::from("crates/crust-app/src/app.rs"),
            PathBuf::from("crates/crust-app/tests/t.rs"),
        ];
        let findings = check(dir.path(), &files, today()).expect("check");
        let messages: Vec<_> = findings.iter().map(|f| f.message.clone()).collect();
        assert_eq!(
            messages,
            vec![
                "flag Old expired on 2026-01-01; roll it out or remove it",
                "flag NoDate is never read outside the registry; remove it",
                "flag NoDate has no `expires: \"YYYY-MM-DD\"` date",
            ]
        );
    }

    #[test]
    fn no_registry_means_no_findings() {
        let dir = TempDir::new("flags-none");
        assert!(check(dir.path(), &[], today()).expect("check").is_empty());
        dir.write(REGISTRY, REG);
        assert!(check(dir.path(), &[PathBuf::from("gone.rs")], today()).is_err());
    }
}
