use std::ffi::{OsStr, OsString};
use std::fmt;
use std::path::Path;

/// Maximum attempts to find a free name.
pub const MAX_NAME_ATTEMPTS: usize = 10_000;

/// Longest file name most file systems accept, in bytes.
pub const MAX_NAME_BYTES: usize = 255;

/// Splits a name into stem and extension as Finder does:
/// folders and dotfiles (".bashrc") have no extension; "a.tar.gz" is "a.tar" + "gz".
fn split_name(name: &OsStr, is_dir: bool) -> (&OsStr, Option<&OsStr>) {
    if is_dir {
        return (name, None);
    }
    let path = Path::new(name);
    match (path.file_stem(), path.extension()) {
        (Some(stem), Some(extension)) if !extension.is_empty() => (stem, Some(extension)),
        _ => (name, None),
    }
}

/// Returns "photo" from "photo copy" or "photo copy 3", so copies of copies count up.
fn strip_copy_suffix(stem: &OsStr) -> &OsStr {
    let Some(text) = stem.to_str() else {
        return stem;
    };
    if let Some(original) = text.strip_suffix(" copy") {
        if !original.is_empty() {
            return OsStr::new(original);
        }
    }
    if let Some(index) = text.rfind(" copy ") {
        let number = &text[index + " copy ".len()..];
        if index > 0 && !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()) {
            return OsStr::new(&text[..index]);
        }
    }
    stem
}

/// Returns the `n`th copy name: "a copy.txt" for 1, then "a copy 2.txt", "a copy 3.txt", ...
pub fn copy_name(name: &OsStr, is_dir: bool, n: usize) -> OsString {
    let (stem, extension) = split_name(name, is_dir);
    let mut copy = strip_copy_suffix(stem).to_os_string();
    copy.push(" copy");
    if n > 1 {
        copy.push(format!(" {n}"));
    }
    if let Some(extension) = extension {
        copy.push(".");
        copy.push(extension);
    }
    copy
}

/// Returns the first free copy name for Duplicate: "a copy.txt", "a copy 2.txt", ...
pub fn duplicate_name(
    name: &OsStr,
    is_dir: bool,
    mut taken: impl FnMut(&OsStr) -> bool,
) -> Option<OsString> {
    (1..=MAX_NAME_ATTEMPTS)
        .map(|n| copy_name(name, is_dir, n))
        .find(|candidate| !taken(candidate))
}

/// Returns the name if free, otherwise the first free copy name (for Paste and drops).
pub fn available_name(
    name: &OsStr,
    is_dir: bool,
    mut taken: impl FnMut(&OsStr) -> bool,
) -> Option<OsString> {
    if !taken(name) {
        return Some(name.to_os_string());
    }
    duplicate_name(name, is_dir, taken)
}

/// Returns how many bytes of `name` to select when a rename starts.
/// Finder selects the stem, not the extension; folders, dotfiles and names without an extension are selected whole.
pub fn rename_selection_len(name: &str, is_dir: bool) -> usize {
    if is_dir {
        return name.len();
    }
    match Path::new(name).extension().and_then(|ext| ext.to_str()) {
        Some(extension) if !extension.is_empty() => name.len().saturating_sub(extension.len() + 1),
        _ => name.len(),
    }
}

/// Returns the first free "Untitled folder", "Untitled folder 2", ... name.
pub fn untitled_name(base: &str, mut taken: impl FnMut(&OsStr) -> bool) -> Option<OsString> {
    (1..=MAX_NAME_ATTEMPTS)
        .map(|n| match n {
            1 => OsString::from(base),
            n => OsString::from(format!("{base} {n}")),
        })
        .find(|candidate| !taken(candidate))
}

/// Why a typed name can't be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameError {
    Empty,
    /// "." and ".." name the folder itself and its parent.
    Reserved,
    ContainsSlash,
    ContainsNul,
    TooLong,
}

impl fmt::Display for NameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            NameError::Empty => "a name can't be empty",
            NameError::Reserved => "\".\" and \"..\" can't be used as names",
            NameError::ContainsSlash => "a name can't contain \"/\"",
            NameError::ContainsNul => "a name can't contain a NUL character",
            NameError::TooLong => "the name is too long",
        })
    }
}

/// Checks a typed file or folder name. Spaces are kept, but a name of only spaces counts as empty.
pub fn validate_file_name(text: &str) -> Result<&str, NameError> {
    if text.trim().is_empty() {
        Err(NameError::Empty)
    } else if text == "." || text == ".." {
        Err(NameError::Reserved)
    } else if text.contains('/') {
        Err(NameError::ContainsSlash)
    } else if text.contains('\0') {
        Err(NameError::ContainsNul)
    } else if text.len() > MAX_NAME_BYTES {
        Err(NameError::TooLong)
    } else {
        Ok(text)
    }
}

#[cfg(test)]
mod tests {
    use super::rename_selection_len;

    #[test]
    fn rename_highlights_the_stem_and_keeps_the_extension() {
        assert_eq!(rename_selection_len("notes.txt", false), "notes".len());
        assert_eq!(rename_selection_len("a.tar.gz", false), "a.tar".len());
        assert_eq!(rename_selection_len(".bashrc", false), ".bashrc".len());
        assert_eq!(
            rename_selection_len("Untitled file", false),
            "Untitled file".len()
        );
        assert_eq!(
            rename_selection_len("Untitled folder", true),
            "Untitled folder".len()
        );
    }
}
