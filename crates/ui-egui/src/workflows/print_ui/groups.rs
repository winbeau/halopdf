//! The groups of the Print dialog that fold, and what a closed one says about its settings.

use halopdf_engine::print::{Content, Orientation, SizeMode, Subset, spool::Duplex};
use halopdf_ui::runtime::env::Label;

use super::draft::{Handling, PrintDraft};

/// A group of the dialog that folds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    /// The preview beside the copies and the pages to print; open until the user folds it.
    Pages,
    Paper,
    Layout,
    /// Two-sided printing and colour.
    Sides,
    More,
}

impl Group {
    /// Every group, in the dialog's order.
    pub const ALL: [Group; 5] = [Group::Pages, Group::Paper, Group::Layout, Group::Sides, Group::More];

    /// The name the settings file keeps an open group under.
    pub const fn id(self) -> &'static str {
        match self {
            Group::Pages => "pages",
            Group::Paper => "paper",
            Group::Layout => "layout",
            Group::Sides => "sides",
            Group::More => "more",
        }
    }

    /// The group a settings file names; `None` for a name this version has no group for.
    pub fn from_id(id: &str) -> Option<Group> {
        Group::ALL.into_iter().find(|group| group.id() == id)
    }

    /// The action a press of the group's heading files.
    pub(super) fn action(self) -> String {
        format!("fold.{}", self.id())
    }

    pub(super) fn title(self) -> Label {
        let title = match self {
            Group::Pages => tl!("Copies & Pages"),
            Group::Paper => tl!("Paper & Orientation"),
            Group::Layout => tl!("Scale & Layout"),
            Group::Sides => tl!("Two-sided & Colour"),
            Group::More => tl!("More options"),
        };
        Label::from(title.to_owned())
    }
}

impl PrintDraft {
    /// Whether `group` is open.
    pub fn is_open(&self, group: Group) -> bool {
        self.open_groups.contains(&group)
    }

    /// Opens a closed group and closes an open one.
    pub fn toggle_group(&mut self, group: Group) {
        if self.is_open(group) {
            self.open_groups.retain(|open| *open != group);
        } else {
            self.open_groups.push(group);
        }
    }

    /// What `group` is set to, in a few words, for its heading while it is closed.
    pub(super) fn summary(&self, group: Group) -> Label {
        let words = match group {
            Group::Pages => Vec::new(),
            Group::Paper => vec![tl!(self.paper_name().as_str()).to_owned(), orientation_name(self.orientation).to_owned()],
            Group::Layout => vec![self.layout_summary()],
            Group::Sides => {
                let sides = if self.handling == Handling::Booklet { tl!("Booklet") } else { duplex_name(self.duplex) };
                vec![sides.to_owned(), colour_name(self.grayscale).to_owned()]
            }
            Group::More => self.more_summary(),
        };
        Label::from(words.join(" · "))
    }

    fn layout_summary(&self) -> String {
        let percent = |value: f64| format!("{value:.0}%");
        match self.handling {
            Handling::Size => match self.size {
                SizeMode::Custom(_) => percent(self.custom_scale),
                mode => size_name(mode).to_owned(),
            },
            Handling::Multiple => {
                let count = if self.custom_grid { self.cols * self.rows } else { self.per_sheet };
                crate::i18n::fmt(tl!("{n} pages per sheet"), &[("n", &count.to_string())])
            }
            Handling::Poster => format!("{} · {}", handling_name(Handling::Poster), percent(self.poster_scale)),
            other => handling_name(other).to_owned(),
        }
    }

    /// What is printed, and the options that are not as they start.
    fn more_summary(&self) -> Vec<String> {
        let mut words = vec![content_name(self.content).to_owned()];
        if self.subset != Subset::All {
            words.push(subset_name(self.subset).to_owned());
        }
        if self.reverse {
            words.push(tl!("Reverse pages").to_owned());
        }
        if self.as_image {
            words.push(format!("{:.0} dpi", self.dpi));
        }
        words
    }
}

pub(super) fn handling_name(handling: Handling) -> &'static str {
    match handling {
        Handling::Size => tl!("One page per sheet"),
        Handling::Multiple => tl!("Several pages per sheet"),
        Handling::Booklet => tl!("Booklet"),
        Handling::Poster => tl!("Poster over several sheets"),
        Handling::Label => tl!("Shipping label"),
    }
}

pub(super) fn size_name(size: SizeMode) -> &'static str {
    match size {
        SizeMode::Fit => tl!("Fit to paper"),
        SizeMode::Actual => tl!("Actual size"),
        SizeMode::Shrink => tl!("Shrink oversized pages"),
        SizeMode::Custom(_) => tl!("Custom scale"),
    }
}

pub(super) fn orientation_name(orientation: Orientation) -> &'static str {
    match orientation {
        Orientation::Auto => tl!("Auto"),
        Orientation::Portrait => tl!("Portrait"),
        Orientation::Landscape => tl!("Landscape"),
    }
}

pub(super) fn duplex_name(duplex: Option<Duplex>) -> &'static str {
    match duplex {
        None => tl!("Printer default"),
        Some(Duplex::Off) => tl!("One-sided"),
        Some(Duplex::LongEdge) => tl!("Two-sided, turned on the long edge"),
        Some(Duplex::ShortEdge) => tl!("Two-sided, turned on the short edge"),
    }
}

pub(super) fn colour_name(grayscale: bool) -> &'static str {
    if grayscale { tl!("Grayscale") } else { tl_ctx!("printed in", "Colour") }
}

pub(super) fn content_name(content: Content) -> &'static str {
    match content {
        Content::Document => tl!("Document"),
        Content::DocumentAndMarkups => tl!("Document and markups"),
        Content::DocumentAndStamps => tl!("Document and stamps"),
        Content::FormFieldsOnly => tl!("Form fields only"),
    }
}

pub(super) fn subset_name(subset: Subset) -> &'static str {
    match subset {
        Subset::All => tl!("All pages in range"),
        Subset::Odd => tl!("Odd pages only"),
        Subset::Even => tl!("Even pages only"),
    }
}
