//! `ThumbRow`: triangle thumbs on one row, each setting a value of its own, as the input and output rows of a levels
//! editor do. One leaf with a focusable thumb part per value. A press on a thumb grabs it and a drag moves it by the
//! pointer's travel; a press elsewhere on the row jumps the nearest thumb there; arrows, the wheel and AccessKit step
//! the focused thumb. Each value is mixed or not on its own. The row's rules (order, wrap, split halves) are
//! `RowRules`; what a press off the thumbs does is the row's [`OffThumbs`].
//!
//! Alt keeps the meaning it has in Photoshop's Blend If: on a split thumb it moves one half alone, at full rate on a
//! drag (from the moment it is held) and by the plain step on a key or the wheel; without it the pair moves together.
//! On a thumb that is not split, Alt scales a move finer as on every value control.

use super::track::{Scale, SliderScale};
use crate::contract::{
    Component, Edit as _, Focus as _, Outcome,
    Pointer as _, Remember as _, WordSetCx as _,
};
use crate::runtime::env::Label;
use crate::style::{ComponentStyle, DataColor};
use craft_behavior::PartKey;
use std::ops::RangeInclusive;

#[cfg(feature = "suite")]
pub(crate) mod stories;

/// How a thumb's value is kept among the row's other values.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub(in crate) enum Order {
    /// Anywhere in its range: it passes the other thumbs.
    Free,
    /// At least `gap` above the value of thumb `below` and below that of thumb `above`. A move stops there, or pushes
    /// the other thumb along, as the row's [`Neighbours`] say.
    #[non_exhaustive]
    Between {
        /// The thumb whose value this one stays above, if any.
        below: Option<usize>,
        /// The thumb whose value this one stays below, if any.
        above: Option<usize>,
        /// The least distance kept from each of them, in the row's values.
        gap: f64,
    },
}

impl Order {
    /// Between thumbs `below` and `above`, `gap` apart.
    pub(in crate) const fn between(below: Option<usize>, above: Option<usize>, gap: f64) -> Self {
        Order::Between { below, above, gap }
    }
}

/// What a thumb does when a move takes it into a thumb it is ordered with ([`Order::Between`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub(in crate) enum Neighbours {
    /// It stops there.
    #[default]
    Stop,
    /// It pushes the other thumb along, and that one the next, up to the end of the range: a Blend If bar's handles.
    Push,
}

/// Where a thumb sits that a function of the row's values places (a levels gamma thumb, between the black and the
/// white one). Both functions get the row's values as drawn.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub(in crate) struct Follow {
    /// The row value the thumb sits at, for its own value.
    pub(in crate) at: fn(&[f64], f64) -> f64,
    /// The thumb's own value that puts it at row value `x`, unsnapped.
    pub(in crate) value_at: fn(&[f64], f64) -> f64,
}

impl Follow {
    /// A thumb placed by `at` and set from a row position by `value_at`.
    pub(in crate) const fn new(at: fn(&[f64], f64) -> f64, value_at: fn(&[f64], f64) -> f64) -> Self {
        Follow { at, value_at }
    }
}

/// One thumb of a [`ThumbRow`].
#[derive(Clone, Debug)]
#[non_exhaustive]
pub(in crate) struct Thumb {
    label: Label,
    face: Option<DataColor>,
    scale: Option<Scale>,
    follow: Option<Follow>,
    order: Order,
    unset: Option<f64>,
    reset: Option<f64>,
    falling: bool,
    split: bool,
    alt_reports: bool,
}

impl Thumb {
    /// The part key of a row's thumbs: thumb `i` is `Thumb::PART.at(i)`.
    pub(in crate) const PART: PartKey = PartKey::new("thumb");

    /// A thumb named `label`, free among the others, with the row's range and step. The label is the accessible
    /// name, a whole phrase the app translates; the row's own label comes before it.
    pub(in crate) fn new(label: impl Into<Label>) -> Self {
        Thumb {
            label: label.into(),
            face: None,
            scale: None,
            follow: None,
            order: Order::Free,
            unset: None,
            reset: None,
            falling: false,
            split: false,
            alt_reports: false,
        }
    }

    /// The triangle's fill, a colour from data; the theme's knob colour by default.
    #[must_use]
    pub fn face(mut self, face: DataColor) -> Self {
        self.face = Some(face);
        self
    }

    /// How the value is kept among the others.
    #[must_use]
    pub(in crate) fn order(mut self, order: Order) -> Self {
        self.order = order;
        self
    }

    /// A value with its own `range` and `step`, which `follow` places on the row.
    #[must_use]
    pub(in crate) fn follows(mut self, range: &RangeInclusive<f64>, step: f64, follow: Follow) -> Self {
        self.scale = Some(Scale::new(range, Some(step), SliderScale::Linear));
        self.follow = Some(follow);
        self
    }

    /// The value a reset of this thumb restores: Reset while it is focused and a double click on it set this thumb
    /// alone; a thumb without one resets the whole binding.
    #[must_use]
    pub fn reset(mut self, value: f64) -> Self {
        self.reset = Some(value);
        self
    }

    /// The thumb is split into two halves and the next thumb of the row is its high half: this one is the low half,
    /// drawn as the left half of a triangle; the next one only brings its own face, range and order. The pair's
    /// values `[low, high]` sit in consecutive entries with `low <= high`.
    ///
    /// A drag, a key, the wheel and an AccessKit change of either half move the pair together, keeping the spread.
    /// While Alt is held a drag moves only the half it grabs, at full rate, and a key or the wheel moves the focused
    /// half alone by the plain step: Alt is not the fine scale on a split thumb. Where the halves coincide they draw
    /// as one triangle, and a press takes the half on its side of the tip. A row does not combine a split thumb with
    /// wrapping.
    #[must_use]
    pub(in crate) fn split(mut self) -> Self {
        self.split = true;
        self
    }

    /// The value falls as the thumb moves toward the end (a levels gamma): arrows, Page keys, Home, End and the
    /// wheel still move the thumb the way they point.
    #[must_use]
    pub(in crate) fn falling(mut self) -> Self {
        self.falling = true;
        self
    }
}

/// The order of a wrapping row's thumbs round the period.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub(in crate) struct Anchor {
    /// The thumb the others are measured from; it is free to turn.
    pub(in crate) first: usize,
    /// The most the last thumb may be past the first, in the row's values.
    pub(in crate) max_span: f64,
}

impl Anchor {
    /// Thumbs keep their index order going round from thumb `first`, the last at most `max_span` past it. The span
    /// is positive and less than the range.
    pub(in crate) const fn new(first: usize, max_span: f64) -> Self {
        Anchor { first, max_span }
    }
}

