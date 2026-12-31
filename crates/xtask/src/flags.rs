//! Dead feature flag detection for `crates/crust-app/src/flags.rs`.
//!
//! Every variant of `enum Flag` must be read somewhere in the shipping code
//! outside the registry (`Flag::Name`), and its `expires: "YYYY-MM-DD"` date
//! must not have passed. A flag past its date is a cleanup deadline: remove
//! the flag and its dead branch, or move the date with a reason in the PR.
//!
//! Every spec also names an `owner: "@github-handle"` who decides the rollout
//! percentage and a `review: "YYYY-MM-DD"` date, on or before `expires`, by
//! which the owner reviews it. An overdue review fails the check until the
//! owner reviews the rollout and moves the date.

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
    /// The `owner` handle of its spec, if one was found.
    pub owner: Option<String>,
    /// The `review` date of its spec, if one was found.
    pub review: Option<Date>,
}

/// The text of the spec for `name`: from its `flag: Flag::Name,` line to the
/// next spec.
fn spec_text<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let marker = format!("flag: Flag::{name},");
    let at = text.find(&marker)?;
    text.get(at + marker.len()..)?.split("flag: Flag::").next()
}

/// The string value of `key: "value"` in one spec.
fn field<'a>(spec: &'a str, key: &str) -> Option<&'a str> {
    let marker = format!("{key}: \"");
    let start = spec.find(&marker)? + marker.len();
    spec.get(start..)?.split('"').next()
}

/// Parses the variants of `enum Flag` and their `expires` dates, owners and
/// review dates.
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
                owner: None,
                review: None,
            });
        }
    }
    let text = lines.join("\n");
    for flag in &mut flags {
        let spec = spec_text(&text, &flag.name);
        flag.expires = spec.and_then(|s| field(s, "expires")).and_then(Date::parse);
        flag.review = spec.and_then(|s| field(s, "review")).and_then(Date::parse);
        flag.owner = spec
            .and_then(|s| field(s, "owner"))
            .filter(|owner| {
                owner.len() > 1 && owner.starts_with('@') && !owner.chars().any(char::is_whitespace)
            })
            .map(str::to_owned);
    }
    flags
}

/// Findings for a flag without an owner or with a missing, overdue or
/// too-late review date.
fn ownership(flag: &Declared, today: Date) -> Vec<Finding> {
    let mut messages = Vec::new();
    if flag.owner.is_none() {
        messages.push(format!(
            "flag {} has no `owner: \"@github-handle\"`",
            flag.name
        ));
    }
    match flag.review {
        None => messages.push(format!(
            "flag {} has no `review: \"YYYY-MM-DD\"` date",
            flag.name
        )),
        Some(review) if review < today => messages.push(format!(
            "flag {} review was due on {review}; the owner reviews the rollout and moves the date",
            flag.name
        )),
        Some(review) => {
            if let Some(expires) = flag.expires.filter(|expires| review > *expires) {
                messages.push(format!(
                    "flag {} review date {review} is after its expiry {expires}",
                    flag.name
                ));
            }
        }
    }
    messages
        .into_iter()
        .map(|message| Finding::new("flags", REGISTRY, Some(flag.line), message))
        .collect()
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
        findings.extend(ownership(&flag, today));
    }
    Ok(findings)
}

#[cfg(test)]
mod tests {
    use super::{REGISTRY, check, declared};
    use crate::date::Date;
    use crate::tests_support::TempDir;
    use std::path::PathBuf;

    const REG: &str = "pub enum Flag {\n    /// Grid.\n    PixelGrid,\n    Old,\n    NoDate,\n    Late,\n}\nconst SPECS: [FlagSpec; 4] = [\n    FlagSpec {\n        flag: Flag::PixelGrid,\n        expires: \"2027-06-30\",\n        owner: \"@grid-owner\",\n        review: \"2027-03-31\",\n    },\n    FlagSpec {\n        flag: Flag::Old,\n        expires: \"2026-01-01\",\n        owner: \"@old-owner\",\n        review: \"2025-12-01\",\n    },\n    FlagSpec { flag: Flag::NoDate, key: \"x\" },\n    FlagSpec {\n        flag: Flag::Late,\n        expires: \"2027-01-01\",\n        owner: \"nobody\",\n        review: \"2027-02-01\",\n    },\n];\n#[cfg(test)]\nmod tests {}\n";

