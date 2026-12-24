//! `AppShell` and its presets, `TitleBar`, captions, `ToastHost`, `app::run` and the `embed` hooks.

#[cfg(feature = "app")]
pub mod app;
pub mod embed;
pub mod title_bar;
mod words;

// The caption record: the exclusive window parts a title bar registers.
mod captions;

pub use captions::Caption;

// Shell interface: the slot API.
mod regions;

#[allow(dead_code, unused_imports)]/*K*/ pub use regions::Slot; /*G4*/
pub use regions::SlotSize; /*G4*/

// App shell, canvas panel, screen modes and reveal.
pub(crate) mod app_shell;
pub(crate) mod canvas_shell;
pub(crate) mod opening;
mod reveal;
mod screen_mode;

pub use app_shell::AppShell; /*G5*/
pub(in crate) use app_shell::ShellRegion; /*G5*/
pub(in crate) use canvas_shell::CanvasPanel; /*G6*/
pub use canvas_shell::slots; /*G6*/
pub(in crate) use opening::OpeningCard;
pub use screen_mode::ScreenMode; /*G7*/
pub(in crate) use screen_mode::ScreenModeSet; /*G7*/
pub use words::ShellWords;

// A viewport window.
pub(crate) mod viewport_window;

pub(in crate) use viewport_window::ViewportWindow;

// Caption buttons: the four families' button, its slot layout and the icon-theme glyphs.
pub(crate) mod caption_button;
mod caption_icons;

pub use caption_button::CaptionButton; /*G8*/
pub use caption_button::CaptionPlan; /*G8*/
pub use caption_button::CaptionSlot; /*G8*/
pub(in crate) use caption_icons::CaptionIcon; /*G9*/
pub use caption_icons::CaptionIcons; /*G9*/
pub(in crate) use caption_icons::CaptionMask; /*G9*/
pub use craft_window::policy::CaptionFamily; /*G10*/
pub use craft_window::policy::Captions; /*G10*/
pub use craft_window::policy::Frame; /*G10*/
pub(in crate) use craft_window::policy::MacInset; /*G10*/

// A document's window: a container in its own OS viewport.
pub(crate) mod document_window;

pub(in crate) use document_window::DocumentWindow; /*G11*/
pub(in crate) use document_window::Wrapped; /*G11*/

// The title bar: the bar, its title and its output.
pub use title_bar::Title; /*G12*/
pub use title_bar::TitleBar; /*G12*/
