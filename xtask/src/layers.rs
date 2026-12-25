//! Dependency layering rules (plan/architecture.md §3), enforced by `cargo xtask layers`.
//!
//! The rule engine works on a small, metadata-independent model so it can be unit-tested;
//! `from_metadata` builds that model from `cargo metadata`. (Structure shared with PhotoCraft.)

use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// Regular layered crate.
    Layer(u8),
    /// Layer 0/1 core that may depend only on the workspace crates listed in `STANDALONE_DEPS`.
    Standalone(u8),
    /// Test tooling: dev-dependency only for other crates.
    Testkit,
    /// Binaries, build tooling: exempt.
    Exempt,
}

impl Class {
    fn layer(self) -> Option<u8> {
        match self {
            Class::Layer(l) | Class::Standalone(l) => Some(l),
            Class::Testkit => Some(7),
            Class::Exempt => None,
        }
    }
}

/// Every workspace crate (package name without the `halopdf-` prefix) and its layer.
pub const TABLE: &[(&str, Class)] = &[
    // L0 foundation (standalone, publishable)
    ("geom", Class::Standalone(0)),
    ("cutout", Class::Standalone(0)),
    ("filters", Class::Standalone(0)),
    ("crypt", Class::Standalone(0)),
    ("arlington", Class::Standalone(0)),
    ("prc", Class::Standalone(0)),
    // The renderer's own reader (from hayro): below `cos`, whose stream filters decode JBIG2 with it and whose content
    // parser ends inline images where it does.
    ("postscript", Class::Standalone(0)),
    ("cmap", Class::Standalone(0)),
    ("jbig2", Class::Standalone(0)),
    ("syntax", Class::Standalone(0)),
    // What the office formats are made of (from craft-libs), used by PDF features that read XML or write packages too.
    ("zip", Class::Standalone(0)),
    ("xml", Class::Standalone(0)),
    ("codepage", Class::Standalone(0)),
    // Saving files, paths stored in documents, pictures, colour and signatures (from craft-libs).
    ("atomic", Class::Standalone(0)),
    ("docpath", Class::Standalone(0)),
    ("jpeg", Class::Standalone(0)),
    ("tiff", Class::Standalone(0)),
    ("metadata", Class::Standalone(0)),
    ("image-codecs", Class::Standalone(0)),
    ("stream-codecs", Class::Standalone(0)),
    ("cms", Class::Standalone(0)),
    ("pkcs7", Class::Standalone(0)),
    // Installed fonts, and the fonts a build embeds: interface components that the engine and `fonts` read too.
    ("font-catalog", Class::Standalone(0)),
    ("fonts-build", Class::Standalone(0)),
    // L1 object layer
    ("cos", Class::Standalone(1)),
    // Office documents (from craft-libs), below the exports: each at the lowest layer its dependencies allow
    ("opc", Class::Layer(1)),
    ("math", Class::Layer(1)),
    ("drawingml", Class::Layer(1)),
    ("wordmodel", Class::Layer(2)),
    ("pptx", Class::Layer(2)),
    ("flow", Class::Layer(3)),
    ("docx", Class::Layer(3)),
    ("rtf", Class::Layer(3)),
    // L2 core model
    ("content", Class::Layer(2)),
    ("model", Class::Layer(2)),
    ("color", Class::Layer(2)),
    ("fonts", Class::Layer(2)),
    ("ops", Class::Layer(2)),
    ("interpret", Class::Layer(2)),
    // L3 core services
    ("raster", Class::Layer(3)),
    ("render", Class::Layer(3)),
    ("annot", Class::Layer(3)),
    ("forms", Class::Layer(3)),
    ("ml", Class::Layer(3)),
    // L4 features
    ("edit", Class::Layer(4)),
    ("organize", Class::Layer(4)),
    ("security", Class::Layer(4)),
    ("redact", Class::Layer(4)),
    ("audit", Class::Layer(4)),
    ("xfdf", Class::Layer(4)),
    ("sign", Class::Layer(4)),
    ("ocr", Class::Layer(4)),
    ("create", Class::Layer(4)),
    ("export", Class::Layer(4)),
    ("optimize", Class::Layer(4)),
    ("preflight", Class::Layer(4)),
    ("prepress", Class::Layer(4)),
    ("a11y", Class::Layer(4)),
    ("compare", Class::Layer(4)),
    ("measure", Class::Layer(4)),
    ("search", Class::Layer(4)),
    ("print", Class::Layer(4)),
    ("media", Class::Layer(4)),
    ("ai", Class::Layer(4)),
    // L5 interaction
    ("viewport", Class::Layer(5)),
    ("tools", Class::Layer(5)),
    // L6 façade
    ("engine", Class::Layer(6)),
    // L7 platform + frontends
    ("platform", Class::Layer(7)),
    ("ui-common", Class::Layer(7)),
    ("ui-egui", Class::Layer(7)),
    // Interface components (crates/ui, from craft-libs); `UI_PARTS` says which may use which
    ("craft", Class::Layer(7)),
    ("behavior", Class::Layer(7)),
    ("browse", Class::Layer(7)),
    ("color-ui", Class::Layer(7)),
    ("desktop", Class::Layer(7)),
    ("dialogs", Class::Layer(7)),
    ("draw", Class::Layer(7)),
    ("font-manager", Class::Layer(7)),
    ("host", Class::Layer(7)),
    ("i18n", Class::Layer(7)),
    ("imaging", Class::Layer(7)),
    ("keymap", Class::Layer(7)),
    ("menu", Class::Layer(7)),
    ("pages", Class::Layer(7)),
    ("quit", Class::Layer(7)),
    ("review", Class::Layer(7)),
    ("settings", Class::Layer(7)),
    ("svg", Class::Layer(7)),
    ("system-print", Class::Layer(7)),
    ("text", Class::Layer(7)),
    ("theme", Class::Layer(7)),
    ("tracked", Class::Layer(7)),
    ("ui", Class::Layer(7)),
    ("ui-canvas", Class::Layer(7)),
    ("ui-contract", Class::Layer(7)),
    ("ui-macros", Class::Layer(7)),
    ("ui-panels", Class::Layer(7)),
    ("ui-patterns", Class::Layer(7)),
    ("ui-shell", Class::Layer(7)),
    ("ui-widgets", Class::Layer(7)),
    ("web-api", Class::Layer(7)),
    ("web-host", Class::Layer(7)),
    ("win32", Class::Layer(7)),
    ("window", Class::Layer(7)),
    // test support
    ("fonts-build-consumer", Class::Testkit),
    ("ui-test-kit", Class::Testkit),
    ("testkit", Class::Testkit),
    ("oracle", Class::Testkit),
    // L8 apps + tooling
    ("halopdf", Class::Exempt),
    ("build-unify", Class::Exempt),
    ("web", Class::Exempt),
    ("ocr-worker", Class::Exempt),
    ("xtask", Class::Exempt),
];

