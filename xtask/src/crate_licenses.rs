//! Writes the licence texts of the crates in the program to one file, which goes with it: MIT, BSD and the like ask for
//! their notice wherever the software is given to others.
//!
//! The texts are those the crates come with. A crate without one has it from its repository, when that was fetched, or from
//! another crate of the same repository; else the standard text of its licence stands with the names of its authors. A crate
//! for which none of that works is an error, so that no package leaves it out unnoticed.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context as _, bail};
use serde_json::Value;

/// The package of the program.
const PROGRAM: &str = "halopdf";
/// What the files with a licence or a notice are called, whatever follows.
const NAMES: [&str; 7] = ["license", "licence", "copying", "copyright", "notice", "unlicense", "authors"];

const MIT: &str = "Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated
documentation files (the \"Software\"), to deal in the Software without restriction, including without limitation the
rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit
persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the
Software.

THE SOFTWARE IS PROVIDED \"AS IS\", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE
WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR
COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR
OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
";

/// `crate-licenses <file> [--target <triple>]…`: the crates of the program built for those systems, for this one without any.
pub fn run(args: &[String]) -> anyhow::Result<()> {
    let mut args = args.iter();
    let (mut out, mut targets) = (None, Vec::new());
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--target" => targets.push(args.next().context("--target needs a target")?.clone()),
            _ if out.is_none() => out = Some(PathBuf::from(arg)),
            _ => bail!("unexpected argument {arg}"),
        }
    }
    let out = out.context("usage: cargo xtask crate-licenses <file> [--target <triple>]…")?;
    if targets.is_empty() {
        targets.push(host()?);
    }
    let root = crate::gates::root();
    let apache = std::fs::read_to_string(root.join("LICENSE-APACHE")).context("LICENSE-APACHE")?;
    let mut crates = BTreeMap::new();
    for target in &targets {
        crates.extend(in_program(&metadata(&root, target)?)?);
    }
    let crates: Vec<Crate> = crates.into_values().collect();
    let written = written(&crates, &apache)?;
    std::fs::write(&out, &written).with_context(|| out.display().to_string())?;
    println!("crate-licenses: {} crates, {} KB in {}", crates.len(), written.len() / 1024, out.display());
    Ok(())
}

fn cargo() -> Command {
    Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
}

/// The system this runs on, as cargo names it.
fn host() -> anyhow::Result<String> {
    let said = cargo().arg("-vV").output().context("cargo -vV")?;
    let said = String::from_utf8_lossy(&said.stdout).into_owned();
    said.lines().find_map(|line| line.strip_prefix("host: ")).map(str::to_owned).context("cargo -vV names no host")
}

fn metadata(root: &Path, target: &str) -> anyhow::Result<Value> {
    let output = cargo()
        .current_dir(root)
        .args(["metadata", "--locked", "--offline", "--format-version", "1", "--filter-platform", target])
        .output()
        .context("cargo metadata")?;
    if !output.status.success() {
        bail!("cargo metadata: {}", String::from_utf8_lossy(&output.stderr));
    }
    Ok(serde_json::from_slice(&output.stdout)?)
}

/// A crate from outside the repository.
#[derive(Clone, Debug, Default, PartialEq)]
struct Crate {
    name: String,
    version: String,
    /// Its licence as an SPDX expression.
    licence: String,
    repository: String,
    authors: Vec<String>,
    folder: PathBuf,
    /// It was fetched with git: its folder is part of the whole repository.
    from_git: bool,
}

