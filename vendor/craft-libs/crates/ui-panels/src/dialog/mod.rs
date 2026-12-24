//! Dialog shells and prompts: `Dialog`, `DialogFrame`, `BlockingOverlay`, `Prompt` with its
//! configurations (`Alert`, `StandardPrompt`, `UnsavedChangesDialog`, `RecoveryDialog`) and the values an app routes
//! its dialogs by (`DialogStack`, `DialogHost`). Form dialogs build on the shells.

pub(crate) mod alert;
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

pub use alert::Alert; /*G2*/
pub use alert::HostedAlert; /*G2*/
pub use frame::DialogFrame; /*G3*/
pub use frame::DialogOutput; /*G3*/
pub use frame::FooterHooks; /*G3*/
pub use frame::dialog_card; /*G3*/
pub use frame::set_close_button; /*G3*/
pub use held::HeldAnswer; /*G4*/
pub use held::HeldOk; /*G4*/
#[doc(hidden)]
pub(in crate) use host::dialog_probe;
pub use host::ChildDialog; /*G5*/
pub use host::DialogHost; /*G5*/
pub use host::DialogResult; /*G5*/
pub use host::FieldRefusal; /*G5*/
pub use host::StackDialog; /*G5*/
pub(in crate) use host::StartupStage; /*G5*/
pub use modal::ButtonPlace; /*G6*/
pub use modal::Dialog; /*G6*/
pub use prompt::Prompt;
pub use prompts::PromptAnswer; /*G7*/
pub use prompts::PromptChoice; /*G7*/
pub(in crate) use prompts::PromptKind; /*G7*/
pub use prompts::StandardPrompt; /*G7*/
pub use recovery::RecoveredDocument; /*G8*/
pub use recovery::RecoveryAnswer; /*G8*/
pub use recovery::RecoveryDialog; /*G8*/
pub use serde_fields::serde_fields; /*G9*/
pub use serde_fields::set_serde_field; /*G9*/
pub use stack::DialogId; /*G10*/
pub use stack::DialogStack; /*G10*/
pub use stack::dialog_id; /*G10*/
pub use unsaved::UnsavedChangesDialog;
pub use words::DialogWords;
