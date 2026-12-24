//! `SectionKey`, `SectionState`, `SectionLayout` and `SectionEvent`: the user's arrangement of a sidebar's sections
//! (order, hidden, folded and pinned), made whole against the sections the app registers.


/// Reading a saved arrangement from any format without failing: whatever is not understood is
/// left out. A value is taken by `deserialize_any`, so each visitor says what it accepts and
/// drains the rest.
mod lenient {
    

    

}