/// Workspace crates a standalone crate may use (architecture §3 rule 3: `cos → filters, crypt, geom`, and the renderer's
/// reader, which its tests read what it writes with; `cutout`'s tests read pictures).
pub const STANDALONE_DEPS: &[(&str, &[&str])] = &[
    ("cos", &["filters", "crypt", "geom", "syntax"]),
    ("cmap", &["postscript"]),
    ("syntax", &["jbig2"]),
    ("stream-codecs", &["jbig2"]),
    ("filters", &["stream-codecs"]),
    ("image-codecs", &["jpeg", "metadata"]),
    ("cutout", &["image-codecs"]),
];

/// Allowed same-layer edges (architecture §3 rule 1).
pub const SIDEWAYS: &[(&str, &str)] = &[
    ("cmap", "postscript"),
    ("syntax", "jbig2"),
    ("stream-codecs", "jbig2"),
    ("filters", "stream-codecs"),
    ("image-codecs", "jpeg"),
    ("image-codecs", "metadata"),
    // Only its tests and an example, to read pictures.
    ("cutout", "image-codecs"),
    ("render", "raster"),
    // What the names in content stand for is asked page by page.
    ("content", "model"),
    // RTF is read into and written from the flow model, and `export` (L4) needs it a layer below itself.
    ("rtf", "flow"),
    ("redact", "edit"),
    ("audit", "edit"),
    ("a11y", "preflight"),
    ("prepress", "preflight"),
    ("export", "ocr"),
    ("sign", "security"),
    ("ui-egui", "ui-common"),
    ("ui-egui", "platform"),
];

