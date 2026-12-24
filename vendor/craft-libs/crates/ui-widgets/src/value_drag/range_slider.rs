//! `RangeSlider`: a lower and an upper value on one track, with a thumb for each. The thumbs never cross. A press on a
//! thumb grabs it and a drag moves it by the pointer's travel; a press on the track moves the nearer thumb there.
//! Where the thumbs meet, the direction of the drag picks the one that moves. Each end is mixed or not on its own.


#[cfg(feature = "suite")]
pub(crate) mod stories;


