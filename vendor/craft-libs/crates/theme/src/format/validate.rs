//! Checking a [`ThemeDef`] against what [`parse`](super::parse) accepts, so that
//! [`write`](super::write) never produces a file that fails to parse.

use std::collections::BTreeMap;

use super::{ErrorKind, FormatError};
use crate::ramp::Mode;
use crate::resolve;
use crate::theme::{Appearance, Contrast, ModePins, PinLayer, Size, TextSize, ThemeDef};
use crate::tokens::ColorToken;

impl ThemeDef {
    /// The reference cycles of this theme, each at the path of a reference on the cycle. Layers
    /// that can apply together are followed together: the theme's pins, its high-contrast pins,
    /// and each app's over them.
    pub(super) fn reference_errors(&self) -> Vec<FormatError> {
        let mut c = Check { errors: Vec::new(), path: Vec::new() };
        c.references(self);
        c.errors
    }
}

struct Check {
    errors: Vec<FormatError>,
    path: Vec<String>,
}

impl Check {
    /// Reports a reference cycle once, at the first reference on it in file order.
    fn references(&mut self, t: &ThemeDef) {
        let before = self.errors.len();
        type Layer<'a> = (Vec<&'a str>, &'a ModePins);
        let theme: Layer = (vec![], &t.pins);
        let theme_high: Layer = (vec!["high_contrast"], &t.high_contrast);
        let mut stacks: Vec<Vec<Layer>> = vec![vec![theme.clone()], vec![theme.clone(), theme_high.clone()]];
        for (id, app) in &t.apps {
            let id = id.as_str();
            let own: Layer = (vec!["apps", id], &app.pins);
            let own_high: Layer = (vec!["apps", id, "high_contrast"], &app.high_contrast);
            stacks.push(vec![theme.clone(), own.clone()]);
            stacks.push(vec![theme.clone(), own, theme_high.clone(), own_high]);
        }
        let mut reported: Vec<Vec<String>> = Vec::new();
        for stack in &stacks {
            for (mode_key, mode) in [("light", Mode::Light), ("dark", Mode::Dark)] {
                // The reference each token ends with, and where it is written.
                let mut effective: BTreeMap<ColorToken, Option<(ColorToken, Vec<String>)>> = BTreeMap::new();
                for (prefix, pins) in stack {
                    let pins = pins.get(mode);
                    for &k in pins.colors.keys() {
                        effective.insert(k, None);
                    }
                    for (&k, &target) in &pins.refs {
                        let path = prefix.iter().map(|s| (*s).to_owned()).chain([mode_key.to_owned(), k.path().to_owned()]).collect();
                        effective.insert(k, Some((target, path)));
                    }
                }
                for (&start, entry) in &effective {
                    let Some((_, path)) = entry else { continue };
                    let mut chain = vec![start];
                    let mut at = start;
                    while let Some(Some((next, _))) = effective.get(&at) {
                        at = *next;
                        if at == start {
                            chain.push(at);
                            let names: Vec<String> = chain.iter().map(|t| t.path().to_owned()).collect();
                            let mut key = names[..names.len() - 1].to_vec();
                            key.sort();
                            if !reported.contains(&key) {
                                reported.push(key);
                                self.errors.push(FormatError { path: path.clone(), kind: ErrorKind::ReferenceCycle { chain: names } });
                            }
                            break;
                        }
                        if chain.contains(&at) {
                            break;
                        }
                        chain.push(at);
                    }
                }
            }
        }
        if self.errors.len() == before {
            self.unsettled_references(t);
        }
    }

    /// Reports references that never settle (see `resolve::settle_references`), once per set of
    /// references, at the first of them. Resolution runs only for themes that have references.
    fn unsettled_references(&mut self, t: &ThemeDef) {
        let has_refs = |m: &ModePins| !m.light.refs.is_empty() || !m.dark.refs.is_empty();
        if !has_refs(&t.pins) && !has_refs(&t.high_contrast) && !t.apps.values().any(|a| has_refs(&a.pins) || has_refs(&a.high_contrast)) {
            return;
        }
        let mut reported: Vec<Vec<String>> = Vec::new();
        let apps = std::iter::once(None).chain(t.apps.keys().map(Some));
        for app in apps {
            for (mode_key, mode) in [("light", Mode::Light), ("dark", Mode::Dark)] {
                if t.variants.mode_for(mode) != mode {
                    continue;
                }
                for contrast in [Contrast::Standard, Contrast::High] {
                    let appearance = Appearance { mode, contrast, size: Size::Compact, text_size: TextSize::Small, reduced_motion: false };
                    let unsettled = resolve::unsettled_references(t, appearance, app);
                    let mut names: Vec<String> = unsettled.iter().map(|&(_, key)| key.path().to_owned()).collect();
                    names.sort();
                    let Some(&(layer, key)) = unsettled.first() else { continue };
                    if reported.contains(&names) {
                        continue;
                    }
                    reported.push(names.clone());
                    let mut path: Vec<String> = match (layer, app) {
                        (PinLayer::Theme, _) => vec![],
                        (PinLayer::ThemeHighContrast, _) => vec!["high_contrast".to_owned()],
                        (PinLayer::App, Some(id)) => vec!["apps".to_owned(), id.as_str().to_owned()],
                        (PinLayer::AppHighContrast, Some(id)) => vec!["apps".to_owned(), id.as_str().to_owned(), "high_contrast".to_owned()],
                        _ => vec![],
                    };
                    path.extend([mode_key.to_owned(), key.path().to_owned()]);
                    self.errors.push(FormatError { path, kind: ErrorKind::ReferenceNeverSettles { tokens: names } });
                }
            }
        }
    }
}
