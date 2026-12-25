//! Built-in words of the canvas controls family.

halopdf_ui::words! {
    /// The words of the canvas controls: the guides' accessible names and position labels (`guides`), the
    /// marquee's accessible description (`marquee`) and the row labels of the brush resize readout
    /// (`brushResize`).
    pub struct CanvasControlWords {
        vertical: "guides.vertical" = "Vertical guide";
        horizontal: "guides.horizontal" = "Horizontal guide";
        x: "guides.x" = "X";
        y: "guides.y" = "Y";

        bounds: template "marquee.bounds" = "{width} × {height} at {x}, {y}";

        diameter: "brushResize.diameter" = "Diameter:";
        opacity: "brushResize.opacity" = "Opacity:";
        density: "brushResize.density" = "Density:";

        task_bar_move: "taskBar.move" = "Move bar";
        task_bar_more: "taskBar.more" = "More options";
        task_bar_hide: "taskBar.hide" = "Hide bar";
        task_bar_reset: "taskBar.reset" = "Reset bar position";
        task_bar_pin: "taskBar.pin" = "Pin bar position";
    }
}
