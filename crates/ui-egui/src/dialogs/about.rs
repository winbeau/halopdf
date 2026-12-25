//! Help ▸ About: the framework's hosted About dialog over the app's info and the baked credits.

use halopdf_behavior::IconId;
use halopdf_ui::patterns::form_dialogs::{AboutImage, AboutInfo, AboutLink, AboutTab, HostedAbout};

use crate::HaloPdfApp;

/// The app icon.
const MARK: &[u8] = include_bytes!("../../../../assets/app-icon/halopdf.svg");

/// What the About tab shows: HaloPDF's name, blurb and version and links.
fn info() -> AboutInfo {
    let info = AboutInfo::new(
        "HaloPDF",
        crate::i18n::fmt(tl!("An open-source PDF editor written in Rust, based on {origin}. MIT OR Apache-2.0."), &[("origin", "PdfCraft")]),
        halopdf_engine::build_info::version(),
    )
    .mark(AboutImage::svg("HaloPDF", MARK))
    .built_with(tl!("Rendering: hayro (bootstrap) · UI: egui · Icons: Fluent UI System Icons (MIT), Lucide (ISC) · Fonts: Inter, JetBrains Mono, Dancing Script (OFL)"));
    info.links(halopdf_engine::links::LINKS.iter().map(|l| AboutLink::new(tl!(l.label).to_string(), l.url).icon(IconId::new(l.icon))))
}

impl HaloPdfApp {
    /// Opens the About window on `tab` (Help ▸ About, `help.about`).
    pub(crate) fn open_about(&mut self, tab: AboutTab) {
        crate::dialogs::host::open(self, HostedAbout::new(info(), crate::credits_data::credits()).tab(tab));
    }

    /// Opens the link the user activated in the About window, the way the `help.*` link commands do.
    pub(crate) fn about_pass(&mut self, _ctx: &egui::Context) {
        let Some(url) = self.dialogs.get_mut::<HostedAbout>().and_then(HostedAbout::take_link) else {
            return;
        };
        self.open_url(&url);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn about_community_links_keep_their_icons_and_destinations() {
        let info = super::info();
        assert_eq!(info.links.len(), halopdf_engine::links::LINKS.len());
        for (shown, expected) in info.links.iter().zip(halopdf_engine::links::LINKS) {
            assert_eq!(shown.url, expected.url);
            assert_eq!(shown.icon, Some(halopdf_behavior::IconId::new(expected.icon)));
        }
    }
}
