//! How a viewer shows the stories of a type, as the old gallery drew them: the surface of each type that does not sit
//! on a dock panel (bars on the window chrome, canvas tools and overlays on the document, docks, dialogs and shells on
//! their own), and the layout of each type whose stories are not stacked. A type added since follows the same
//! convention. A type of the halopdf-ui library is under the library's name, `halopdf_ui`, whichever of its crates declares
//! it.

use super::level::StoryLayout::{self, FormRows};
use super::level::Surface::{self, Canvas, Chrome, Own};

/// `(crate target, type name, surface)`, sorted by crate target and name.
pub(super) const SURFACES: &[(&str, &str, Surface)] = &[
    ("halopdf_draw", "PerspectiveCropQuad", Canvas),
    ("halopdf_draw", "TransformBox", Canvas),
    ("halopdf_imaging", "TransformPreview", Canvas),
    ("halopdf_pages", "PagePictures", Canvas),
    ("halopdf_pages", "TextMarks", Canvas),
    ("halopdf_system_print", "PrintDialog", Own),
    ("halopdf_review", "AnnotationOverlay", Canvas),
    ("halopdf_ui", "AboutDialog", Own),
    ("halopdf_ui", "Alert", Own),
    ("halopdf_ui", "AppShell", Own),
    ("halopdf_ui", "Bar", Chrome),
    ("halopdf_ui", "BarItems", Chrome),
    ("halopdf_ui", "Canvas", Canvas),
    ("halopdf_ui", "CanvasScrollbars", Canvas),
    ("halopdf_ui", "CaptionButton", Own),
    ("halopdf_ui", "CropOverlay", Canvas),
    ("halopdf_ui", "DialogFrame", Own),
    ("halopdf_ui", "DockArea", Own),
    ("halopdf_ui", "DockColumn", Own),
    ("halopdf_ui", "DockGroup", Own),
    ("halopdf_ui", "DockRoot", Own),
    ("halopdf_ui", "FloatingGroup", Own),
    ("halopdf_ui", "FlyoutButton", Chrome),
    ("halopdf_ui", "FormDialog", Own),
    ("halopdf_ui", "GroupGrip", Own),
    ("halopdf_ui", "HoverOutline", Canvas),
    ("halopdf_ui", "IconicColumn", Own),
    ("halopdf_ui", "ListManager", Own),
    ("halopdf_ui", "MenuBar", Chrome),
    ("halopdf_ui", "ModalDragStrip", Own),
    ("halopdf_ui", "Navigator", Canvas),
    ("halopdf_ui", "NavigatorZoomRow", Canvas),
    ("halopdf_ui", "NoticeCenter", Canvas),
    ("halopdf_ui", "Panel", Own),
    ("halopdf_ui", "ParamDialog", Own),
    ("halopdf_ui", "ParamRows", Own),
    ("halopdf_ui", "PasswordDialog", Own),
    ("halopdf_ui", "Pasteboard", Canvas),
    ("halopdf_ui", "PreviewPane", Own),
    ("halopdf_ui", "PreviewZoom", Own),
    ("halopdf_ui", "Prompt", Own),
    ("halopdf_ui", "PropertiesDialog", Own),
    ("halopdf_ui", "RasterDisplay", Canvas),
    ("halopdf_ui", "ReferencePoint", Chrome),
    ("halopdf_ui", "Rulers", Canvas),
    ("halopdf_ui", "SelectionOutline", Canvas),
    ("halopdf_ui", "ShellRegion", Own),
    ("halopdf_ui", "SmartGuides", Canvas),
    ("halopdf_ui", "SplitArea", Own),
    ("halopdf_ui", "SplitViews", Canvas),
    ("halopdf_ui", "Splitter", Own),
    ("halopdf_ui", "StackSections", Own),
    ("halopdf_ui", "StandardPrompt", Own),
    ("halopdf_ui", "StatusReadout", Chrome),
    ("halopdf_ui", "TaskBar", Canvas),
    ("halopdf_ui", "TitleBar", Chrome),
    ("halopdf_ui", "ToolRail", Chrome),
    ("halopdf_ui", "ToolbarDrawer", Chrome),
    ("halopdf_ui", "UnsavedChangesDialog", Own),
];

/// `(crate target, type name, story group, layout)` of each story group the old gallery laid out other than stacked:
/// in a grid of cases, or as the rows of a form. Sorted by crate target, name and group.
pub(super) const STORY_LAYOUTS: &[(&str, &str, &str, StoryLayout)] = &[
    ("halopdf_ui", "Rating", "Sizes", FormRows),
    ("halopdf_ui", "Slider", "Disabled", FormRows),
    ("halopdf_ui", "Slider", "Right to left", FormRows),
    ("halopdf_ui", "Slider", "Step", FormRows),
    ("halopdf_ui", "Slider", "Values", FormRows),
];
