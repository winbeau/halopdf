//! Dialog shells and prompts: `Dialog`, `DialogFrame`, `BlockingOverlay`, `Prompt` with its
//! configurations (`Alert`, `StandardPrompt`, `UnsavedChangesDialog`, `RecoveryDialog`) and the values an app routes
//! its dialogs by (`DialogStack`, `DialogHost`). Form dialogs build on the shells.

pub(crate) mod alert;
pub(crate) mod blocking;
#[doc(hidden)]
pub mod frame;
mod held;
mod host;
pub(crate) mod modal;
pub(crate) mod prompt;
pub(crate) mod prompts;
pub(crate) mod recovery;
mod serde_fields;
mod stack;
#[cfg(feature = "suite")]
#[doc(hidden)]
pub mod stories;
#[cfg(feature = "suite")]
pub(crate) mod trials;
pub(crate) mod unsaved;
mod words;

pub use alert::Alert; /*G11*/
pub(in crate) use alert::AlertOutput; /*G11*/
pub use alert::HostedAlert; /*G11*/
pub(in crate) use blocking::BlockingOverlay; /*G12*/
pub(in crate) use blocking::BlockingOverlayStyle; /*G12*/
pub use frame::DialogFrame; /*G13*/
pub(in crate) use frame::DialogFrameStyle; /*G13*/
pub use frame::DialogOutput; /*G13*/
pub(in crate) use frame::FooterCx; /*G13*/
pub use frame::FooterHooks; /*G13*/
pub(in crate) use frame::close_button; /*G13*/
pub use frame::dialog_card; /*G13*/
pub use frame::set_close_button; /*G13*/
pub use held::HeldAnswer; /*G14*/
pub use held::HeldOk; /*G14*/
#[doc(hidden)]
pub(in crate) use host::dialog_probe;
pub use host::ChildDialog; /*G15*/
pub use host::DialogHost; /*G15*/
pub use host::DialogResult; /*G15*/
pub use host::FieldRefusal; /*G15*/
pub(in crate) use host::OpenDialog; /*G15*/
pub use host::StackDialog; /*G15*/
pub use host::StartupStage; /*G15*/
pub use modal::ButtonPlace; /*G16*/
pub use modal::Dialog; /*G16*/
pub(in crate) use modal::DialogStyle; /*G16*/
pub use prompt::Prompt; /*G17*/
pub(in crate) use prompt::PromptOutput; /*G17*/
pub use prompts::PromptAnswer; /*G18*/
pub use prompts::PromptChoice; /*G18*/
pub use prompts::PromptKind; /*G18*/
pub use prompts::StandardPrompt; /*G18*/
pub(in crate) use prompts::StandardPromptOutput; /*G18*/
pub use recovery::RecoveredDocument; /*G19*/
pub use recovery::RecoveryAnswer; /*G19*/
pub(in crate) use recovery::RecoveryChoice; /*G19*/
pub use recovery::RecoveryDialog; /*G19*/
pub(in crate) use recovery::RecoveryOutput; /*G19*/
pub use serde_fields::serde_fields; /*G20*/
pub use serde_fields::set_serde_field; /*G20*/
pub use stack::DialogId; /*G21*/
pub use stack::DialogStack; /*G21*/
pub use stack::dialog_id; /*G21*/
pub(in crate) use unsaved::UnsavedAnswer; /*G22*/
pub use unsaved::UnsavedChangesDialog; /*G22*/
pub(in crate) use unsaved::UnsavedChangesOutput; /*G22*/
pub use words::DialogWords;
