//! `Notice` (inline, card and centred layouts), the settings notices and the notice center. The toast queue is
//! `runtime::toast`, drawn by `ToastStack` through the contract's `ToastHost`.

pub(crate) mod center;
pub(crate) mod notice;
pub(crate) mod settings;
pub(crate) mod toasts;
mod words;

#[cfg(feature = "suite")]
pub(crate) mod stories;

pub(in crate) use center::NoticeCenter; /*G24*/
 /*G24*/
pub(in crate) use center::NoticeEnd; /*G24*/
pub(in crate) use center::PostedNotice; /*G24*/
pub(crate) use notice::tone_icon;
pub use notice::Notice; /*G25*/
pub(in crate) use notice::NoticeAction; /*G25*/
pub(in crate) use notice::NoticeIcon; /*G25*/
pub use notice::NoticeLayout; /*G25*/
 /*G25*/
 /*G25*/
 /*G26*/
 /*G26*/
 /*G26*/
 /*G26*/
 /*G26*/
 /*G26*/
pub use toasts::ToastStack;
