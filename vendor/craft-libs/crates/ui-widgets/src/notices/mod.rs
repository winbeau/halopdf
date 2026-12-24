//! `Notice` (inline, card and centred layouts), the settings notices and the notice center. The toast queue is
//! `runtime::toast`, drawn by `ToastStack` through the contract's `ToastHost`.

pub(crate) mod center;
pub(crate) mod notice;
pub(crate) mod settings;
pub(crate) mod toasts;
mod words;

#[cfg(feature = "suite")]
pub(crate) mod stories;

pub use center::NoticeCenter; /*G33*/
pub use center::NoticeEnd; /*G33*/
pub use center::PostedNotice; /*G33*/
pub(crate) use notice::tone_icon;
pub use notice::Notice; /*G34*/
pub use notice::NoticeAction; /*G34*/
pub use notice::NoticeIcon; /*G34*/
pub use notice::NoticeLayout; /*G34*/
pub(in crate) use settings::SaveResult; /*G35*/
pub(in crate) use settings::SettingsNoticeState; /*G35*/
pub(in crate) use settings::SettingsStatus; /*G35*/
pub use toasts::ToastStack;
