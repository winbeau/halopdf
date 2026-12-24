//! `AppShell` and its presets, `TitleBar`, captions, `ToastHost`, `app::run` and the `embed` hooks.

#[cfg(feature = "app")]
pub mod app;
pub mod embed;
pub mod title_bar;
mod words;

// The caption record: the exclusive window parts a title bar registers.

pub use captions::Caption;

// Shell interface: the slot API.
mod regions;

pub use regions::{Slot, SlotSize};

// App shell, canvas panel, screen modes and reveal.
pub(crate) mod app_shell;
pub(crate) mod canvas_shell;
mod reveal;
mod screen_mode;

pub use app_shell::AppShell;
pub use canvas_shell::slots;
pub use screen_mode::ScreenMode;
pub use words::ShellWords;

// A viewport window.

// Caption buttons: the four families' button, its slot layout and the icon-theme glyphs.
pub(crate) mod caption_button;
mod caption_icons;

pub use caption_button::{CaptionButton, CaptionPlan, CaptionSlot};
pub use caption_icons::CaptionIcons;
pub use craft_window::policy::{CaptionFamily, Captions, Frame};

// A document's window: a container in its own OS viewport.

// The title bar: the bar, its title and its output.
pub use title_bar::{Title, TitleBar};
