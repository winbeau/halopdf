//! Keep one PDF reader in the dependency graph, the repository's own crates, and lopdf and the published hayro
//! crates they came from out of it (inspection reads through the document model).

use std::path::Path;
use std::process::Command;

use serde_json::Value;

/// The reader's packages: name, and folder in the repository.
const PACKAGES: &[(&str, &str)] = &[
    ("halopdf-raster", "crates/raster"),
    ("halopdf-interpret", "crates/interpret"),
    ("halopdf-syntax", "crates/syntax"),
    ("halopdf-jbig2", "crates/jbig2"),
    ("halopdf-cmap", "crates/cmap"),
    ("halopdf-postscript", "crates/postscript"),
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
    println!("PDF reader: the repository's own crates; no lopdf, no published hayro reader");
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
    for &(name, folder) in PACKAGES {
        let package = one_package(name)?;
        let field = |key: &str| package.get(key).and_then(Value::as_str);
        // Only a package from outside the repository names a source.
        let ours = package.get("source") == Some(&Value::Null)
            && field("manifest_path").map(Path::new) == Some(root.join(folder).join("Cargo.toml").as_path());
        if !ours {
            let (manifest, source) = (field("manifest_path"), field("source"));
            return Err(format!("{name}: expected the one in {folder}; got {manifest:?}, source {source:?}"));
        }
    }
    if let Some((name, why)) = REPLACED.iter().find(|(name, _)| packages.iter().any(|p| p.get("name").and_then(Value::as_str) == Some(name))) {
        return Err(format!("{name}: {why}"));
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
            .map(|(name, folder)| json!({ "name": name, "version": "0.23.1", "id": name, "source": null, "manifest_path": root.join(folder).join("Cargo.toml") }))
            .collect();
        change(&mut packages);
        validate(root, &json!({ "packages": packages }))
    }

    #[test]
    fn the_reader_comes_from_the_repository_only_and_lopdf_stays_out() {
        assert_eq!(check(|_| {}), Ok(()));
        for (name, source) in [("halopdf-raster", "git+https://example.org/craft-libs"), ("halopdf-syntax", "registry+https://example.org/index")] {
            let elsewhere = check(|all| all.iter_mut().filter(|p| p["name"] == name).for_each(|p| p["source"] = source.into()));
            assert!(elsewhere.is_err_and(|e| e.contains(name) && e.contains(source)), "{name}");
        }
        let moved = check(|all| all[0]["manifest_path"] = "/elsewhere/pdf/Cargo.toml".into());
        assert!(moved.is_err_and(|e| e.contains("/elsewhere")));
        assert!(check(|all| all.push(all[0].clone())).is_err_and(|e| e.contains("found 2")));
        for (name, _) in REPLACED {
            assert!(check(|all| all.push(json!({ "name": name }))).is_err_and(|e| e.starts_with(&format!("{name}: "))), "{name}");
        }
    }
}
