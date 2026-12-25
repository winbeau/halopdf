#[cfg(target_os = "macos")]
pub(super) mod macos_association;
pub(super) mod open_worker;
pub mod ui_scale;

/// Wall time for comparing PDF and filesystem timestamps.
pub(super) fn wall_time() -> std::time::SystemTime {
    std::time::SystemTime::now()
}
