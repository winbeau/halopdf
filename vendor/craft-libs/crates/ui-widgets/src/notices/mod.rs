//! `Notice` (inline, card and centred layouts), the settings notices and the notice center. The toast queue is
//! `runtime::toast`, drawn by `ToastStack` through the contract's `ToastHost`.

pub(crate) mod center;
pub(crate) mod notice;
pub(crate) mod settings;
pub(crate) mod toasts;
mod words;

#[cfg(feature = "suite")]
pub(crate) mod stories;

pub use center::NoticeCenter; /*G24*/
pub(in crate) use center::NoticeCenterOutput; /*G24*/
pub use center::NoticeEnd; /*G24*/
pub use center::PostedNotice; /*G24*/
pub(crate) use notice::tone_icon;
pub use notice::Notice; /*G25*/
pub use notice::NoticeAction; /*G25*/
pub use notice::NoticeIcon; /*G25*/
pub use notice::NoticeLayout; /*G25*/
pub(in crate) use notice::NoticeOutput; /*G25*/
pub(in crate) use notice::NoticeStyle; /*G25*/
pub use settings::SaveResult; /*G26*/
pub(in crate) use settings::SettingsLoad; /*G26*/
pub use settings::SettingsNoticeState; /*G26*/
pub(in crate) use settings::SettingsNotices; /*G26*/
pub(in crate) use settings::SettingsNoticesOutput; /*G26*/
pub use settings::SettingsStatus; /*G26*/
pub use toasts::ToastStack;
pub(in crate) use words::NoticeWords;
