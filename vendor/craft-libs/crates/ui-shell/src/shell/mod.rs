//! `AppShell` and its presets, `TitleBar`, captions, `ToastHost`, `app::run` and the `embed` hooks.

#[cfg(feature = "app")]
pub(in crate) mod app;
pub(in crate) mod embed;
pub(in crate) mod title_bar;
mod words;

// The caption record: the exclusive window parts a title bar registers.
mod captions;

pub(in crate) use captions::Caption; /*G2*/
pub(in crate) use captions::CaptionRegions; /*G2*/
pub(in crate) use captions::WindowHit; /*G2*/

// Shell interface: the slot API.
mod regions;

pub(in crate) use regions::Slot; /*G3*/
pub(in crate) use regions::SlotSize; /*G3*/

// App shell, canvas panel, screen modes and reveal.
pub(crate) mod app_shell;
pub(crate) mod canvas_shell;
pub(crate) mod opening;
mod reveal;
mod screen_mode;
pub(crate) mod screen_mode_button;

pub(in crate) use app_shell::AppShell; /*G4*/
 /*G4*/
 /*G4*/
pub(in crate) use app_shell::ShellRegion; /*G4*/
 /*G4*/
 /*G4*/
pub(in crate) use canvas_shell::CanvasPanel; /*G5*/
 /*G5*/
pub(in crate) use canvas_shell::slots; /*G5*/
pub(in crate) use opening::OpeningCard; /*G6*/
 /*G6*/
pub(in crate) use screen_mode::ScreenMode; /*G7*/
 /*G7*/
 /*G7*/
pub(in crate) use screen_mode_button::ScreenModeButton; /*G8*/
 /*G8*/
pub use words::ShellWords;

// A viewport window.
pub(crate) mod viewport_window;

 /*G9*/
 /*G9*/

// Caption buttons: the four families' button, its slot layout and the icon-theme glyphs.
pub(crate) mod caption_button;
mod caption_icons;

pub(in crate) use caption_button::CaptionButton; /*G10*/
 /*G10*/
pub(in crate) use caption_button::CaptionPlan; /*G10*/
pub(in crate) use caption_button::CaptionSlot; /*G10*/
 /*G11*/
pub(in crate) use caption_icons::CaptionIcons; /*G11*/
 /*G11*/
 /*G11*/
pub(in crate) use craft_window::policy::CaptionFamily; /*G12*/
pub(in crate) use craft_window::policy::Captions; /*G12*/
pub(in crate) use craft_window::policy::Frame; /*G12*/
pub(in crate) use craft_window::policy::MacInset; /*G12*/

// A document's window: a container in its own OS viewport.
pub(crate) mod document_window;

pub(in crate) use document_window::DocumentWindow; /*G13*/
 /*G13*/
 /*G13*/
pub(in crate) use document_window::Wrapped; /*G13*/

// The title bar: the bar, its title and its output.
pub(in crate) use title_bar::Title; /*G14*/
pub(in crate) use title_bar::TitleBar; /*G14*/
 /*G14*/
 /*G14*/
