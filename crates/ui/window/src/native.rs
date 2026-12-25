//! `NativeWindow`: the operating system's window behind an app window, for what egui has no command for: a window's
//! opacity on macOS.

/// The operating system window of an app window.
#[derive(Clone, Debug)]
pub struct NativeWindow {
    title: String,
}

impl NativeWindow {
    /// The window titled `title`. AppKit finds windows by title, so two windows with one title share what is set on
    /// them. `None` for an empty title, and on platforms other than macOS.
    pub fn titled(title: &str) -> Option<Self> {
        (cfg!(all(feature = "appkit", target_os = "macos")) && !title.is_empty()).then(|| NativeWindow { title: title.to_owned() })
    }

    /// Sets the window's opacity, 1 being opaque (`NSWindow.alphaValue`). Returns whether the platform applied it.
    pub fn set_opacity(&self, opacity: f32) -> bool {
        crate::mac::set_opacity(&self.title, opacity.clamp(0.0, 1.0))
    }
}
