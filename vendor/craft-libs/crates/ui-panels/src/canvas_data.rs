//! The canvas's data types that patterns read and write without the canvas: guides and the navigator's panel
//! options. `canvas` re-exports them.

mod guide;
mod navigator_options;

pub use guide::Guide; /*G46*/
pub use guide::GuideColor; /*G46*/
pub use guide::GuideDrag; /*G46*/
pub use guide::GuideKey; /*G46*/
pub use guide::GuideLine; /*G46*/
pub use navigator_options::NavigatorOptions; /*G47*/
pub use navigator_options::NavigatorSettings; /*G47*/
pub use navigator_options::ProxyColor; /*G47*/
