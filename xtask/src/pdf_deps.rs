//! Keep one PDF reader in the dependency graph, the repository's own crates, and lopdf and the published hayro
//! crates they came from out of it (inspection reads through the document model).

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

use serde_json::Value;

/// The reader's packages: name, version (the workspace's crates share one, which its releases move), and folder in the
/// repository.
const PACKAGES: &[(&str, Option<&str>, &str)] = &[
    ("craft-pdf", Some("0.1.0"), "vendor/craft-libs/crates/pdf"),
    ("halopdf-raster", None, "crates/raster"),
    ("halopdf-interpret", None, "crates/interpret"),
    ("halopdf-syntax", None, "crates/syntax"),
    ("halopdf-jbig2", None, "crates/jbig2"),
    ("halopdf-cmap", None, "crates/cmap"),
    ("halopdf-postscript", None, "crates/postscript"),
];

/// Packages that would be a second reader, and what does their work here.
const REPLACED: &[(&str, &str)] = &[
    ("lopdf", "removed (T1); inspection reads through halopdf-cos"),
    ("hayro", "drawing goes through halopdf-raster"),
    ("hayro-interpret", "drawing goes through halopdf-interpret"),
    ("hayro-syntax", "drawing reads through halopdf-syntax"),
    ("hayro-jbig2", "JBIG2 decodes through halopdf-jbig2"),
    ("hayro-cmap", "CMaps are read by halopdf-cmap"),
    ("hayro-postscript", "CMaps are read by halopdf-postscript"),
];

pub fn run(root: &Path) -> Result<(), String> {
    let output = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .current_dir(root)
        .args(["metadata", "--locked", "--format-version", "1"])
        .output()
        .map_err(|e| format!("cargo metadata: {e}"))?;
    if !output.status.success() {
        return Err(format!("cargo metadata: {}", String::from_utf8_lossy(&output.stderr)));
    }
    let metadata: Value = serde_json::from_slice(&output.stdout).map_err(|e| format!("cargo metadata: {e}"))?;
    validate(root, &metadata)?;
    println!("PDF reader: craft-pdf and the repository's own crates; no lopdf, no published hayro reader");
    Ok(())
}

fn validate(root: &Path, metadata: &Value) -> Result<(), String> {
    let packages = metadata.get("packages").and_then(Value::as_array).ok_or("cargo metadata has no packages")?;
    let one_package = |name: &str| -> Result<&Value, String> {
        let matches: Vec<_> = packages.iter().filter(|p| p.get("name").and_then(Value::as_str) == Some(name)).collect();
        if matches.len() != 1 {
            return Err(format!("{name}: expected one resolved package, found {}", matches.len()));
        }
        matches.first().copied().ok_or_else(|| format!("missing {name}"))
    };
    for &(name, version, folder) in PACKAGES {
        let package = one_package(name)?;
        let field = |key: &str| package.get(key).and_then(Value::as_str);
        // Only a package from outside the repository names a source.
        let ours = package.get("source") == Some(&Value::Null)
            && field("manifest_path").map(Path::new) == Some(root.join(folder).join("Cargo.toml").as_path());
        if version.is_some_and(|v| field("version") != Some(v)) || !ours {
            let (got, manifest, source) = (field("version"), field("manifest_path"), field("source"));
            let version = version.unwrap_or("the workspace's version");
            return Err(format!("{name}: expected {version} from {folder}; got {got:?} from {manifest:?}, source {source:?}"));
        }
    }
    if let Some((name, why)) = REPLACED.iter().find(|(name, _)| packages.iter().any(|p| p.get("name").and_then(Value::as_str) == Some(name))) {
        return Err(format!("{name}: {why}"));
    }
    let nodes = metadata.get("resolve").and_then(|r| r.get("nodes")).and_then(Value::as_array).ok_or("cargo metadata has no resolved nodes")?;
    let shared_id = one_package("craft-pdf")?.get("id").and_then(Value::as_str).ok_or("craft-pdf has no package id")?;
    let node = nodes.iter().find(|n| n.get("id").and_then(Value::as_str) == Some(shared_id)).ok_or("craft-pdf has no resolved node")?;
    let features = node.get("features").and_then(Value::as_array).ok_or("craft-pdf has no resolved features")?;
    let actual: BTreeSet<_> = features.iter().filter_map(Value::as_str).collect();
    let expected: BTreeSet<_> = ["read", "interpret", "raster"].into_iter().collect();
    if !expected.is_subset(&actual) {
        return Err(format!("craft-pdf: expected reader features {expected:?}; got {features:?}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// What `cargo metadata` says of a workspace that meets the rule, with `change` made to its packages.
    fn check(change: impl FnOnce(&mut Vec<Value>)) -> Result<(), String> {
        let root = Path::new("/repo");
        let mut packages: Vec<Value> = PACKAGES
            .iter()
            .map(|(name, version, folder)| json!({ "name": name, "version": version, "id": name, "source": null, "manifest_path": root.join(folder).join("Cargo.toml") }))
            .collect();
        change(&mut packages);
        let nodes = json!([{ "id": "craft-pdf", "features": ["cos", "read", "interpret", "raster"] }]);
        validate(root, &json!({ "packages": packages, "resolve": { "nodes": nodes } }))
    }

    #[test]
    fn the_reader_comes_from_the_repository_only_and_lopdf_stays_out() {
        assert_eq!(check(|_| {}), Ok(()));
        for (name, source) in [("craft-pdf", "git+https://example.org/craft-libs"), ("halopdf-syntax", "registry+https://example.org/index")] {
            let elsewhere = check(|all| all.iter_mut().filter(|p| p["name"] == name).for_each(|p| p["source"] = source.into()));
            assert!(elsewhere.is_err_and(|e| e.contains(name) && e.contains(source)), "{name}");
        }
        let moved = check(|all| all[0]["manifest_path"] = "/elsewhere/pdf/Cargo.toml".into());
        assert!(moved.is_err_and(|e| e.contains("/elsewhere")));
        assert!(check(|all| all[0]["version"] = "0.0.9".into()).is_err_and(|e| e.starts_with("craft-pdf:")));
        assert!(check(|all| all.push(all[0].clone())).is_err_and(|e| e.contains("found 2")));
        for (name, _) in REPLACED {
            assert!(check(|all| all.push(json!({ "name": name }))).is_err_and(|e| e.starts_with(&format!("{name}: "))), "{name}");
        }
    }
}
