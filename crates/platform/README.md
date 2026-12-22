# halopdf-platform

Layer L7 holds operating-system services that the desktop app (`halopdf-ui-egui`) and the app's start-up code need, and that must not depend on the UI (`xtask/src/layers.rs` allows the edge from `ui-egui`). It has no UI dependencies; macOS filesystem calls use the safe `rustix` wrapper.
