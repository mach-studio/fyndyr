mod common;

use fyndyr::file_systems::local::*;

macro_rules! local_cases {
    ($($name:ident),* $(,)?) => {
        $(
            #[test]
            fn $name() {
                let dir = tempfile::tempdir().unwrap();
                common::$name(&FileSystemLocal::new(), dir.path());
            }
        )*
    };
}

local_cases!(
    create_file_makes_an_empty_file,
    create_file_never_replaces,
    create_dir_never_replaces,
    exists_and_entry_type,
    metadata_of_missing_is_none,
    rename_moves,
    rename_never_overwrites,
    rename_missing_is_not_found,
    read_preview_reads_regular_files_only,
    remove_file_and_empty_dir,
    list_dir_lists_children,
    symlinks_are_links,
    reader_and_writer_round_trip,
    create_writer_never_replaces,
    links_to_folders_are_listed_as_links,
    missing_paths_are_not_found,
    unreadable_file_is_permission_denied,
);

#[test]
fn every_case_is_run_here() {
    // Keep the macro list above in step with common::CASES
    assert_eq!(common::CASES.len(), 17);
}
