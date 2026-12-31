//! Documentation consistency: the commands and paths that `AGENTS.md`, the
//! README and the other Markdown files tell an agent to use must exist.
//!
//! - `just RECIPE` in inline code or a fenced block names a recipe in the
//!   justfile;
//! - a repository path in inline code (`scripts/gate`, `docs/qa.md`) exists;
//! - a relative Markdown link (`[text](docs/qa.md)`) points at a file or
//!   directory that exists.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use crate::Finding;
use crate::files::has_extension;

/// Top-level directories whose paths are checked when they appear in code.
const PATH_ROOTS: &[&str] = &[
    ".agents/",
    ".cargo/",
    ".config/",
    ".devcontainer/",
    ".factory/",
    ".githooks/",
    ".github/",
    "crates/",
    "docs/",
    "factory/",
    "openspec/",
    "scripts/",
];

/// The recipe names a justfile defines.
#[must_use]
pub fn just_recipes(justfile: &str) -> BTreeSet<String> {
    justfile
        .lines()
        .filter(|line| !line.starts_with([' ', '\t', '#']) && !line.starts_with("set "))
        .filter_map(|line| {
            let (head, _) = line.split_once(':')?;
            if line.contains(":=") {
                return None;
            }
            let name = head.split_whitespace().next()?;
            let valid = name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
            (valid && !name.is_empty()).then(|| name.to_owned())
        })
        .collect()
}

/// Fence info strings whose blocks hold shell commands.
const SHELL_FENCES: &[&str] = &["sh", "bash", "shell", "console", "zsh"];

/// The code in one Markdown file, as (1-based line, code text) pairs: every
/// line of a shell-fenced block and every inline code span outside fences.
/// Other fenced blocks (diagrams, Rust, text) are skipped.
#[must_use]
pub fn code_spans(markdown: &str) -> Vec<(usize, String)> {
    let mut spans = Vec::new();
    let mut fence: Option<bool> = None;
    for (i, line) in markdown.lines().enumerate() {
        if let Some(info) = line.trim_start().strip_prefix("```") {
            fence = match fence {
                Some(_) => None,
                None => Some(SHELL_FENCES.contains(&info.trim())),
            };
            continue;
        }
        if let Some(shell) = fence {
            if shell {
                spans.push((i + 1, line.to_owned()));
            }
            continue;
        }
        let mut parts = line.split('`');
        parts.next();
        while let Some(code) = parts.next() {
            spans.push((i + 1, code.to_owned()));
            parts.next();
        }
    }
    spans
}

/// The relative link targets in one Markdown file, as (1-based line, target).
#[must_use]
pub fn relative_links(markdown: &str) -> Vec<(usize, String)> {
    let mut links = Vec::new();
    let mut fenced = false;
    for (i, line) in markdown.lines().enumerate() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        let mut rest = line;
        while let Some(pos) = rest.find("](") {
            let after = rest.get(pos + 2..).unwrap_or_default();
            let Some(end) = after.find(')') else { break };
            let target = after.get(..end).unwrap_or_default();
            let target = target.split_whitespace().next().unwrap_or_default();
            let external = target.contains("://")
                || target.starts_with("mailto:")
                || target.starts_with('#')
                || target.is_empty();
            if !external {
                let path = target.split('#').next().unwrap_or_default();
                links.push((i + 1, path.to_owned()));
            }
            rest = after.get(end..).unwrap_or_default();
        }
    }
    links
}

/// A repository path mentioned in a code span, trimmed of trailing
/// punctuation and a `:LINE` suffix; `None` for placeholders and globs.
fn path_token(token: &str) -> Option<&str> {
    let token = token.trim_matches(|c: char| matches!(c, '"' | '\'' | ',' | '.' | ')' | '('));
    let token = token.split(':').next().unwrap_or(token);
    let placeholder = token.contains(['<', '>', '*', '{', '}', '$']);
    (PATH_ROOTS.iter().any(|root| token.starts_with(root)) && !placeholder).then_some(token)
}

/// Lexically joins `rel` onto `base`, resolving `..`; `None` when the result
/// would leave the repository.
fn join_inside(base: &Path, rel: &str) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for part in base.join(rel).components() {
        match part {
            Component::ParentDir => {
                if !out.pop() {
                    return None;
                }
            }
            Component::Normal(name) => out.push(name),
            Component::CurDir | Component::RootDir | Component::Prefix(_) => {}
        }
    }
    Some(out)
}

