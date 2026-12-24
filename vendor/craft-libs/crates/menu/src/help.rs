//! The Help menu kit: the rows every Craft app's Help menu has, in one order, with the app's own
//! links between them.
//!
//! Photoshop's Help menu: Photoshop Help…, Hands-on Tutorials…, What's New…, Updates…, System
//! Info…, About Photoshop (Windows). An app's own links come after Keyboard Shortcuts…, then
//! Report an Issue…, Check for Updates…, a separator, System Info… and About.
//! [`HelpMenu`] builds that menu as model rows; the app runs the commands it reports, opening the
//! link URLs with [`HelpMenu::url`].



craft_ui::words! {
    /// The Help menu kit's labels, English by default. `{app}` is the app's name.
    #[non_exhaustive]
    pub struct HelpLabels {
        help: "help.menu" = "Help";
        help_center: template "help.helpCenter" = "{app} Help";
        keyboard_shortcuts: "help.keyboardShortcuts" = "Keyboard Shortcuts…";
        report_issue: "help.reportIssue" = "Report an Issue…";
        check_for_updates: "help.checkForUpdates" = "Check for Updates…";
        system_info: "help.systemInfo" = "System Info…";
        about: template "help.about" = "About {app}";
    }
}