/// The crates that are compiled into the program, by name and version: what it depends on but for its tests and for building.
fn in_program(metadata: &Value) -> anyhow::Result<BTreeMap<(String, String), Crate>> {
    let list = |value: &Value, key: &str| value.get(key).and_then(Value::as_array).cloned().unwrap_or_default();
    let text = |value: &Value, key: &str| value.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
    let packages: BTreeMap<String, Value> = list(metadata, "packages").into_iter().map(|package| (text(&package, "id"), package)).collect();
    let nodes: BTreeMap<String, Value> =
        metadata.get("resolve").map(|resolve| list(resolve, "nodes")).unwrap_or_default().into_iter().map(|node| (text(&node, "id"), node)).collect();
    let program = packages.iter().find(|(_, package)| text(package, "name") == PROGRAM && package.get("source") == Some(&Value::Null));
    let mut pending = vec![program.context("the program is not in the workspace")?.0.clone()];
    let (mut seen, mut crates) = (HashSet::new(), BTreeMap::new());
    while let Some(id) = pending.pop() {
        if !seen.insert(id.clone()) {
            continue;
        }
        let package = packages.get(&id).with_context(|| format!("cargo metadata does not describe {id}"))?;
        let linked = |dep: &Value| list(dep, "dep_kinds").iter().any(|kind| kind.get("kind") == Some(&Value::Null));
        pending
            .extend(nodes.get(&id).map(|node| list(node, "deps")).unwrap_or_default().iter().filter(|dep| linked(dep)).map(|dep| text(dep, "pkg")));
        let Some(source) = package.get("source").and_then(Value::as_str) else { continue };
        let found = Crate {
            name: text(package, "name"),
            version: text(package, "version"),
            licence: text(package, "license"),
            repository: text(package, "repository"),
            authors: list(package, "authors").iter().filter_map(Value::as_str).map(str::to_owned).collect(),
            folder: PathBuf::from(text(package, "manifest_path")).parent().map(Path::to_owned).unwrap_or_default(),
            from_git: source.starts_with("git+"),
        };
        crates.insert((found.name.clone(), found.version.clone()), found);
    }
    Ok(crates)
}

/// The licences and notices in `folder`, in the order of their names.
fn texts_in(folder: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let named = |path: &Path| {
        let name = path.file_name().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
        NAMES.iter().any(|start| name.starts_with(start)) && path.is_file()
    };
    let files: BTreeSet<PathBuf> = entries.map(|entry| entry.path()).filter(|path| named(path)).collect();
    files.iter().filter_map(|file| std::fs::read(file).ok()).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).collect()
}

/// The texts that go with `of`, one of `crates`.
fn texts_of(of: &Crate, crates: &[Crate], apache: &str) -> anyhow::Result<Vec<String>> {
    let own = texts_in(&of.folder);
    if !own.is_empty() {
        return Ok(own);
    }
    if of.from_git {
        // The checkout's own folder has the repository's, a few folders up.
        for folder in of.folder.ancestors().skip(1) {
            let texts = texts_in(folder);
            if !texts.is_empty() {
                return Ok(texts);
            }
            if folder.join(".git").exists() {
                break;
            }
        }
    }
    let related = crates.iter().filter(|other| !of.repository.is_empty() && other.repository == of.repository && other.licence == of.licence);
    if let Some(texts) = related.map(|other| texts_in(&other.folder)).find(|texts| !texts.is_empty()) {
        return Ok(texts);
    }
    let names = if of.authors.is_empty() { format!("The authors of {} ({})", of.name, of.repository) } else { of.authors.join(", ") };
    let allows = |licence: &str| of.licence.split(|c: char| c.is_whitespace() || "()/".contains(c)).any(|word| word == licence);
    if of.licence.contains(" AND ") {
        bail!("{} {} comes without its licence texts ({})", of.name, of.version, of.licence);
    }
    if allows("MIT") {
        return Ok(vec![format!("MIT License\n\nCopyright (c) {names}\n\n{MIT}")]);
    }
    if allows("Apache-2.0") {
        return Ok(vec![apache.to_owned()]);
    }
    bail!("{} {} comes without its licence text ({})", of.name, of.version, of.licence)
}

