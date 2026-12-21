//! Windows only: embed the app icon and version info (VERSIONINFO) into `halopdf.exe`, so it
//! shows in Explorer, the taskbar, the Start menu and Alt-Tab. A separate PDF document icon
//! uses resource ID 2; the installer references it as `halopdf.exe,-2`.
//!
//! The build channel comes from `HALOPDF_BUILD_CHANNEL`: `nightly-v1` compiles a Nightly build
//! with its own icon and version, `stable`/unset is the stable build, and anything else is refused
//! rather than silently producing a stable binary with a nightly name.
//!
//! On every other target the Windows resource step does nothing. A missing resource compiler is a
//! warning, so a cross-compile from macOS or Linux still links, unless `HALOPDF_REQUIRE_WINRES=1`
//! turns it into an error (for release builds).

#[path = "src/build_channel.rs"]
mod build_channel;
#[path = "src/windows_manifest.rs"]
mod windows_manifest;

/// The in-box DLLs only printing uses (Windows.Data.Pdf draws the job, prntvpt reads the
/// driver's print capabilities). Trimmed Windows installations (NTLite) can lack them, and a
/// load-time import of a missing DLL stops the program before `main` (#2630). Delay-loaded, they
/// load on the first print; `halopdf_print::spool` checks they exist before calling in.
/// Same list in `apps/halopdf{,-cli}/build.rs`, `crates/print/build.rs` and `crates/print/src/spool.rs`.
const DELAY_LOADED: [&str; 2] = ["windows.data.pdf.dll", "prntvpt.dll"];

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/build_channel.rs");
    println!("cargo:rerun-if-changed=../../assets/app-icon/halopdf.ico");
    println!("cargo:rerun-if-changed=../../assets/app-icon/halopdf-nightly.ico");
    println!("cargo:rerun-if-changed=../../assets/app-icon/halopdf-document.ico");
    println!("cargo:rerun-if-changed=src/windows_manifest.rs");
    println!("cargo:rerun-if-env-changed=HALOPDF_REQUIRE_WINRES");
    println!("cargo:rerun-if-env-changed=HALOPDF_BUILD_SHA");
    println!("cargo:rerun-if-env-changed=HALOPDF_BUILD_CHANNEL");
    println!("cargo:rerun-if-env-changed=HALOPDF_VERSION");
    println!("cargo:rustc-check-cfg=cfg(halopdf_nightly_v1)");
    let nightly = match std::env::var("HALOPDF_BUILD_CHANNEL").as_deref() {
        Ok("nightly-v1") => {
            println!("cargo:rustc-cfg=halopdf_nightly_v1");
            true
        }
        // An empty value (an unset CI input) means the default stable build.
        Ok("stable" | "") | Err(std::env::VarError::NotPresent) => false,
        _ => {
            eprintln!("unsupported HALOPDF_BUILD_CHANNEL (expected stable or nightly-v1)");
            std::process::exit(1);
        }
    };
    let built_version = if nightly {
        match std::env::var("HALOPDF_VERSION") {
            Ok(version) if build_channel::is_nightly_version(&version) => version,
            _ => {
                eprintln!("nightly-v1 requires an explicit HALOPDF_VERSION feed identity");
                std::process::exit(1);
            }
        }
    } else {
        std::env::var("CARGO_PKG_VERSION").unwrap_or_default()
    };
    println!("cargo:rustc-env=HALOPDF_BUILT_VERSION={built_version}");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        for dll in DELAY_LOADED {
            println!("cargo:rustc-link-arg-bins=/DELAYLOAD:{dll}");
        }
        println!("cargo:rustc-link-arg-bins=delayimp.lib");
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon(build_channel::windows_icon_path(nightly))
        .set_manifest(windows_manifest::WINDOWS_MANIFEST)
        .set("ProductName", if nightly { "HaloPDF Nightly" } else { "HaloPDF" })
        .set("FileDescription", if nightly { "HaloPDF Nightly PDF workbench" } else { "HaloPDF PDF workbench" })
        .set("LegalCopyright", "Copyright (c) the PdfCraft and HaloPDF contributors. MIT OR Apache-2.0.")
        .set("OriginalFilename", "halopdf.exe")
        .set("InternalName", "halopdf");
    if nightly {
        // The Launcher verifies the PE ProductVersion against the exact feed identity, not FileVersion.
        res.set("ProductVersion", &built_version);
    } else {
        res.set_icon_with_id("../../assets/app-icon/halopdf-document.ico", "2");
    }
    if let Err(e) = res.compile() {
        if std::env::var_os("HALOPDF_REQUIRE_WINRES").is_some() {
            println!("cargo::error=embedding Windows resources failed: {e}");
            return;
        }
        println!("cargo:warning=halopdf.exe built without icon/version resources: {e}");
    }
}
