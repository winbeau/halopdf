//! The craft libraries in one dependency. Turn on one feature per crate and `ui` for their
//! egui side; import through `craft::<crate>`.
#![warn(missing_docs)]

pub mod egui_fork;

#[cfg(all(feature = "ui-system_fonts", target_arch = "wasm32"))]
compile_error!("`ui-system_fonts` is desktop-only: the system font index needs fontique, which has no web build");
#[cfg(feature = "atomic")]
pub use craft_atomic as atomic;
#[cfg(feature = "automation")]
pub use craft_automation as automation;
pub use craft_behavior as behavior;
#[cfg(feature = "browse")]
pub use craft_browse as browse;
#[cfg(feature = "cfb")]
pub use craft_cfb as cfb;
#[cfg(feature = "cloud-ui")]
pub use craft_cloud_ui as cloud_ui;
#[cfg(feature = "cms")]
pub use craft_cms as cms;
#[cfg(feature = "codepage")]
pub use craft_codepage as codepage;
#[cfg(feature = "color-ui")]
pub use craft_color_ui as color_ui;
#[cfg(feature = "control")]
pub use craft_control as control;
#[cfg(feature = "csv")]
pub use craft_csv as csv;
#[cfg(feature = "dds")]
pub use craft_dds as dds;
#[cfg(feature = "dialogs")]
pub use craft_dialogs as dialogs;
#[cfg(feature = "docpath")]
pub use craft_docpath as docpath;
#[cfg(feature = "docx")]
pub use craft_docx as docx;
#[cfg(feature = "draw")]
pub use craft_draw as draw;
#[cfg(feature = "drawingml")]
pub use craft_drawingml as drawingml;
#[cfg(feature = "flags")]
pub use craft_flags as flags;
#[cfg(feature = "flow")]
pub use craft_flow as flow;
#[cfg(feature = "font-catalog")]
pub use craft_font_catalog as font_catalog;
#[cfg(feature = "font-manager")]
pub use craft_font_manager as font_manager;
#[cfg(feature = "font-store")]
pub use craft_font_store as font_store;
pub use craft_host as host;
#[cfg(feature = "html")]
pub use craft_html as html;
pub use craft_i18n as i18n;
#[cfg(feature = "image-codecs")]
pub use craft_image_codecs as image_codecs;
#[cfg(feature = "imaging")]
pub use craft_imaging as imaging;
#[cfg(feature = "jpeg")]
pub use craft_jpeg as jpeg;
#[cfg(feature = "jsonrpc")]
pub use craft_jsonrpc as jsonrpc;
#[cfg(feature = "keymap")]
pub use craft_keymap as keymap;
#[cfg(feature = "markdown")]
pub use craft_markdown as markdown;
#[cfg(feature = "math")]
pub use craft_math as math;
#[cfg(feature = "mcp-server")]
pub use craft_mcp_server as mcp_server;
#[cfg(feature = "menu")]
pub use craft_menu as menu;
#[cfg(feature = "metadata")]
pub use craft_metadata as metadata;
#[cfg(feature = "metafile")]
pub use craft_metafile as metafile;
#[cfg(feature = "mime")]
pub use craft_mime as mime;
#[cfg(feature = "offcrypto")]
pub use craft_offcrypto as offcrypto;
#[cfg(feature = "opc")]
pub use craft_opc as opc;
#[cfg(feature = "pages")]
pub use craft_pages as pages;
#[cfg(feature = "pdf")]
pub use craft_pdf as pdf;
#[cfg(feature = "pkcs7")]
pub use craft_pkcs7 as pkcs7;
#[cfg(feature = "platform")]
pub use craft_platform as platform;
#[cfg(feature = "pptx")]
pub use craft_pptx as pptx;
#[cfg(feature = "prc")]
pub use craft_prc as prc;
#[cfg(feature = "print")]
pub use craft_print as print;
#[cfg(feature = "quit")]
pub use craft_quit as quit;
#[cfg(feature = "review")]
pub use craft_review as review;
#[cfg(feature = "rtf")]
pub use craft_rtf as rtf;
#[cfg(feature = "settings")]
pub use craft_settings as settings;
#[cfg(feature = "stream-codecs")]
pub use craft_stream_codecs as stream_codecs;
#[cfg(feature = "svg")]
pub use craft_svg as svg;
#[cfg(feature = "text")]
pub use craft_text as text;
pub use craft_theme as theme;
#[cfg(feature = "theme-store")]
pub use craft_theme_store as theme_store;
#[cfg(feature = "tiff")]
pub use craft_tiff as tiff;
#[cfg(feature = "tracked")]
pub use craft_tracked as tracked;
#[cfg(feature = "ui")]
pub use craft_ui as ui;
#[cfg(feature = "update")]
pub use craft_update as update;
#[cfg(feature = "web-api")]
pub use craft_web_api as web_api;
#[cfg(feature = "web-host")]
pub use craft_web_host as web_host;
#[cfg(feature = "window")]
pub use craft_window as window;
#[cfg(feature = "wordmodel")]
pub use craft_wordmodel as wordmodel;
#[cfg(feature = "xfa")]
pub use craft_xfa as xfa;
#[cfg(feature = "xfdf")]
pub use craft_xfdf as xfdf;
#[cfg(feature = "xml")]
pub use craft_xml as xml;
#[cfg(feature = "zip")]
pub use craft_zip as zip;
#[cfg(feature = "ui")]
pub use egui;

/// The types an app imports first: the host handle, a dialog stack, the dialog outcome and the theme
/// tokens.
pub mod prelude {
    pub use craft_host::{AppInfo, Host, Section};
    pub use craft_theme::Tokens;
    #[cfg(feature = "ui")]
    pub use craft_ui::{contract::Outcome, dialog::DialogStack};
}

#[cfg(test)]
extern crate self as craft;

#[cfg(test)]
#[path = "../tests/main.rs"]
mod integration;