/// The whole file: the crates, then each text once with the crates it is of.
fn written(crates: &[Crate], apache: &str) -> anyhow::Result<String> {
    let mut texts: Vec<(String, String, Vec<String>)> = Vec::new();
    let mut out = String::from(
        "HaloPDF is built from the software below, which others wrote. After the list stand the texts of the licences it is
under, each once, with the names of what it is of. What was taken over into HaloPDF itself is in NOTICE.\n\n",
    );
    for each in crates {
        let name = format!("{} {}", each.name, each.version);
        out.push_str(&format!("{name}: {}. {}\n", each.licence, each.repository));
        for text in texts_of(each, crates, apache)? {
            // The same text with other line breaks is the same.
            let same = text.split_whitespace().collect::<Vec<_>>().join(" ");
            match texts.iter_mut().find(|(known, ..)| *known == same) {
                Some((_, _, of)) if of.contains(&name) => {}
                Some((_, _, of)) => of.push(name.clone()),
                None => texts.push((same, text, vec![name.clone()])),
            }
        }
    }
    for (_, text, of) in texts {
        out.push_str(&format!("\n{}\n{}\n\n{}\n", "=".repeat(100), of.join(", "), text.trim_end()));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn package(name: &str, source: Option<&str>) -> Value {
        json!({ "id": name, "name": name, "version": "1.0.0", "license": "MIT", "repository": "", "authors": [], "source": source,
            "manifest_path": format!("/crates/{name}/Cargo.toml") })
    }

    #[test]
    fn what_only_tests_or_builds_use_is_not_in_the_program() {
        let dep = |name: &str, kind: Option<&str>| json!({ "pkg": name, "dep_kinds": [{ "kind": kind }] });
        let registry = Some("registry+https://github.com/rust-lang/crates.io-index");
        let metadata = json!({
            "packages": [package("halopdf", None), package("halopdf-engine", None), package("used", registry), package("deep", Some("git+https://host/it")),
                package("tested", registry), package("built", registry), package("other", registry)],
            "resolve": { "nodes": [
                { "id": "halopdf", "deps": [dep("halopdf-engine", None), dep("tested", Some("dev"))] },
                { "id": "halopdf-engine", "deps": [dep("used", None), dep("built", Some("build"))] },
                { "id": "used", "deps": [dep("deep", None)] },
            ] },
        });
        let crates = in_program(&metadata).unwrap();
        assert_eq!(crates.keys().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["deep", "used"]);
        assert!(crates.values().all(|found| found.from_git == (found.name == "deep")));
    }

    #[test]
    fn every_crate_has_its_text_and_each_text_stands_once() {
        let dir = std::env::temp_dir().join(format!("halopdf-crate-licenses-{}", std::process::id()));
        let file = |path: &str, text: &str| {
            let path = dir.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        file("one/LICENSE-MIT", "The words\nof one licence\n");
        file("two/license.txt", "The words of\none licence");
        file("checkout/LICENSE", "The whole repository's");
        file("checkout/.git/HEAD", "");
        file("checkout/crates/inner/Cargo.toml", "");
        file("bare/Cargo.toml", "");
        let made = |name: &str, licence: &str, folder: &str| Crate {
            name: name.into(),
            version: "1.0.0".into(),
            licence: licence.into(),
            repository: format!("https://host/{folder}"),
            folder: dir.join(folder),
            ..Crate::default()
        };
        let inner = Crate { from_git: true, ..made("inner", "MIT", "checkout/crates/inner") };
        let mine = Crate { authors: vec!["Ada".into()], ..made("mine", "Zlib OR MIT", "bare") };
        // Of the repository that `one` is of, whose text it has then.
        let sister = Crate { repository: "https://host/one".into(), ..made("sister", "BSD-3-Clause", "bare") };
        let one = made("one", "BSD-3-Clause", "one");
        let crates = [one, made("two", "MIT", "two"), inner, mine, sister, made("three", "Apache-2.0", "bare")];
        let told = written(&crates, "The Apache words").unwrap();
        assert_eq!(told.matches("of one licence").count() + told.matches("The words of").count(), 1, "{told}");
        for part in [
            "\none 1.0.0, two 1.0.0, sister 1.0.0\n",
            "\ninner 1.0.0\n\nThe whole repository's\n",
            "\nmine 1.0.0\n\nMIT License\n\nCopyright (c) Ada\n",
            "\nthree 1.0.0\n\nThe Apache words\n",
            "\ntwo 1.0.0: MIT. https://host/two\n",
        ] {
            assert!(told.contains(part), "{part:?} in {told}");
        }
        for (licence, folder) in [("MPL-2.0", "bare"), ("MIT AND OFL-1.1", "bare"), ("", "nowhere")] {
            let error = written(&[made("odd", licence, folder)], "").unwrap_err();
            assert!(error.to_string().starts_with("odd 1.0.0 comes without"), "{error}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
