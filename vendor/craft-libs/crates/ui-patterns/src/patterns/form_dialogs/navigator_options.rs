//! `NavigatorOptionsDialog`: Panel Options of the Navigator panel.

use crate::runtime::requests::HostAnswer;

use crate::canvas_data::NavigatorOptions;

use crate::contract::Bind;

/// Panel Options of the Navigator: the colour of the proxy rectangle.
///
/// - The Color list shows the named colours, each with its swatch, then Custom…. One Tab stop; the arrows pick.
/// - Custom… asks the app for a colour with a request keyed [`NAVIGATOR_PROXY_COLOR_KEY`], every time it is picked, also while a custom
///   colour is selected; the colour becomes Custom when the app answers, and a cancelled picker leaves it as it was.
/// - Enter is OK and Escape cancels. Holding Alt turns Cancel into Reset, which restores the options from when the
///   dialog opened.
#[must_use = "show the dialog with `show`"]
#[derive(crate::contract::Pattern, crate::contract::Props)]
pub struct NavigatorOptionsDialog<'a> {
    options: Bind<'a, NavigatorOptions>,
    /// The app's answers to earlier colour requests.
    #[prop]
    answers: Vec<HostAnswer>,
    /// Binds the open state to `open`.
    #[prop(name = "opened")]
    open: Option<Bind<'a, bool>>,
}
