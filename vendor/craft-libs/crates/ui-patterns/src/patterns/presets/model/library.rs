//! The preset library: groups, nested folders and presets with unique names, and the browser rows made from them (`PresetKey`, `GroupPath`, `PresetLibrary`, `PresetChange`, `PresetError`).

/// Why a library change was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
#[allow(dead_code, unused_imports)]/*K*/ pub enum PresetError {
    /// The name is empty or all blank.
    EmptyName,
    /// Another preset (or a sibling group) has the name, ignoring case.
    NameTaken,
    /// The group path names no group.
    NoGroup,
    /// No preset has the id.
    NoPreset,
    /// The group would sit deeper than the library's nesting.
    TooDeep,
    /// A rename to the name the preset or group already has (the same letters): nothing changes,
    /// so the app saves nothing. [`PresetLibrary::apply`] returns no change for it.
    Unchanged,
}

impl std::fmt::Display for PresetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            PresetError::EmptyName => "the name is empty",
            PresetError::NameTaken => "the name is taken",
            PresetError::NoGroup => "no group has that path",
            PresetError::NoPreset => "no preset has that id",
            PresetError::TooDeep => "the group would be nested too deep",
            PresetError::Unchanged => "the name is the current name",
        })
    }
}

impl std::error::Error for PresetError {}
