//! The canvas's data types that patterns read and write without the canvas: guides and the navigator's panel
//! options. `canvas` re-exports them.

mod guide;
mod navigator_options;

pub use guide::Guide; /*G0*/
pub use guide::GuideColor; /*G0*/
pub use guide::GuideDrag; /*G0*/
pub use guide::GuideKey; /*G0*/
pub use guide::GuideLine; /*G0*/
pub use navigator_options::NavigatorOptions; /*G1*/
pub use navigator_options::NavigatorSettings; /*G1*/
pub use navigator_options::ProxyColor; /*G1*/
