//! Making the app the system's default for its file types, and reading the paths the system
//! hands it when it is (N10.04).
//!
//! The installers register an app for its types without taking over the defaults (WordCraft's
//! `.wxs`, the `.desktop` file's `MimeType=`, `Info.plist`). [`make_default`] is the button in
//! Preferences that does it when the user asks:
//!
//! - **Windows** doesn't let apps set defaults: it opens Settings › Default apps on the app's
//!   page (`ms-settings:defaultapps?registeredAppMachine=<Name>`; Windows 10 ignores the query
//!   and shows the list), where the user picks the app per type: [`DefaultApp::SettingsOpened`].
//! - **Linux and BSD**: `xdg-mime default <desktop id> <types>`, which writes the user's
//!   `mimeapps.list`: [`DefaultApp::MadeDefault`]. Only when the desktop entry is installed
//!   (deb, rpm, Flatpak; a bare AppImage has none), and not from inside a Flatpak sandbox, which
//!   can't change the host's defaults.
//! - **macOS** has no API for it here: [`make_default`] answers [`DefaultAppError::Unsupported`]
//!   and the app's Preferences explain Finder's Get Info › Change All.
//!
//! Only a button may call it, never a command: nothing programmatic (automation, macros) changes
//! system defaults (WordCraft's rule).
//!
//! [`path_from_arg`] and [`rejoin_split_paths`] read what a launcher passes once the app is the
//! default (`file://` URIs from GNOME Files, unquoted paths with spaces from Windows programs).

/// The path in one launch argument. A local `file://` URI (`file:///path`,
/// `file://localhost/path`, `file:///C:/x.pdf` on Windows) is percent-decoded to a path, since
/// GNOME Files and Dolphin only treat an app as a default handler when its `Exec` takes URIs
/// (`%U`). Other schemes, URIs naming another host and plain paths pass through unchanged, as
/// does a URI whose decoded bytes aren't UTF-8.
// pdfcraft: apps/pdfcraft/src/main.rs:141 path_from_arg
pub fn path_from_arg(arg: String) -> String {
    let Some(rest) = arg.strip_prefix("file://") else { return arg };
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    if !rest.starts_with('/') {
        return arg;
    }
    // `rest` starts with the one-byte '/', so byte 1 is a char boundary.
    let rest = if cfg!(windows) && rest.as_bytes().get(2) == Some(&b':') { &rest[1..] } else { rest };
    let mut out = Vec::with_capacity(rest.len());
    let mut bytes = rest.bytes();
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let hex = bytes.clone().take(2).collect::<Vec<u8>>();
            if let Some(byte) = std::str::from_utf8(&hex).ok().filter(|h| h.len() == 2).and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(byte);
                bytes.nth(1);
                continue;
            }
        }
        out.push(b);
    }
    String::from_utf8(out).unwrap_or(arg)
}
