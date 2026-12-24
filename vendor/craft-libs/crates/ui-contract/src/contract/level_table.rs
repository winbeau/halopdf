//! How a viewer shows the stories of a type, as the old gallery drew them: the surface of each type that does not sit
//! on a dock panel (bars on the window chrome, canvas tools and overlays on the document, docks, dialogs and shells on
//! their own), and the layout of each type whose stories are not stacked. A type added since follows the same
//! convention. A type of the craft-ui library is under the library's name, `craft_ui`, whichever of its crates declares
//! it.

use super::level::StoryLayout::{self, FormRows};
use super::level::Surface::{self, Canvas, Chrome, Own};

/// `(crate target, type name, surface)`, sorted by crate target and name.
pub(super) const SURFACES: &[(&str, &str, Surface)] = &[
    ("craft_draw", "PerspectiveCropQuad", Canvas),
    ("craft_draw", "TransformBox", Canvas),
    ("craft_imaging", "TransformPreview", Canvas),
    ("craft_pages", "PagePictures", Canvas),
    ("craft_pages", "TextMarks", Canvas),
    ("craft_print", "PrintDialog", Own),
    ("craft_review", "AnnotationOverlay", Canvas),
    ("craft_ui", "AboutDialog", Own),
    ("craft_ui", "Alert", Own),
    ("craft_ui", "AppShell", Own),
    ("craft_ui", "Bar", Chrome),
    ("craft_ui", "BarItems", Chrome),
    ("craft_ui", "Canvas", Canvas),
    ("craft_ui", "CanvasScrollbars", Canvas),
    ("craft_ui", "CaptionButton", Own),
    ("craft_ui", "CropOverlay", Canvas),
    ("craft_ui", "DialogFrame", Own),
    ("craft_ui", "DockArea", Own),
    ("craft_ui", "DockColumn", Own),
    ("craft_ui", "DockGroup", Own),
    ("craft_ui", "DockRoot", Own),
    ("craft_ui", "FloatingGroup", Own),
    ("craft_ui", "FlyoutButton", Chrome),
    ("craft_ui", "FormDialog", Own),
    ("craft_ui", "GroupGrip", Own),
    ("craft_ui", "Guides", Canvas),
    ("craft_ui", "HoverOutline", Canvas),
    ("craft_ui", "IconicColumn", Own),
    ("craft_ui", "ListManager", Own),
    ("craft_ui", "Marquee", Canvas),
    ("craft_ui", "MenuBar", Chrome),
    ("craft_ui", "ModalDragStrip", Own),
    ("craft_ui", "Navigator", Canvas),
    ("craft_ui", "NavigatorZoomRow", Canvas),
    ("craft_ui", "NoticeCenter", Canvas),
    ("craft_ui", "Panel", Own),
    ("craft_ui", "ParamDialog", Own),
    ("craft_ui", "ParamRows", Own),
    ("craft_ui", "PasswordDialog", Own),
    ("craft_ui", "Pasteboard", Canvas),
    ("craft_ui", "PreviewPane", Own),
    ("craft_ui", "PreviewZoom", Own),
    ("craft_ui", "Prompt", Own),
    ("craft_ui", "PropertiesDialog", Own),
    ("craft_ui", "RasterDisplay", Canvas),
    ("craft_ui", "ReferencePoint", Chrome),
    ("craft_ui", "RotateView", Canvas),
    ("craft_ui", "Rulers", Canvas),
    ("craft_ui", "SelectionOutline", Canvas),
    ("craft_ui", "ShellRegion", Own),
    ("craft_ui", "SmartGuides", Canvas),
    ("craft_ui", "SplitArea", Own),
    ("craft_ui", "SplitViews", Canvas),
    ("craft_ui", "Splitter", Own),
    ("craft_ui", "StackSections", Own),
    ("craft_ui", "StandardPrompt", Own),
    ("craft_ui", "StatusReadout", Chrome),
    ("craft_ui", "TaskBar", Canvas),
    ("craft_ui", "TitleBar", Chrome),
    ("craft_ui", "ToolRail", Chrome),
    ("craft_ui", "ToolbarDrawer", Chrome),
    ("craft_ui", "Tour", Chrome),
    ("craft_ui", "UnsavedChangesDialog", Own),
    ("craft_ui", "Watermark", Own),
];

/// `(crate target, type name, story group, layout)` of each story group the old gallery laid out other than stacked:
/// in a grid of cases, or as the rows of a form. Sorted by crate target, name and group.
pub(super) const STORY_LAYOUTS: &[(&str, &str, &str, StoryLayout)] = &[
    ("craft_ui", "Rating", "Sizes", FormRows),
    ("craft_ui", "Slider", "Disabled", FormRows),
    ("craft_ui", "Slider", "Right to left", FormRows),
    ("craft_ui", "Slider", "Step", FormRows),
    ("craft_ui", "Slider", "Values", FormRows),
];