/// Checks every Markdown file in `files` (relative to `root`) against the
/// justfile and the tree.
///
/// # Errors
///
/// Returns an error when a Markdown file or the justfile cannot be read.
pub fn check(root: &Path, files: &[PathBuf]) -> io::Result<Vec<Finding>> {
    let recipes = match fs::read_to_string(root.join("justfile")) {
        Ok(text) => just_recipes(&text),
        Err(e) if e.kind() == io::ErrorKind::NotFound => BTreeSet::new(),
        Err(e) => return Err(e),
    };
    let mut findings = Vec::new();
    for rel in files.iter().filter(|rel| has_extension(rel, "md")) {
        let text = fs::read_to_string(root.join(rel))?;
        for (line, code) in code_spans(&text) {
            let words: Vec<&str> = code.split_whitespace().collect();
            for pair in words.windows(2) {
                if let [first, recipe] = pair
                    && *first == "just"
                    && recipe.chars().all(|c| c.is_ascii_lowercase() || c == '-')
                    && !recipes.contains(*recipe)
                {
                    findings.push(Finding::new(
                        "docs",
                        rel,
                        Some(line),
                        format!("`just {recipe}`: no such recipe in the justfile"),
                    ));
                }
            }
            for token in words.iter().filter_map(|w| path_token(w)) {
                if !root.join(token).exists() {
                    findings.push(Finding::new(
                        "docs",
                        rel,
                        Some(line),
                        format!("`{token}` does not exist"),
                    ));
                }
            }
        }
        let base = rel.parent().unwrap_or_else(|| Path::new(""));
        for (line, target) in relative_links(&text) {
            let exists = join_inside(base, &target).is_some_and(|p| root.join(p).exists());
            if !exists {
                findings.push(Finding::new(
                    "docs",
                    rel,
                    Some(line),
                    format!("link target `{target}` does not exist"),
                ));
            }
        }
    }
    Ok(findings)
}

#[cfg(test)]
mod tests {
    use super::{check, code_spans, join_inside, just_recipes, path_token, relative_links};
    use crate::tests_support::TempDir;
    use std::path::{Path, PathBuf};

    const JUSTFILE: &str = "set shell := [\"bash\"]\nx := env(\"X\", \"1\")\n# comment\ndefault: check\n\ncheck:\n    scripts/check\nsemver baseline=\"\":\n    cargo semver-checks\n";

    #[test]
    fn parses_recipes() {
        let recipes: Vec<_> = just_recipes(JUSTFILE).into_iter().collect();
        assert_eq!(recipes, vec!["check", "default", "semver"]);
    }

    #[test]
    fn extracts_code_and_links() {
        let md = "Run `just check` and `just gate`.\n```sh\njust semver\n```\nSee [qa](docs/qa.md#run) and [web](https://x.io) and [top](#t).\n```text\njust keep going\n```\n";
        let spans = code_spans(md);
        assert_eq!(
            spans,
            vec![
                (1, "just check".to_owned()),
                (1, "just gate".to_owned()),
                (3, "just semver".to_owned())
            ]
        );
        assert_eq!(relative_links(md), vec![(5, "docs/qa.md".to_owned())]);
        assert_eq!(
            relative_links("```\n[a](b.md)\n```\n[c](d.md\n"),
            [] as [(usize, std::string::String); 0]
        );
    }

    #[test]
    fn path_tokens_skip_placeholders() {
        assert_eq!(path_token("scripts/gate,"), Some("scripts/gate"));
        assert_eq!(
            path_token("crates/a/src/lib.rs:42"),
            Some("crates/a/src/lib.rs")
        );
        assert_eq!(path_token("crates/*/tests"), None);
        assert_eq!(path_token("crates/<crate>/tests"), None);
        assert_eq!(path_token("README.md"), None);
    }

    #[test]
    fn join_stays_inside_the_repository() {
        assert_eq!(
            join_inside(Path::new("docs/runbooks"), "../qa.md"),
            Some(PathBuf::from("docs/qa.md"))
        );
        assert_eq!(join_inside(Path::new(""), "../outside.md"), None);
    }

    #[test]
    fn reports_missing_recipes_paths_and_links() {
        let dir = TempDir::new("docs");
        dir.write("justfile", JUSTFILE);
        dir.write("scripts/check", "");
        dir.write("docs/qa.md", "Back to [agents](../AGENTS.md).\n");
        dir.write(
            "AGENTS.md",
            "`just check` then `just gate`.\nRun `scripts/check` or `scripts/missing`.\nRead [qa](docs/qa.md) and [gone](docs/gone.md).\nIt just works.\n",
        );
        let files = vec![PathBuf::from("AGENTS.md"), PathBuf::from("docs/qa.md")];
        let findings = check(dir.path(), &files).expect("check");
        let messages: Vec<_> = findings.iter().map(ToString::to_string).collect();
        assert_eq!(
            messages,
            vec![
                "docs: AGENTS.md:1: `just gate`: no such recipe in the justfile",
                "docs: AGENTS.md:2: `scripts/missing` does not exist",
                "docs: AGENTS.md:3: link target `docs/gone.md` does not exist",
            ]
        );
    }

    #[test]
    fn missing_justfile_means_every_recipe_is_unknown() {
        let dir = TempDir::new("docs-nojust");
        dir.write("README.md", "`just check`\n");
        let findings = check(dir.path(), &[PathBuf::from("README.md")]).expect("check");
        assert_eq!(findings.len(), 1);
        assert!(check(dir.path(), &[PathBuf::from("gone.md")]).is_err());
    }
}
