//! The registrations `#[derive(Component)]` writes, so the suite finds every type with no hand-kept list.
//! Each registration is one `macro_rules!` of craft-ui, expanded in the user's crate and backed by `linkme`;
//! the macro's body depends on craft-ui's own `testing` feature, so a derive carries no `cfg`.

use super::{BodyCx, Component, Pattern, ShapeKind};
use crate::runtime::access::Role;
use crate::runtime::focus::KeyUse;
use craft_behavior::Input;
use egui::{Rect, Response, Ui};
use std::any::Any;

/// Shows a leaf at a rect: the component, boxed. `None` when the box holds another type.
pub type LeafEntry = fn(&mut Ui, Rect, Box<dyn Any>) -> Option<Response>;

/// Shows a container at a rect with a body: the component, boxed.
pub type ContainerEntry = fn(&mut Ui, Rect, Box<dyn Any>, &mut dyn FnMut(&mut Ui, &mut BodyCx<'_>)) -> Option<Response>;

/// Shows a collection's items: the component, boxed; the source, a `Box<dyn ItemSource<Key>>`; and the item
/// closure, a `Box<ItemFn<'static, C>>`.
pub type CollectionEntry = fn(&mut Ui, Box<dyn Any>, &dyn Any, &mut dyn Any) -> Option<Response>;

/// How the suite shows an instance of a registered type, per shape.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub enum ShowEntry {
    /// `show_at`.
    Leaf(LeafEntry),
    /// `show_at` with a body.
    Container(ContainerEntry),
    /// `show_items`.
    Collection(CollectionEntry),
}

/// A named shared-case exemption, as `#[component(exempt(case = .., reason = ..))]` declares it.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct Exemption {
    /// The shared case the type is exempt from.
    pub case: &'static str,
    /// Why the type cannot meet it.
    pub reason: &'static str,
}

/// What the suite knows about one registered component type, without an instance: the facts the contract
/// types state and the declarations of `#[component(..)]`.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct Probe {
    /// The package that declares the type, as `CARGO_PKG_NAME` spells it.
    pub crate_name: &'static str,
    /// The crate target that declares the type, as `CARGO_CRATE_NAME` spells it: the package's library crate, or
    /// an integration binary.
    pub crate_target: &'static str,
    /// The module path of the declaration.
    pub module: &'static str,
    /// The shape.
    pub shape: ShapeKind,
    /// The AccessKit role.
    pub role: Role,
    /// How input reaches the component.
    pub input: Input,
    /// The keys the focused component keeps.
    pub keys: KeyUse,
    /// How to show an instance.
    pub entry: ShowEntry,
    /// A leaf the `Canvas` body shows.
    pub canvas_control: bool,
    /// The type's `SHOWS_LABEL`: whether it paints its label as visible text.
    pub shows_label: bool,
    /// The type's `SINGLE_VALUE`: it edits one value and has no mixed state.
    pub single_value: bool,
    /// The type's `paint_outset`: how far it paints outside its rect by design.
    pub paint_outset: fn(&crate::style::UiTokens) -> f32,
    /// The type declares `#[component(overlay)]`.
    pub overlay: bool,
    /// The shared cases the type is exempt from.
    pub exempt: &'static [Exemption],
    /// The first sentence of the type's doc comment.
    pub purpose: &'static str,
    /// Makes an instance of the type, boxed, so `entry` can show a type that has no story: the type's
    /// `#[component(sample = ..)]`.
    #[cfg(feature = "testing")]
    pub sample: Option<fn() -> Box<dyn Any>>,
    /// The story that shows `sample`; the suite runs its cases over it for a type with no story of its own.
    #[cfg(feature = "testing")]
    pub sample_story: Option<fn() -> crate::testing::Story>,
    /// Resolves the style of a boxed instance of the type under a style context; `None` for an instance of
    /// another type.
    #[cfg(feature = "testing")]
    pub looks: fn(&dyn Any, &crate::style::StyleCx<'_>) -> Option<crate::testing::style::StyleLooks>,
    name: fn() -> &'static str,
    value: fn() -> bool,
}

/// What a registered pattern type is. The suite shows the stories of every kind the same way; the kind names the
/// host the type's stories show it through, so the components index and the gallery list a tool or a stack dialog
/// beside the components.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PatternKind {
    /// A composition of components (`#[derive(Pattern)]`).
    Composition,
    /// A canvas tool: its stories show it on a canvas (`#[pattern(tool)]`, a `CanvasTool`).
    Tool,
    /// A stack dialog: its stories show its dialog (`#[pattern(dialog)]`, a `StackDialog`).
    Dialog,
}

impl PatternKind {
    /// The kind as the components index prints it.
    pub const fn label(self) -> &'static str {
        match self {
            PatternKind::Composition => "Pattern",
            PatternKind::Tool => "Tool",
            PatternKind::Dialog => "Dialog",
        }
    }
}

/// What the suite knows about one registered pattern type: where it lives and what it is.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct PatternProbe {
    /// The package that declares the type, as `CARGO_PKG_NAME` spells it.
    pub crate_name: &'static str,
    /// The crate target that declares the type, as `CARGO_CRATE_NAME` spells it.
    pub crate_target: &'static str,
    /// The module path of the declaration.
    pub module: &'static str,
    /// The first sentence of the type's doc comment.
    pub purpose: &'static str,
    /// What the type is.
    pub kind: PatternKind,
    name: fn() -> &'static str,
}

