//! Dialog shells and prompts: `Dialog`, `DialogFrame`, `BlockingOverlay`, `Prompt` with its
//! configurations (`Alert`, `StandardPrompt`, `UnsavedChangesDialog`, `RecoveryDialog`) and the values an app routes
//! its dialogs by (`DialogStack`, `DialogHost`). Form dialogs build on the shells.

pub(crate) mod alert;
pub(crate) mod blocking;
#[doc(hidden)]
pub(in crate) mod frame;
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

pub(in crate) use alert::Alert; /*G11*/
 /*G11*/
pub(in crate) use alert::HostedAlert; /*G11*/
pub(in crate) use blocking::BlockingOverlay; /*G12*/
 /*G12*/
pub(in crate) use frame::DialogFrame; /*G13*/
 /*G13*/
pub use frame::DialogOutput; /*G13*/
 /*G13*/
pub use frame::FooterHooks; /*G13*/
pub(in crate) use frame::close_button; /*G13*/
pub use frame::dialog_card; /*G13*/
pub(in crate) use frame::set_close_button; /*G13*/
pub use held::HeldAnswer; /*G14*/
pub use held::HeldOk; /*G14*/
#[doc(hidden)]
pub(in crate) use host::dialog_probe;
pub(in crate) use host::ChildDialog; /*G15*/
pub use host::DialogHost; /*G15*/
pub use host::DialogResult; /*G15*/
pub use host::FieldRefusal; /*G15*/
pub(in crate) use host::OpenDialog; /*G15*/
pub use host::StackDialog; /*G15*/
 /*G15*/
pub use modal::ButtonPlace; /*G16*/
pub use modal::Dialog; /*G16*/
 /*G16*/
pub(in crate) use prompt::Prompt; /*G17*/
 /*G17*/
pub(in crate) use prompts::PromptAnswer; /*G18*/
pub(in crate) use prompts::PromptChoice; /*G18*/
 /*G18*/
pub(in crate) use prompts::StandardPrompt; /*G18*/
 /*G18*/
pub(in crate) use recovery::RecoveredDocument; /*G19*/
pub(in crate) use recovery::RecoveryAnswer; /*G19*/
 /*G19*/
pub(in crate) use recovery::RecoveryDialog; /*G19*/
 /*G19*/
pub(in crate) use serde_fields::serde_fields; /*G20*/
pub(in crate) use serde_fields::set_serde_field; /*G20*/
pub use stack::DialogId; /*G21*/
pub use stack::DialogStack; /*G21*/
pub use stack::dialog_id; /*G21*/
 /*G22*/
pub(in crate) use unsaved::UnsavedChangesDialog; /*G22*/
 /*G22*/
pub(in crate) use words::DialogWords;
