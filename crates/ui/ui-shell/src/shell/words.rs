//! Built-in words of the shell family.

halopdf_ui::words! {
    /// The words of the shell family: the names of the window's regions (`appShell`), the opening card
    /// (`openingCard`), the caption buttons (`captionButton`) and the title bar (`titleBar`).
    pub struct ShellWords {
        window: "appShell.window" = "Window";
        document: "appShell.document" = "Document";
        document_tabs: "appShell.documentTabs" = "Document Tabs";
        options: "appShell.options" = "Options";
        status: "appShell.status" = "Status";
        screen_mode: "appShell.screenMode" = "Screen Mode";

        /// The title line of the opening card.
        opening: template "openingCard.title" = "Opening {name}…";

        /// The minimize button.
        minimize: "captionButton.minimize" = "Minimize";
        /// The maximize button.
        maximize: "captionButton.maximize" = "Maximize";
        /// The maximize button while the window is maximized.
        restore: "captionButton.restore" = "Restore";
        /// The close button.
        close: "captionButton.close" = "Close";

        /// The name of the title bar.
        title_bar: "titleBar.name" = "Title Bar";
        /// The description of a title that shows the mark of unsaved changes.
        unsaved: "titleBar.unsaved" = "Unsaved changes";
        /// A document title with the mark of unsaved changes.
        unsaved_title: template "titleBar.unsavedTitle" = "{title} *";
    }
}