impl PatternProbe {
    /// The probe of the pattern `T`, declared in `module` of the crate target `crate_target` of package `crate_name`.
    pub const fn of<T: Pattern + 'static>(crate_name: &'static str, crate_target: &'static str, module: &'static str, purpose: &'static str) -> Self {
        PatternProbe { crate_name, crate_target, module, purpose, kind: PatternKind::Composition, name: std::any::type_name::<T> }
    }

    /// The probe of the pattern `T` of kind `kind`. The module that owns a kind's trait wraps it in the constructor
    /// `#[pattern(..)]` names, bounded by that trait: `canvas::tool_probe`, `dialog::dialog_probe`.
    pub const fn kinded<T: Pattern + 'static>(
        kind: PatternKind,
        crate_name: &'static str,
        crate_target: &'static str,
        module: &'static str,
        purpose: &'static str,
    ) -> Self {
        PatternProbe { kind, ..Self::of::<T>(crate_name, crate_target, module, purpose) }
    }
}

/// One entry of the suite's registration list.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub enum Registration {
    /// A component type, as `#[derive(Component)]` or `register_contract!` registers it.
    Component(Probe),
    /// A pattern type, as `#[derive(Pattern)]` registers it.
    Pattern(PatternProbe),
}

impl Registration {
    /// The probe, for a component registration.
    pub fn probe(&self) -> Option<&Probe> {
        match self {
            Registration::Component(probe) => Some(probe),
            Registration::Pattern(_) => None,
        }
    }
}

/// Registers the component type `$ty` of shape `$shape` (`leaf`, `container` or `collection`) with its declarations:
/// `$overlay`, the `($case, $reason)` exemptions, the optional `$sample` constructor (`fn() -> $ty`, leaves only)
/// and the `$purpose` line of its doc comment.
#[doc(hidden)]
#[macro_export]
#[cfg(feature = "suite")]
macro_rules! __register_contract {
    (@suite $($item:item)*) => { $($item)* };
    ($ty:ty, $shape:ident, $overlay:expr, [$(($case:expr, $reason:expr)),*], [], $purpose:expr) => {
        const _: () = {
            $crate::__register_probe!($ty, $shape, $overlay, [$(($case, $reason)),*], $purpose,);
        };
    };
    ($ty:ty, $shape:ident, $overlay:expr, [$(($case:expr, $reason:expr)),*], [$sample:path], $purpose:expr) => {
        const _: () = {
            fn make_sample() -> ::std::boxed::Box<dyn ::std::any::Any> {
                ::std::boxed::Box::new($sample())
            }
            fn show_sample(ui: &mut $crate::__private::egui::Ui, _: &mut $crate::testing::StoryData) -> $crate::testing::StoryOutput {
                $crate::contract::Probe::show_sample::<$ty>(ui, $sample())
            }
            fn sample_story() -> $crate::testing::Story {
                $crate::testing::Story::new("sample", show_sample).covers(&[$crate::testing::Required::Default])
            }
            $crate::__register_probe!($ty, $shape, $overlay, [$(($case, $reason)),*], $purpose, .with_sample(make_sample, sample_story));
        };
    };
}

/// The registration static of `__register_contract!`; `$with` is the probe's further builder calls.
#[doc(hidden)]
#[macro_export]
#[cfg(feature = "suite")]
macro_rules! __register_probe {
    ($ty:ty, $shape:ident, $overlay:expr, [$(($case:expr, $reason:expr)),*], $purpose:expr, $($with:tt)*) => {
        const EXEMPT: &[$crate::contract::Exemption] = &[$($crate::contract::Exemption::new($case, $reason)),*];
        impl $crate::testing::Registered for $ty {
            fn registration() -> $crate::contract::Registration {
                $crate::contract::Registration::component(
                    $crate::contract::Probe::$shape::<$ty>(env!("CARGO_PKG_NAME"), env!("CARGO_CRATE_NAME"), module_path!(), $overlay, EXEMPT)
                        .with_purpose($purpose)
                        $($with)*,
                )
            }
        }
    };
}

/// Registers the pattern type `$ty` with the `$purpose` line of its doc comment. `$probe` is the path of the
/// `PatternProbe` constructor of its kind: `PatternProbe::of`, `canvas::tool_probe` or `dialog::dialog_probe`.
#[doc(hidden)]
#[macro_export]
#[cfg(feature = "suite")]
macro_rules! __register_pattern {
    ($ty:ty, $purpose:expr) => {
        $crate::__register_pattern!($ty, $purpose, $crate::contract::PatternProbe::of);
    };
    ($ty:ty, $purpose:expr, $($probe:tt)+) => {
        impl $crate::testing::Registered for $ty {
            fn registration() -> $crate::contract::Registration {
                $crate::contract::Registration::pattern(
                    $($probe)+::<$ty>(env!("CARGO_PKG_NAME"), env!("CARGO_CRATE_NAME"), module_path!(), $purpose),
                )
            }
        }
    };
}

/// Registers the pattern type `$ty`; without the `suite` feature there is nothing to register.
#[doc(hidden)]
#[macro_export]
#[cfg(not(feature = "suite"))]
macro_rules! __register_pattern {
    ($ty:ty, $purpose:expr $(, $($probe:tt)+)?) => {};
}

/// Registers the component type `$ty`; without the `suite` feature there is nothing to register.
#[doc(hidden)]
#[macro_export]
#[cfg(not(feature = "suite"))]
macro_rules! __register_contract {
    (@suite $($item:item)*) => {};
    ($ty:ty, $shape:ident, $overlay:expr, [$(($case:expr, $reason:expr)),*], [$($sample:path)?], $purpose:expr) => {};
}
