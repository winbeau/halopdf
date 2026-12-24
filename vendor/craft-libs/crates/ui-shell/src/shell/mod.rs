//! `AppShell` and its presets, `TitleBar`, captions, `ToastHost`, `app::run` and the `embed` hooks.

#[cfg(feature = "app")]
pub(in crate) mod app;
pub mod embed;
pub(in crate) mod title_bar;
mod words;

// The caption record: the exclusive window parts a title bar registers.
mod captions;

pub use captions::Caption; /*G2*/
pub(in crate) use captions::CaptionRegions; /*G2*/
pub(in crate) use captions::WindowHit; /*G2*/

// Shell interface: the slot API.
mod regions;

#[allow(dead_code, unused_imports)]/*K*/ pub use regions::Slot; /*G3*/
pub use regions::SlotSize; /*G3*/

// App shell, canvas panel, screen modes and reveal.
pub(crate) mod app_shell;
pub(crate) mod canvas_shell;
pub(crate) mod opening;
mod reveal;
mod screen_mode;
pub(crate) mod screen_mode_button;

pub use app_shell::AppShell; /*G4*/
pub(in crate) use app_shell::AppShellOutput; /*G4*/
pub(in crate) use app_shell::ShellDialogsCx; /*G4*/
pub use app_shell::ShellRegion; /*G4*/
pub(in crate) use app_shell::ShellRegionOutput; /*G4*/
pub(in crate) use app_shell::WindowDialogs; /*G4*/
pub use canvas_shell::CanvasPanel; /*G5*/
pub(in crate) use canvas_shell::CanvasPanelOutput; /*G5*/
pub(in crate) use canvas_shell::slots; /*G5*/
pub use opening::OpeningCard; /*G6*/
pub(in crate) use opening::OpeningCardOutput; /*G6*/
pub use screen_mode::ScreenMode; /*G7*/
pub(in crate) use screen_mode::ScreenModeCommands; /*G7*/
pub use screen_mode::ScreenModeSet; /*G7*/
pub(in crate) use screen_mode_button::ScreenModeButton; /*G8*/
pub(in crate) use screen_mode_button::ScreenModeButtonOutput; /*G8*/
pub(in crate) use words::ShellWords;

// A viewport window.
pub(crate) mod viewport_window;

pub use viewport_window::ViewportWindow; /*G9*/
pub(in crate) use viewport_window::ViewportWindowOutput; /*G9*/

// Caption buttons: the four families' button, its slot layout and the icon-theme glyphs.
pub(crate) mod caption_button;
mod caption_icons;

pub use caption_button::CaptionButton; /*G10*/
pub(in crate) use caption_button::CaptionEnd; /*G10*/
pub(in crate) use caption_button::CaptionPlan; /*G10*/
pub(in crate) use caption_button::CaptionSlot; /*G10*/
pub use caption_icons::CaptionIcon; /*G11*/
pub use caption_icons::CaptionIcons; /*G11*/
pub use caption_icons::CaptionMask; /*G11*/
pub(in crate) use caption_icons::RenderIconFn; /*G11*/
pub use craft_window::policy::CaptionFamily; /*G12*/
pub use craft_window::policy::Captions; /*G12*/
pub use craft_window::policy::Frame; /*G12*/
pub use craft_window::policy::MacInset; /*G12*/

// A document's window: a container in its own OS viewport.
pub(crate) mod document_window;

pub use document_window::DocumentWindow; /*G13*/
pub(in crate) use document_window::DocumentWindowOutput; /*G13*/
pub(in crate) use document_window::DocumentWindowStyle; /*G13*/
pub use document_window::Wrapped; /*G13*/

// The title bar: the bar, its title and its output.
pub use title_bar::Title; /*G14*/
pub use title_bar::TitleBar; /*G14*/
pub(in crate) use title_bar::TitleBarOutput; /*G14*/
pub(in crate) use title_bar::TitleBarStyle; /*G14*/
