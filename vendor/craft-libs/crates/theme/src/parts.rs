//! Plain value types the component styles in `craft-ui` build their looks from: sizes by control
//! size, colours by state, and the labelled colour sets of buttons, badges, checks and fields.
//! They hold no theme data of their own.

use crate::color::Rgba;
use crate::contrast::{contrast_ratio, ensure_contrast};
use crate::derive::over;
use crate::tokens::ColorTokens;
use crate::values;

/// The two control sizes a family offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ControlSize {
    /// Small: toolbars, dense rows.
    Sm,
    /// Standard.
    Md,
}

/// One value per [`ControlSize`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BySize<T> {
    /// Small.
    pub sm: T,
    /// Standard.
    pub md: T,
}

impl<T: Copy> BySize<T> {
    /// The value for `size`.
    pub fn get(&self, size: ControlSize) -> T {
        match size {
            ControlSize::Sm => self.sm,
            ControlSize::Md => self.md,
        }
    }
}

/// An interaction state. Keyboard focus is not one: the `FocusRing` primitive draws it from
/// `line.focus`. Selected and checked belong to the families that have them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum State {
    /// Idle.
    Rest,
    /// Under the pointer.
    Hover,
    /// While pressed.
    Pressed,
    /// Not interactive.
    Disabled,
}

impl State {
    /// Every state, in path order.
    pub const ALL: [State; 4] = [State::Rest, State::Hover, State::Pressed, State::Disabled];

    /// The path segment, e.g. `"hover"`.
    pub const fn name(self) -> &'static str {
        match self {
            State::Rest => "rest",
            State::Hover => "hover",
            State::Pressed => "pressed",
            State::Disabled => "disabled",
        }
    }

    /// The state whose [`name`](State::name) is `name`.
    pub fn from_name(name: &str) -> Option<State> {
        State::ALL.into_iter().find(|s| s.name() == name)
    }
}

/// One value per [`State`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct States<T> {
    /// Idle.
    pub rest: T,
    /// Under the pointer.
    pub hover: T,
    /// While pressed.
    pub pressed: T,
    /// Not interactive.
    pub disabled: T,
}

impl<T: Copy> States<T> {
    /// The four values, in [`State::ALL`] order.
    pub const fn new(rest: T, hover: T, pressed: T, disabled: T) -> States<T> {
        States { rest, hover, pressed, disabled }
    }
}

/// PhotoCraft's layer label colours (`LabelColor`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, craft_ui_macros::PlainData)]
pub enum LabelColor {
    #[allow(missing_docs)]
    Red,
    #[allow(missing_docs)]
    Orange,
    #[allow(missing_docs)]
    Yellow,
    #[allow(missing_docs)]
    Green,
    #[allow(missing_docs)]
    Seafoam,
    #[allow(missing_docs)]
    Blue,
    #[allow(missing_docs)]
    Indigo,
    #[allow(missing_docs)]
    Magenta,
    #[allow(missing_docs)]
    Fuchsia,
    #[allow(missing_docs)]
    Violet,
    #[allow(missing_docs)]
    Gray,
}

impl LabelColor {
    /// Every label colour, in path order.
    pub const ALL: [LabelColor; 11] = [
        LabelColor::Red,
        LabelColor::Orange,
        LabelColor::Yellow,
        LabelColor::Green,
        LabelColor::Seafoam,
        LabelColor::Blue,
        LabelColor::Indigo,
        LabelColor::Magenta,
        LabelColor::Fuchsia,
        LabelColor::Violet,
        LabelColor::Gray,
    ];

    /// The path segment.
    pub const fn name(self) -> &'static str {
        match self {
            LabelColor::Red => "red",
            LabelColor::Orange => "orange",
            LabelColor::Yellow => "yellow",
            LabelColor::Green => "green",
            LabelColor::Seafoam => "seafoam",
            LabelColor::Blue => "blue",
            LabelColor::Indigo => "indigo",
            LabelColor::Magenta => "magenta",
            LabelColor::Fuchsia => "fuchsia",
            LabelColor::Violet => "violet",
            LabelColor::Gray => "gray",
        }
    }

    /// The toggle cell's icon on [`fill`](LabelColor::fill). A fixed data colour, not a theme colour.
    pub const fn icon(self) -> Rgba {
        Rgba::rgb(0xE2, 0xE2, 0xE2)
    }
}

/// The colours of a row with a label colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuTint {
    /// Behind the row: the label colour over `surface.raised`, opaque.
    pub fill: Rgba,
    /// The label, icon, check or radio mark and submenu arrow.
    pub text: Rgba,
    /// The shortcut.
    pub shortcut: Rgba,
}

impl MenuTint {
    /// The tint of `color` (its alpha scales the strength) for a menu on the popup card `base`
    /// with the text colours of `c`. It starts at `values::MENU_TINT_ALPHA` of the colour; `text.normal` and `text.muted`
    /// then move in OKLCH lightness until they reach the text minimum (4.5:1, 7:1 with `high`)
    /// on the fill. When they can't, the alpha drops by 0.01 until they do; at 0 the fill is the
    /// card itself. The check and radio marks and the arrow use the label colour, which has
    /// the text minimum, more than the 3:1 (4.5:1) that marks need.
    pub fn derive(color: Rgba, base: Rgba, c: &ColorTokens, high: bool) -> MenuTint {
        let min = if high { values::TEXT_MIN.1 } else { values::TEXT_MIN.0 };
        let start = f64::from(values::MENU_TINT_ALPHA) * f64::from(color.a()) / 255.0;
        let steps = (values::MENU_TINT_ALPHA * 100.0).round() as u32;
        let mut tint = MenuTint { fill: base, text: c.text.normal, shortcut: c.text.muted };
        for k in (0..=steps).rev() {
            let alpha = start * f64::from(k) / f64::from(steps);
            let fill = over(Rgba([color.0[0], color.0[1], color.0[2], (alpha * 255.0).round() as u8]), base);
            tint = MenuTint { fill, text: ensure_contrast(c.text.normal, fill, min), shortcut: ensure_contrast(c.text.muted, fill, min) };
            if contrast_ratio(tint.text, fill) >= min && contrast_ratio(tint.shortcut, fill) >= min {
                break;
            }
        }
        tint
    }
}
