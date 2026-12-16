use crate::app::model::Fyndyr;
use crate::file_systems::entry::FileSystemEntry;
use std::path::Path;

/// Returns the items shown: the search results while searching, otherwise the folder's own.
pub fn shown_items(model: &Fyndyr) -> &[FileSystemEntry] {
    if model.search.is_active() {
        &model.search.results
    } else {
        &model.file_system_entries
    }
}

/// Returns a search result's folder relative to the searched folder, or `None` if directly in it.
pub fn relative_folder(entry: &FileSystemEntry, root: &Path) -> Option<String> {
    let folder = entry.path.parent()?.strip_prefix(root).ok()?;
    if folder.as_os_str().is_empty() {
        None
    } else {
        Some(folder.display().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn entry(path: &str) -> FileSystemEntry {
        FileSystemEntry::new(PathBuf::from(path), None)
    }

    #[test]
    fn folder_is_relative_to_the_search_root() {
        let root = Path::new("/home/kenny");
        assert_eq!(
            relative_folder(&entry("/home/kenny/Music/horn/a.flac"), root),
            Some("Music/horn".to_string())
        );
        assert_eq!(relative_folder(&entry("/home/kenny/horn.txt"), root), None);
    }

    #[test]
    fn searching_shows_the_results_not_the_folder() {
        let mut model = Fyndyr {
            file_system_entries: vec![entry("/home/kenny/Desktop")],
            ..Default::default()
        };
        assert_eq!(shown_items(&model).len(), 1);

        model.search.text = "horn".to_string();
        model
            .search
            .choose(crate::services::search::query::SearchMode::Name);
        model.search.results = vec![entry("/home/kenny/a/horn"), entry("/home/kenny/b/horn")];
        assert_eq!(
            shown_items(&model)[0].path,
            PathBuf::from("/home/kenny/a/horn")
        );
        assert_eq!(shown_items(&model).len(), 2);
    }
}