/// The interface components and the workspace crates each may use outside its tests. `ui-egui` may use all of them, the
/// crates below the interface none, but for `print`, which hands jobs to the system through `system-print`.
pub const UI_PARTS: &[(&str, &[&str])] = &[
    ("behavior", &["host", "keymap", "theme", "tracked", "ui-macros"]),
    ("browse", &["desktop", "host"]),
    ("color-ui", &["behavior", "cms", "host", "i18n", "settings", "theme", "ui"]),
    (
        "craft",
        &[
            "atomic",
            "behavior",
            "browse",
            "color-ui",
            "desktop",
            "dialogs",
            "docpath",
            "draw",
            "font-catalog",
            "font-manager",
            "host",
            "i18n",
            "imaging",
            "keymap",
            "menu",
            "pages",
            "quit",
            "review",
            "settings",
            "svg",
            "system-print",
            "text",
            "theme",
            "tracked",
            "ui",
            "web-api",
            "web-host",
            "window",
        ],
    ),
    ("desktop", &["atomic", "docpath", "host", "theme"]),
    ("dialogs", &["atomic", "behavior", "browse", "desktop", "host", "i18n", "ui"]),
    ("draw", &["behavior", "keymap", "theme", "ui"]),
    ("font-manager", &["behavior", "font-catalog", "fonts-build", "host", "i18n", "theme", "ui"]),
    ("host", &["i18n"]),
    ("i18n", &[]),
    ("imaging", &["behavior", "host", "ui"]),
    ("keymap", &["host", "i18n", "tracked", "ui-macros"]),
    ("menu", &["behavior", "host", "i18n", "keymap", "quit", "theme", "ui", "window"]),
    ("pages", &["behavior", "keymap", "theme", "ui"]),
    ("quit", &[]),
    ("review", &["behavior", "host", "i18n", "keymap", "theme", "ui"]),
    ("settings", &["atomic", "host"]),
    ("svg", &[]),
    ("system-print", &["behavior", "host", "theme", "ui"]),
    ("text", &["behavior", "keymap", "theme", "ui"]),
    ("theme", &["tracked", "ui-macros"]),
    ("tracked", &[]),
    ("ui", &["ui-canvas", "ui-contract", "ui-panels", "ui-patterns", "ui-shell", "ui-widgets"]),
    ("ui-canvas", &["behavior", "i18n", "keymap", "theme", "ui-macros", "ui-panels"]),
    (
        "ui-contract",
        &[
            "behavior",
            "codepage",
            "desktop",
            "font-catalog",
            "fonts-build",
            "host",
            "i18n",
            "keymap",
            "quit",
            "settings",
            "svg",
            "theme",
            "tracked",
            "ui-macros",
            "window",
        ],
    ),
    ("ui-macros", &[]),
    ("ui-panels", &["behavior", "host", "i18n", "keymap", "quit", "theme", "ui-macros", "ui-widgets"]),
    ("ui-patterns", &["behavior", "host", "i18n", "keymap", "theme", "ui-macros", "ui-panels"]),
    ("ui-shell", &["behavior", "host", "i18n", "svg", "theme", "ui-macros", "ui-panels", "window"]),
    ("ui-test-kit", &["behavior", "host", "ui-contract"]),
    ("ui-widgets", &["behavior", "host", "i18n", "keymap", "svg", "theme", "ui-contract", "ui-macros"]),
    ("web-api", &[]),
    ("web-host", &["desktop", "host"]),
    ("win32", &[]),
    ("window", &["atomic", "behavior", "host", "settings", "win32"]),
];

