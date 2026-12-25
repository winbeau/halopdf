//! The file service's UI part: the [`FileChooser`] that answers when no native panel can open.

pub(crate) mod chooser;
#[cfg(feature = "suite")]
pub(crate) mod stories;

pub use chooser::FileChooser;

halopdf_ui::words! {
    /// What a feature tells the user when `Picked::Unavailable` says no file dialog can open. `{cause}` stands for the
    /// technical cause the answer carries.
    pub struct UnavailableWords {
        message: template "fileService.unavailable" = "No file dialog can open: {cause}. Install xdg-desktop-portal with a backend (xdg-desktop-portal-gtk, -kde or -gnome) and libdbus, or zenity. Meanwhile, drop a file onto the window or paste a copied image.";
    }
}

impl UnavailableWords {
    /// The sentence for `cause`, the text of a `Picked::Unavailable`.
    pub fn sentence(&self, cause: &str) -> String {
        self.message.fill(&[("cause", cause)])
    }
}
