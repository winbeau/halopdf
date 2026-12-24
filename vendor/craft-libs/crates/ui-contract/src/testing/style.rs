//! Style and paint helpers: token sets, a `StyleCx`, the style cache and a `Draw` over a frame.

use crate::runtime::pass_state;
use crate::style::{ComponentStyle, StyleKey};
use craft_theme::ControlSize;
use egui::Context;

/// The base id of the face painted for `part` of the composite `id`.
pub fn face_id(composite: &str, part: craft_behavior::PartRef) -> egui::Id {
    crate::primitives::face_id(crate::runtime::egui::memory::unique(composite), part)
}

/// Reports `scale` as the OS's text scale on `ctx` (`None`: no scaling), as a desktop source would;
/// [`crate::runtime::env::system_text_scale`] answers it.
pub fn report_os_text_scale(ctx: &Context, scale: Option<f32>) {
    crate::runtime::env::system::report_text_scale(ctx, scale);
}

/// A resolved style as the style cases read it: the variants its type lists and the looks that state colours
/// reach, with the whole style kept to tell two styles apart.
#[derive(Clone)]
#[non_exhaustive]
pub struct StyleLooks {
    /// The variants the style type accepts; the first is the default.
    pub variants: &'static [craft_theme::Variant],
    /// The surface, when the style has one.
    pub surface: Option<crate::style::SurfaceLook>,
    /// The focus ring, when the style has one.
    pub focus: Option<crate::style::FocusLook>,
    /// The text looks, in field order.
    pub texts: Vec<crate::style::TextLook>,
    /// The icon looks, in field order.
    pub icons: Vec<crate::style::IconLook>,
    style: std::sync::Arc<dyn std::any::Any + Send + Sync>,
    equal: fn(&dyn std::any::Any, &dyn std::any::Any) -> bool,
}

fn looks_of<S: crate::style::ComponentStyle>(style: &S) -> StyleLooks {
    StyleLooks {
        variants: S::VARIANTS,
        surface: style.surface().cloned(),
        focus: style.focus().copied(),
        texts: style.texts().into_iter().cloned().collect(),
        icons: style.icons().into_iter().cloned().collect(),
        style: std::sync::Arc::new(style.clone()),
        equal: |a, b| matches!((a.downcast_ref::<S>(), b.downcast_ref::<S>()), (Some(a), Some(b)) if a == b),
    }
}

/// A style the pipeline resolved for a component run: what it looked like in the env it was resolved in, and how to
/// resolve the same component's style in another env.
#[non_exhaustive]
pub struct StyleSeen {
    /// The component type's `std::any::type_name`.
    pub type_name: &'static str,
    /// The variant the style was resolved under.
    pub variant: craft_theme::Variant,
    /// The control size it was resolved under.
    pub size: ControlSize,
    /// The resolved style.
    pub looks: StyleLooks,
    pub(crate) inputs: u64,
    env: crate::style::EnvKey,
    again: std::sync::Arc<dyn Fn(&crate::style::StyleCx<'_>) -> StyleLooks + Send + Sync>,
}

#[derive(Default)]
pub(crate) struct StyleRecord {
    seen: Vec<std::sync::Arc<StyleSeen>>,
}

/// Records the style step 2 resolved for `C`, once per style key, env, variant and size, in frames a test fixture
/// drives.
pub(crate) fn record<C: crate::contract::Component>(ctx: &Context, scx: &crate::style::StyleCx<'_>, key: C::StyleKey, style: &C::Style) {
    use std::hash::{Hash, Hasher};
    if !crate::runtime::egui::fixture::driving() {
        return;
    }
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut hasher);
    let inputs = hasher.finish();
    let type_name = std::any::type_name::<C>();
    let known = pass_state::with::<StyleRecord, _>(ctx, |record| {
        record.seen.iter().any(|seen| {
            seen.type_name == type_name && seen.inputs == inputs && seen.env == scx.key && seen.variant == scx.variant && seen.size == scx.size
        })
    });
    if known {
        return;
    }
    let resolve: for<'a> fn(&crate::style::StyleCx<'a>, C::StyleKey) -> C::Style = C::style;
    let seen = StyleSeen {
        type_name,
        variant: scx.variant,
        size: scx.size,
        looks: looks_of(style),
        inputs,
        env: scx.key,
        again: std::sync::Arc::new(move |cx| looks_of(&resolve(cx, key))),
    };
    pass_state::with::<StyleRecord, _>(ctx, |record| record.seen.push(std::sync::Arc::new(seen)));
}