/// The workspace crates the interface may use outside its tests: all that reads or changes a document goes through `engine`.
/// `render` is here for what a page is drawn with, `ocr` for its models.
pub const UI_DEPS: &[&str] = &["engine", "fonts", "ocr", "platform", "render"];

/// External crates that constitute a UI toolkit / windowing dependency (prefix match with `*`).
pub const UI_CRATES: &[&str] = &["egui", "eframe", "winit", "egui_kittest", "egui_extras", "egui_dock", "egui_tiles", "rfd", "wgpu*"];
pub const UI_MIN_LAYER: u8 = 7;

pub fn short_name(pkg: &str) -> &str {
    pkg.strip_prefix("halopdf-").unwrap_or(pkg)
}

pub fn classify(pkg: &str) -> Option<Class> {
    let s = short_name(pkg);
    TABLE.iter().find(|(n, _)| *n == s).map(|(_, c)| *c)
}

fn is_ui_crate(name: &str) -> bool {
    UI_CRATES.iter().any(|p| match p.strip_suffix('*') {
        Some(prefix) => name.starts_with(prefix),
        None => name == *p,
    })
}

fn sideways_allowed(from: &str, to: &str) -> bool {
    SIDEWAYS.contains(&(short_name(from), short_name(to)))
}

/// The crates an interface component may use; `None` for any other crate.
fn part(name: &str) -> Option<&'static [&'static str]> {
    UI_PARTS.iter().find(|(n, _)| *n == short_name(name)).map(|(_, may)| *may)
}

