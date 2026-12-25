//! The components index (`docs/components-index.md`) is what the registrations give, and the level tables name only
//! registered types.

use halopdf_ui::contract::stale_table_rows;
use halopdf_ui::testing::index::components_index;
use halopdf_ui::testing::library_registrations;
use halopdf_ui::testing::trial;
use std::path::Path;

#[trial]
fn the_committed_components_index_is_what_the_registrations_give() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let file = root.join("docs/components-index.md");
    let registry = library_registrations();
    let registrations: Vec<_> = registry.registrations().iter().collect();
    let index = components_index(&root, &registrations);
    if std::env::var_os("UPDATE_COMPONENTS_INDEX").is_some() {
        std::fs::write(&file, &index).unwrap();
    }
    let committed = std::fs::read_to_string(&file).unwrap_or_default();
    assert!(
        committed == index,
        "docs/components-index.md is stale; run `UPDATE_COMPONENTS_INDEX=1 cargo test -p halopdf-ui --test it components_index`"
    );
}

/// Guards against a surface or story layout row whose type or story group is gone; the library's crates are linked
/// together only here.
#[trial]
fn the_level_tables_name_only_registered_types_and_story_groups() {
    let registry = library_registrations();
    let stale = stale_table_rows(&registry);
    assert!(stale.is_empty(), "stale level table rows: {stale:#?}");
}
