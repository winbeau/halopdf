//! Font definitions and the on-demand script coverage policy; the egui calls sit in `runtime::egui::fonts`.

mod defaults;
pub(crate) mod document;
mod faces;
pub(crate) mod on_demand;
pub(crate) mod script;
pub(crate) mod system;

pub use defaults::deflated_default_definitions; /*G125*/
pub use defaults::emoji_icon_font; /*G125*/
pub use defaults::noto_emoji; /*G125*/
pub use document::FaceBytes; /*G126*/
pub use document::FaceState; /*G126*/
pub(in crate) use document::MAX_DOCUMENT_FACE_BYTES; /*G126*/
pub use faces::FaceList; /*G127*/
pub use faces::RegularWeight; /*G127*/
pub use faces::set_weight; /*G127*/
pub use on_demand::FontCandidates; /*G128*/
pub use on_demand::MAX_SCRIPT_READS; /*G128*/
pub use on_demand::NoCandidates; /*G128*/
pub(in crate) use on_demand::OnDemandFonts; /*G128*/
pub use on_demand::SystemCandidates; /*G128*/
pub use on_demand::han_for_locale; /*G128*/
pub use on_demand::on_demand_registered; /*G128*/
pub(in crate) use system::system_font_provider;
pub(in crate) use system::ui_face::SYSTEM_UI_OPTICAL_SIZE; /*G129*/
pub(in crate) use system::ui_face::SYSTEM_UI_REGULAR; /*G129*/
pub(in crate) use system::ui_face::SYSTEM_UI_SEMIBOLD; /*G129*/
pub(in crate) use system::ui_face::SystemUiFace; /*G129*/
pub(in crate) use system::ui_face::poll_system_ui_face; /*G129*/
pub(in crate) use system::ui_face::system_ui_face; /*G129*/

mod coverage;
mod language;
mod served;
mod stack;

pub(in crate) use coverage::Missing; /*G130*/
pub(in crate) use coverage::Sample; /*G130*/
pub(in crate) use coverage::assert_covers; /*G130*/
pub(in crate) use coverage::assert_covers_with_system; /*G130*/
pub(in crate) use coverage::missing_glyphs; /*G130*/
pub use craft_fonts_build::EmbeddedFace; /*G131*/
pub(in crate) use craft_fonts_build::ServedFace; /*G131*/
pub use language::I18nScripts; /*G132*/
pub(in crate) use language::LanguageScripts; /*G132*/
pub use served::loader::FetchDone; /*G133*/
pub use served::loader::FetchWake; /*G133*/
pub use served::loader::FontFetcher; /*G133*/
pub(in crate) use served::loading;
pub use stack::CjkRows; /*G134*/
pub use stack::Emoji; /*G134*/
pub use stack::Family; /*G134*/
pub use stack::SEMIBOLD; /*G134*/
pub use stack::Stack; /*G134*/
pub use stack::SystemFonts; /*G134*/
pub use stack::UiFonts; /*G134*/
pub(crate) use stack::{StackFacts, stack_facts};

use crate::runtime::egui::fonts as egui_fonts;
use crate::runtime::frame;
use crate::runtime::layout_memory;
use egui::{Context, FontDefinitions, FontFamily};

/// The egui family name of [`FontRef::signature`]; the stack registers it in every build.
const SIGNATURE_FAMILY: &str = "signature";

/// A font handle: the family a run is set in.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FontRef(FontFamily);

impl FontRef {
    /// The interface face.
    pub fn proportional() -> FontRef {
        FontRef(FontFamily::Proportional)
    }

    /// The monospace face.
    pub fn monospace() -> FontRef {
        FontRef(FontFamily::Monospace)
    }

    /// The signature face: always a family egui knows. Its chain is the craft-fonts faces of the signature role,
    /// then the proportional chain; without one in the build, the proportional chain.
    pub fn signature() -> FontRef {
        FontRef::named(SIGNATURE_FAMILY)
    }

    /// A family registered under `name`.
    pub fn named(name: &str) -> FontRef {
        FontRef(FontFamily::Name(name.into()))
    }

    pub(crate) fn from_family(family: FontFamily) -> FontRef {
        FontRef(family)
    }

    /// The egui family that lays the face out, for a layout job an app builds itself: the open paragraph of a text
    /// editor, whose galley its `TextEditorHost` lays out. Content painters lay document runs out through `DocText`,
    /// which takes the `FontRef` itself.
    pub fn family(&self) -> FontFamily {
        self.0.clone()
    }
}

/// Gives the UI `definitions`, as when on-demand script coverage loads the glyphs of another script. Text
/// measured in this pass used the old metrics, so the pass asks for one discard pass: layout memory and the
/// new metrics agree when the frame is shown. Between frames nothing was measured with the old metrics, and
/// the next frame measures with the new ones.
pub fn load(ctx: &Context, definitions: FontDefinitions) {
    egui_fonts::set_definitions(ctx, definitions);
    if frame::in_pass(ctx) {
        layout_memory::ask_discard(ctx);
    }
}