fn standalone_allowed(from: &str, to: &str) -> bool {
    STANDALONE_DEPS.iter().any(|(f, ok)| *f == short_name(from) && ok.contains(&short_name(to)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DepKind {
    Normal,
    Dev,
    Build,
}

#[derive(Debug, Clone)]
pub struct Dep {
    pub name: String,
    pub kind: DepKind,
    pub workspace: bool,
}

#[derive(Debug, Clone)]
pub struct Crate {
    pub name: String,
    pub deps: Vec<Dep>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Violation {
    Unregistered { krate: String },
    Upward { krate: String, dep: String, from: u8, to: u8, kind: DepKind },
    StandaloneHasWorkspaceDep { krate: String, dep: String },
    TestkitAsNormalDep { krate: String, dep: String },
    UiBelowL7 { krate: String, dep: String, layer: u8 },
    PastEngine { krate: String, dep: String },
    UnlistedPart { krate: String, dep: String },
}

impl std::fmt::Display for Violation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Violation::Unregistered { krate } => {
                write!(f, "{krate}: unknown workspace crate; register it in xtask/src/layers.rs TABLE (plan/architecture.md §3)")
            }
            Violation::Upward { krate, dep, from, to, kind } => {
                write!(f, "{krate} (L{from}) -> {dep} (L{to}) [{kind:?}]: may only depend on lower layers (or an allowed sideways edge)")
            }
            Violation::StandaloneHasWorkspaceDep { krate, dep } => write!(f, "{krate}: standalone crate must not depend on workspace crate {dep}"),
            Violation::TestkitAsNormalDep { krate, dep } => write!(f, "{krate}: {dep} may only be a dev-dependency"),
            Violation::UiBelowL7 { krate, dep, layer } => {
                write!(f, "{krate} (L{layer}) depends on UI crate `{dep}`; UI toolkits are only allowed in L7+")
            }
            Violation::PastEngine { krate, dep } => {
                write!(f, "{krate}: {dep} is reached through halopdf-engine; only the tests may depend on it")
            }
            Violation::UnlistedPart { krate, dep } => {
                write!(f, "{krate}: an interface component uses only the crates UI_PARTS in xtask/src/layers.rs gives it, not {dep}")
            }
        }
    }
}

/// Layer and testkit rules for one dependency of `c` that is itself a workspace crate.
fn check_workspace_dep(c: &Crate, class: Class, layer: u8, d: &Dep, out: &mut Vec<Violation>) {
    let dep_class = classify(&d.name);
    // Test support is a dev-dependency only (`Class::Testkit`) and so never reaches
    // the product graph a standalone crate publishes. Checking it against the
    // standalone allow-list would stop `cos` using the shared oracles in its own
    // tests, which is the one thing those crates exist for.
    let testkit_dev = dep_class == Some(Class::Testkit) && d.kind == DepKind::Dev;
    if matches!(class, Class::Standalone(_)) && !testkit_dev && !standalone_allowed(&c.name, &d.name) {
        out.push(Violation::StandaloneHasWorkspaceDep { krate: c.name.clone(), dep: d.name.clone() });
        return;
    }
    if let Some(may) = part(&c.name) {
        if d.kind != DepKind::Dev && !may.contains(&short_name(&d.name)) {
            out.push(Violation::UnlistedPart { krate: c.name.clone(), dep: d.name.clone() });
        }
        return;
    }
    let to_part = part(&d.name).is_some();
    if to_part && (short_name(&c.name) == "ui-egui" || (short_name(&c.name), short_name(&d.name)) == ("print", "system-print")) {
        return;
    }
    match dep_class {
        None => {}
        Some(Class::Layer(_) | Class::Standalone(_))
            if short_name(&c.name) == "ui-egui" && d.kind != DepKind::Dev && !UI_DEPS.contains(&short_name(&d.name)) =>
        {
            out.push(Violation::PastEngine { krate: c.name.clone(), dep: d.name.clone() });
        }
        Some(Class::Testkit) if d.kind != DepKind::Dev && class != Class::Testkit => {
            out.push(Violation::TestkitAsNormalDep { krate: c.name.clone(), dep: d.name.clone() });
        }
        Some(Class::Testkit) => {}
        Some(dc) => {
            let to = dc.layer().unwrap_or(u8::MAX);
            let ok = to < layer || (to == layer && sideways_allowed(&c.name, &d.name));
            if !ok {
                out.push(Violation::Upward { krate: c.name.clone(), dep: d.name.clone(), from: layer, to: to.min(8), kind: d.kind });
            }
        }
    }
}

pub fn check(crates: &[Crate]) -> Vec<Violation> {
    let mut out = Vec::new();
    for c in crates {
        let Some(class) = classify(&c.name) else {
            out.push(Violation::Unregistered { krate: c.name.clone() });
            continue;
        };
        if class == Class::Exempt {
            continue;
        }
        let layer = class.layer().unwrap_or(0);
        for d in &c.deps {
            if d.name == c.name {
                continue;
            }
            if d.workspace {
                check_workspace_dep(c, class, layer, d, &mut out);
            } else if layer < UI_MIN_LAYER && is_ui_crate(&d.name) && !(class == Class::Testkit || d.kind == DepKind::Dev && d.name == "egui_kittest")
            {
                out.push(Violation::UiBelowL7 { krate: c.name.clone(), dep: d.name.clone(), layer });
            }
        }
    }
    out.sort_by_key(ToString::to_string);
    out.dedup();
    out
}

pub fn from_metadata(meta: &Value) -> Result<Vec<Crate>, String> {
    let pkgs = meta["packages"].as_array().ok_or("metadata: no packages array")?;
    let members: Vec<&str> = pkgs.iter().filter_map(|p| p["name"].as_str()).collect();
    let mut out = Vec::new();
    for p in pkgs {
        let name = p["name"].as_str().ok_or("package without name")?.to_owned();
        let mut deps = Vec::new();
        for d in p["dependencies"].as_array().into_iter().flatten() {
            let dname = d["name"].as_str().unwrap_or_default().to_owned();
            let kind = match d["kind"].as_str() {
                Some("dev") => DepKind::Dev,
                Some("build") => DepKind::Build,
                _ => DepKind::Normal,
            };
            let workspace = members.contains(&dname.as_str());
            deps.push(Dep { name: dname, kind, workspace });
        }
        out.push(Crate { name, deps });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

pub fn describe(class: Option<Class>) -> String {
    match class {
        Some(Class::Layer(l)) => format!("L{l}"),
        Some(Class::Standalone(l)) => format!("L{l} standalone"),
        Some(Class::Testkit) => "test support".into(),
        Some(Class::Exempt) => "exempt".into(),
        None => "UNREGISTERED".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::DepKind::*;
    use super::*;

    fn c(name: &str, deps: &[(&str, DepKind, bool)]) -> Crate {
        Crate { name: name.into(), deps: deps.iter().map(|(n, k, w)| Dep { name: (*n).into(), kind: *k, workspace: *w }).collect() }
    }

    #[test]
    fn current_graph_shape_passes() {
        let g = [
            c("halopdf-geom", &[]),
            c("halopdf-print", &[("halopdf-system-print", Normal, true)]),
            c("halopdf-engine", &[("halopdf-render", Normal, true)]),
            c(
                "halopdf-ui-egui",
                &[("halopdf-engine", Normal, true), ("halopdf-ui", Normal, true), ("egui", Normal, false), ("egui_kittest", Dev, false)],
            ),
            c("halopdf", &[("halopdf-ui-egui", Normal, true)]),
        ];
        assert!(check(&g).is_empty(), "{:?}", check(&g));
    }

    #[test]
    fn upward_and_sideways_edges_flagged() {
        let v = check(&[c("halopdf-model", &[("halopdf-engine", Normal, true)])]);
        assert!(matches!(v[..], [Violation::Upward { from: 2, to: 6, .. }]));
        let v = check(&[c("halopdf-forms", &[("halopdf-render", Normal, true)])]);
        assert!(matches!(v[..], [Violation::Upward { from: 3, to: 3, .. }]));
    }

    #[test]
    fn listed_sideways_edges_allowed() {
        assert!(check(&[c("halopdf-redact", &[("halopdf-edit", Normal, true)])]).is_empty());
        assert!(!check(&[c("halopdf-edit", &[("halopdf-redact", Normal, true)])]).is_empty());
    }

    #[test]
    fn cos_may_use_only_its_listed_foundation() {
        assert!(check(&[c("halopdf-cos", &[("halopdf-filters", Normal, true), ("halopdf-crypt", Normal, true)])]).is_empty());
        let v = check(&[c("halopdf-cos", &[("halopdf-arlington", Normal, true)])]);
        assert!(matches!(v[..], [Violation::StandaloneHasWorkspaceDep { .. }]));
        let v = check(&[c("halopdf-filters", &[("halopdf-geom", Normal, true)])]);
        assert!(matches!(v[..], [Violation::StandaloneHasWorkspaceDep { .. }]));
    }

    #[test]
    fn ui_crates_below_l7_flagged() {
        for dep in ["egui", "eframe", "winit", "rfd", "wgpu", "wgpu-core", "egui_dock"] {
            let v = check(&[c("halopdf-engine", &[(dep, Normal, false)])]);
            assert!(matches!(v[..], [Violation::UiBelowL7 { layer: 6, .. }]), "{dep}");
        }
        assert!(check(&[c("halopdf-platform", &[("winit", Normal, false)])]).is_empty());
    }

    #[test]
    fn interface_components_stay_above_the_engine_and_use_what_is_listed() {
        for below in ["halopdf-engine", "halopdf-render", "halopdf-fonts"] {
            let v = check(&[c(below, &[("halopdf-ui", Normal, true)])]);
            assert!(matches!(v[..], [Violation::Upward { to: 7, .. }]), "{below}: {v:?}");
        }
        assert!(!check(&[c("halopdf-export", &[("halopdf-system-print", Normal, true)])]).is_empty());
        for (dep, kind, allowed) in [
            ("halopdf-theme", Normal, true),
            ("halopdf-ui-widgets", Normal, false),
            ("halopdf-ui-widgets", Dev, true),
            ("halopdf-engine", Normal, false),
        ] {
            let found = check(&[c("halopdf-behavior", &[(dep, kind, true)])]);
            let expected = if allowed { vec![] } else { vec![Violation::UnlistedPart { krate: "halopdf-behavior".into(), dep: dep.into() }] };
            assert_eq!(found, expected, "{dep}");
        }
        // The first of two rows would win.
        for (i, (name, _)) in TABLE.iter().enumerate() {
            assert!(!TABLE[..i].iter().any(|(n, _)| n == name), "{name} is listed twice");
        }
        // A component left out of the list would be held to nothing.
        let first = TABLE.iter().position(|(n, _)| *n == "craft").unwrap();
        let listed = |class: Class| matches!(class, Class::Layer(7));
        for (name, _) in TABLE[first..].iter().take_while(|(_, class)| listed(*class)) {
            assert!(part(name).is_some(), "{name}");
        }
    }

    #[test]
    fn the_interface_goes_through_the_engine() {
        for (dep, kind, allowed) in
            [("halopdf-cos", Normal, false), ("halopdf-edit", Normal, false), ("halopdf-cos", Dev, true), ("halopdf-render", Normal, true)]
        {
            let found = check(&[c("halopdf-ui-egui", &[(dep, kind, true)])]);
            let expected = if allowed { vec![] } else { vec![Violation::PastEngine { krate: "halopdf-ui-egui".into(), dep: dep.into() }] };
            assert_eq!(found, expected, "{dep}");
        }
        assert!(check(&[c("halopdf-engine", &[("halopdf-cos", Normal, true)])]).is_empty());
    }

    #[test]
    fn test_support_only_as_dev_dependency() {
        let v = check(&[c("halopdf-cos", &[("halopdf-testkit", Normal, true)])]);
        assert!(!v.is_empty());
        assert!(check(&[c("halopdf-render", &[("halopdf-oracle", Dev, true)])]).is_empty());
        let v = check(&[c("halopdf-render", &[("halopdf-oracle", Normal, true)])]);
        assert!(matches!(v[..], [Violation::TestkitAsNormalDep { .. }]));

        // A standalone crate may use test support in its own tests: a dev-dependency is not part
        // of the graph the standalone rule protects. `cos` is where the qpdf oracle is needed.
        assert!(check(&[c("halopdf-cos", &[("halopdf-oracle", Dev, true)])]).is_empty());
        assert!(check(&[c("halopdf-geom", &[("halopdf-testkit", Dev, true)])]).is_empty());
        // ...but only as a dev-dependency, and only for test support. Product crates are still
        // off-limits to a standalone crate however they are depended on.
        let v = check(&[c("halopdf-cos", &[("halopdf-oracle", Normal, true)])]);
        assert!(matches!(v[..], [Violation::StandaloneHasWorkspaceDep { .. }]), "{v:?}");
        let v = check(&[c("halopdf-cos", &[("halopdf-model", Dev, true)])]);
        assert!(matches!(v[..], [Violation::StandaloneHasWorkspaceDep { .. }]), "{v:?}");
    }

    #[test]
    fn unregistered_crate_is_error() {
        let v = check(&[c("halopdf-mystery", &[])]);
        assert!(matches!(&v[..], [Violation::Unregistered { krate }] if krate == "halopdf-mystery"));
    }

    #[test]
    fn apps_exempt() {
        for app in ["halopdf", "xtask"] {
            assert!(check(&[c(app, &[("egui", Normal, false), ("halopdf-ui-egui", Normal, true)])]).is_empty());
        }
    }
}
