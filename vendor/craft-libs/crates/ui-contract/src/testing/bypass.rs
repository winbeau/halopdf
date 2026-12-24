//! Bypass detection (24.2): the pass-end walk that finds what a component made without the runtime.
//!
//! Every interactive egui widget of the latest pass must be one a component registered (a root or one of its
//! widgets, a focus stop's root) or one the runtime noted. Every AccessKit node that declares an action must
//! come from the runtime's node writer. A raw `ui.interact`, `ui.button` or `ui.add(Slider)` in a component
//! fails here, with the id of the offender.