    fn today() -> Date {
        Date::parse("2026-12-14").expect("date")
    }

    #[test]
    fn parses_variants_and_dates() {
        let flags = declared(REG);
        let names: Vec<_> = flags.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, vec!["PixelGrid", "Old", "NoDate", "Late"]);
        assert_eq!(flags[0].line, 3);
        assert_eq!(flags[0].expires, Date::parse("2027-06-30"));
        assert_eq!(flags[0].owner.as_deref(), Some("@grid-owner"));
        assert_eq!(flags[0].review, Date::parse("2027-03-31"));
        assert_eq!(flags[2].expires, None);
        assert_eq!(flags[2].owner, None);
        assert_eq!(flags[2].review, None);
        assert_eq!(flags[3].owner, None, "an owner must be an @handle");
    }

    #[test]
    fn reports_unused_expired_and_undated_flags() {
        let dir = TempDir::new("flags");
        dir.write(REGISTRY, REG);
        dir.write(
            "crates/crust-app/src/app.rs",
            "if flags.enabled(Flag::PixelGrid) {}\nlet _ = Flag::Old;\nlet _ = Flag::Late;\nlet _ = Flag::NoDateX;\n#[cfg(test)]\nmod tests { Flag::NoDate }\n",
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
                "flag Old review was due on 2025-12-01; the owner reviews the rollout and moves the date",
                "flag NoDate is never read outside the registry; remove it",
                "flag NoDate has no `expires: \"YYYY-MM-DD\"` date",
                "flag NoDate has no `owner: \"@github-handle\"`",
                "flag NoDate has no `review: \"YYYY-MM-DD\"` date",
                "flag Late has no `owner: \"@github-handle\"`",
                "flag Late review date 2027-02-01 is after its expiry 2027-01-01",
            ]
        );
    }

    #[test]
    fn review_on_its_last_day_passes_and_the_next_day_fails() {
        let dir = TempDir::new("flags-review");
        dir.write(REGISTRY, REG);
        dir.write("crates/crust-app/src/app.rs", "Flag::PixelGrid");
        let files = vec![
            PathBuf::from(REGISTRY),
            PathBuf::from("crates/crust-app/src/app.rs"),
        ];
        let on_time = Date::parse("2027-03-31").expect("date");
        let grid = |today| {
            check(dir.path(), &files, today)
                .expect("check")
                .into_iter()
                .filter(|f| f.message.starts_with("flag PixelGrid"))
                .map(|f| f.message)
                .collect::<Vec<_>>()
        };
        assert_eq!(grid(on_time), [] as [std::string::String; 0]);
        assert_eq!(
            grid(Date::parse("2027-04-01").expect("date")),
            vec![
                "flag PixelGrid review was due on 2027-03-31; the owner reviews the rollout and moves the date"
            ]
        );
    }

    #[test]
    fn repository_flags_have_owners_and_review_dates() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("repository root");
        let registry = std::fs::read_to_string(root.join(REGISTRY)).expect("registry");
        let flags = declared(&registry);
        assert_ne!(flags, [] as [super::Declared; 0]);
        for flag in flags {
            assert!(flag.owner.is_some(), "{} has no owner", flag.name);
            let (Some(review), Some(expires)) = (flag.review, flag.expires) else {
                panic!("{} lacks a review or expiry date", flag.name);
            };
            assert!(review <= expires, "{} review after expiry", flag.name);
        }
    }

    #[test]
    fn no_registry_means_no_findings() {
        let dir = TempDir::new("flags-none");
        assert_eq!(
            check(dir.path(), &[], today()).expect("check"),
            [] as [crate::Finding; 0]
        );
        dir.write(REGISTRY, REG);
        assert!(check(dir.path(), &[PathBuf::from("gone.rs")], today()).is_err());
    }
}
