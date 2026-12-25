//! Documents that are linked or named are there. Part of `cargo xtask assets`, so that a document that is deleted or
//! renamed leaves nothing behind that points at it.
//!
//! - A relative link in a Markdown file leads to a file or folder.
//! - A document named by its path from the root, `docs/` and on to `.md`, in a comment, a message or a manifest, exists.
//!   The pages in `docs/refactor/` may name what is gone since they were written; their links are checked.

use std::path::Path;

/// Files that can name a document.
const TEXT_EXTENSIONS: &[&str] =
    &["rs", "md", "toml", "sh", "ps1", "py", "yml", "yaml", "json", "xml", "in", "plist", "wxs", "wxi", "desktop", "txt", "rtf", "svg", "tsv"];

/// Documents of craft-i18n and craft-fonts, which comments here name by their path there.
const ELSEWHERE: &[&str] = &["docs/integration.md", "docs/catalog-format.md"];

/// Every link and mention in `files` (paths from `root`) that leads nowhere, as a line to print.
pub fn check(root: &Path, files: &[String]) -> Vec<String> {
    let mut problems = Vec::new();
    for file in files {
        let extension = Path::new(file).extension().and_then(std::ffi::OsStr::to_str).unwrap_or_default();
        if !TEXT_EXTENSIONS.contains(&extension) {
            continue;
        }
        // A file that git still lists but that is deleted, or that is no text, names nothing.
        let Ok(text) = std::fs::read_to_string(root.join(file)) else { continue };
        if extension == "md" {
            let folder = root.join(file).parent().map(Path::to_path_buf).unwrap_or_default();
            for (line, target) in links(&text) {
                if !folder.join(target).exists() {
                    problems.push(format!("{file}:{line}: links to {target}, which is not there"));
                }
            }
        }
        if !file.starts_with("docs/refactor/") {
            for (line, document) in mentions(&text) {
                if !ELSEWHERE.contains(&document) && !root.join(document).is_file() {
                    problems.push(format!("{file}:{line}: names {document}, which is not there"));
                }
            }
        }
    }
    problems.sort();
    problems.dedup();
    problems
}

/// The relative links of a Markdown text with their lines, without the part after `#`. What stands in code is no link.
fn links(text: &str) -> Vec<(usize, &str)> {
    let mut found = Vec::new();
    let mut fenced = false;
    for (index, line) in text.lines().enumerate() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        for (at, _) in line.match_indices("](") {
            // An odd number of backticks before it: the link is inside a code span.
            if line[..at].matches('`').count() % 2 == 1 && line[at..].contains('`') {
                continue;
            }
            let target = line[at + 2..].split([')', ' ']).next().unwrap_or_default();
            let target = target.split('#').next().unwrap_or_default();
            if !target.is_empty() && !target.contains(':') {
                found.push((index + 1, target));
            }
        }
    }
    found
}

/// The documents a text names by their path from the root, with their lines. Paths of other places are left out: web
/// addresses, and paths that go on before `docs/`.
fn mentions(text: &str) -> Vec<(usize, &str)> {
    let in_path = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | ':');
    let mut found = Vec::new();
    for (index, line) in text.lines().enumerate() {
        for (at, _) in line.match_indices("docs/") {
            let before = &line[..at];
            let start = before.rfind(|c| !in_path(c)).map_or(0, |i| i + before[i..].chars().next().map_or(1, char::len_utf8));
            if !before[start..].split('/').all(|part| matches!(part, "" | "." | "..")) || before[start..].starts_with('/') {
                continue;
            }
            let path = line[at..].split(|c| !in_path(c)).next().unwrap_or_default();
            // The name may go on with the number of a line, and a sentence may end with it.
            let path = path.split(':').next().unwrap_or_default().trim_end_matches('.');
            if path.ends_with(".md") {
                found.push((index + 1, path));
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Put together here, or this file would name documents that aren't there.
    fn doc(name: &str) -> String {
        format!("docs/{name}.md")
    }

    #[test]
    fn links_are_relative_and_outside_code() {
        let text = "See [a](a.md#part), [b](../b/) and ![c](c.png \"title\").\n[web](https://example.com/x.md) [here](#part) [mail](mailto:a@b.c)\n```\n[code](gone.md)\n```\n`[span](gone.md)` then [d](d.md)\n";
        assert_eq!(links(text), [(1, "a.md"), (1, "../b/"), (1, "c.png"), (6, "d.md")]);
    }

    #[test]
    fn mentions_are_paths_from_the_root() {
        let (one, two, three) = (doc("one"), doc("deep/two"), doc("three"));
        let text = format!("// {one} \"Part\", ({two}).\n中文{three}里\n../../{one}:12\n");
        assert_eq!(mentions(&text), [(1, one.as_str()), (1, two.as_str()), (2, three.as_str()), (3, one.as_str())]);
        // Of another place, a folder, another kind of file, or a pattern.
        let other = format!("https://example.com/{one} crates/x/{one} /{one} docs/ docs/a.pdf docs/….md");
        assert_eq!(mentions(&other), []);
    }

    #[test]
    fn what_leads_nowhere_is_told_with_its_place() -> std::io::Result<()> {
        let root = std::env::temp_dir().join(format!("halopdf-doc-links-{}", std::process::id()));
        std::fs::create_dir_all(root.join("docs/refactor"))?;
        let (here, gone, old) = (doc("here"), doc("gone"), doc("refactor/old"));
        std::fs::write(root.join(&here), format!("[ok](refactor/) [bad](missing.md)\n{gone}\n"))?;
        std::fs::write(root.join(&old), format!("{gone} [bad](missing.md)\n"))?;
        std::fs::write(root.join("code.rs"), format!("//! {here}\n// {gone}\n// craft-i18n's `{}`\n", ELSEWHERE[0]))?;
        std::fs::write(root.join("picture.bin"), &gone)?;
        let files: Vec<String> =
            [here.as_str(), old.as_str(), "code.rs", "picture.bin", "deleted.md"].iter().map(ToString::to_string).collect();
        let found = check(&root, &files);
        std::fs::remove_dir_all(&root)?;
        assert_eq!(
            found,
            [
                format!("code.rs:2: names {gone}, which is not there"),
                format!("{here}:1: links to missing.md, which is not there"),
                format!("{here}:2: names {gone}, which is not there"),
                format!("{old}:1: links to missing.md, which is not there"),
            ]
        );
        Ok(())
    }
}
