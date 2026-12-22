//! The release and source Flatpaks grant the same permissions, and none that only an updater needs:
//! HaloPDF has no updater, so it neither talks to the host's Flatpak service (a way out of the
//! sandbox) nor reads another application's version store.
fn finish_args(manifest: &str) -> Vec<&str> {
    manifest
        .split("finish-args:")
        .nth(1)
        .unwrap_or_default()
        .lines()
        .take_while(|line| line.is_empty() || line.starts_with(' ') || line.starts_with('#'))
        .filter_map(|line| line.trim().strip_prefix("- "))
        .map(|arg| arg.trim_matches(['\'', '"']))
        .collect()
}

#[test]
fn flatpak_permissions_agree_and_leave_out_the_updater() {
    let manifests = [
        include_str!("../../../packaging/linux/flatpak/io.github.winbeau.halopdf.bundle.yml"),
        include_str!("../../../packaging/linux/flatpak/io.github.winbeau.halopdf.yml"),
    ];
    let args = manifests.map(finish_args);
    assert!(!args[0].is_empty(), "the release manifest lists its permissions");
    assert_eq!(args[0], args[1], "source and release permissions must agree");
    for permissions in args {
        for refused in ["--talk-name=org.freedesktop.Flatpak", "--filesystem=xdg-data/ArtCraft/versions:ro"] {
            assert!(!permissions.contains(&refused), "an updater's permission is still granted: {refused}");
        }
    }
}
