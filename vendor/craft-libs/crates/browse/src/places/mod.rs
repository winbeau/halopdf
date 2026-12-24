//! Folders for a file chooser: the standard folders and volumes, and lazy folder listings ([`FolderCache`]). Folder access
//! goes only through [`Directories`]; [`SystemDirectories`] is desktop-only.

mod cache;
mod directories;
#[cfg(test)]
pub(crate) mod tests;

use std::path::Path;

pub use cache::{Entries, FolderCache, Listing};
#[cfg(not(target_arch = "wasm32"))]
pub use directories::SystemDirectories;
pub use directories::{Directories, Entry, FakeDirectories, Folder, FolderEntries, StandardFolder, Volume};

/// Whether `a` and `b` name the same folder however they are spelled: compared by their folder
/// key (separators `/`, `.` folded, no trailing separator; lower case on Windows and macOS, whose
/// file systems usually ignore case). Lexical, no I/O.
pub fn same_folder(a: &Path, b: &Path) -> bool {
    // lightcraft: crates/ui-egui/src/panels/left/local.rs:117 (`same_folder` over `folder_key`).
    a == b || folder_key(a) == folder_key(b)
}

/// Whether `path` is `root` or lies inside it, by the same folder key as [`same_folder`].
pub fn folder_within(path: &Path, root: &Path) -> bool {
    // lightcraft: crates/catalog/src/query.rs:692 (`folder_within`).
    key_within(&folder_key(path), &folder_key(root))
}

/// A folder path's identity: `/` and `\\` are both separators, repeated separators, `.` and a
/// trailing separator are dropped, `..` is resolved lexically, a Windows verbatim prefix (`\\?\`)
/// is removed and the drive letter lower-cased; on Windows and macOS (usually case-insensitive
/// file names) the whole path is lower-cased.
// lightcraft: crates/catalog/src/query.rs:645 (`split_path`) and :684 (`folder_key`).
fn folder_key(path: &Path) -> String {
    let mut s = path.to_string_lossy().replace('\\', "/");
    if let Some(rest) = s.strip_prefix("//?/").or_else(|| s.strip_prefix("//./")) {
        s = match rest.strip_prefix("UNC/") {
            Some(unc) => format!("//{unc}"),
            None => rest.to_string(),
        };
    }
    let (prefix, rest) = if let Some(unc) = s.strip_prefix("//").filter(|u| !u.is_empty() && !u.starts_with('/')) {
        let mut segs = unc.split('/').filter(|x| !x.is_empty());
        let (server, share) = (segs.next().unwrap_or(""), segs.next().unwrap_or(""));
        (format!("//{server}/{share}"), segs.collect::<Vec<_>>().join("/"))
    } else if matches!(s.as_bytes(), [a, b':', ..] if a.is_ascii_alphabetic()) {
        (s[..2].to_ascii_lowercase(), s[2..].to_string())
    } else {
        (String::new(), s.clone())
    };
    let absolute = rest.starts_with('/') || !prefix.is_empty();
    let mut parts: Vec<&str> = Vec::new();
    for c in rest.split('/') {
        match c {
            "" | "." => {}
            ".." if parts.last().is_some_and(|p| *p != "..") => {
                parts.pop();
            }
            ".." if absolute => {}
            c => parts.push(c),
        }
    }
    let key = if absolute { format!("{prefix}/{}", parts.join("/")) } else { parts.join("/") };
    if cfg!(any(windows, target_os = "macos")) { key.to_lowercase() } else { key }
}

/// Whether the folder key `p` is the key `r` or lies inside it.
// lightcraft: crates/catalog/src/query.rs:730 (`key_within`).
fn key_within(p: &str, r: &str) -> bool {
    // `.` or `a/..` name no folder: not "everything"
    if r.is_empty() {
        return false;
    }
    // a disk's root key ends in `/` (`c:/`, `//srv/share/`), a folder's does not: same folder
    let (p, r) = (p.trim_end_matches('/'), r.trim_end_matches('/'));
    p == r || p.strip_prefix(r).is_some_and(|rest| rest.starts_with('/'))
}
