use crate::file_systems::operations::{FsError, FsErrorKind, FsResult};
use crate::services::file_ops::names::{available_name, duplicate_name};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// An item to copy or move.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransferSource {
    pub path: PathBuf,
    pub is_dir: bool,
}

/// Where the items go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transfer<'a> {
    /// Copies into a folder (Paste, drops); a taken name gets "copy" added.
    CopyInto(&'a Path),
    /// Copies into a folder on another file system: like `CopyInto`, but a folder can't end up inside itself.
    CopyAcross(&'a Path),
    /// Moves into a folder; items already in it stay put.
    MoveInto(&'a Path),
    /// Copies each item next to itself, named "… copy".
    Duplicate,
}

/// One planned copy or move.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransferStep {
    pub from: PathBuf,
    pub to: PathBuf,
}

/// Returns whether `folder` is `source` or inside it, by path components.
pub fn is_inside(folder: &Path, source: &Path) -> bool {
    folder.starts_with(source)
}

/// Plans where each source goes. Never picks an existing name (`exists` errors count as taken) or one another step uses.
/// Fails without planning anything if a folder would go into itself.
pub fn plan_transfer(
    sources: &[TransferSource],
    transfer: Transfer<'_>,
    mut exists: impl FnMut(&Path) -> FsResult<bool>,
) -> FsResult<Vec<TransferStep>> {
    let mut steps = Vec::new();
    let mut planned: HashSet<PathBuf> = HashSet::new();

    for source in sources {
        let name = source.path.file_name().ok_or_else(|| {
            FsError::new(FsErrorKind::InvalidName, &source.path, "has no file name")
        })?;
        let parent = source.path.parent().unwrap_or(Path::new("/"));

        let folder = match transfer {
            Transfer::CopyInto(folder)
            | Transfer::CopyAcross(folder)
            | Transfer::MoveInto(folder) => folder,
            Transfer::Duplicate => parent,
        };

        if source.is_dir
            && matches!(transfer, Transfer::CopyInto(_) | Transfer::MoveInto(_))
            && is_inside(folder, &source.path)
        {
            return Err(FsError::new(
                FsErrorKind::IntoItself,
                &source.path,
                format!(
                    "can't be copied or moved into itself ({})",
                    folder.display()
                ),
            ));
        }

        if matches!(transfer, Transfer::MoveInto(_)) && folder == parent {
            continue;
        }

        let mut taken = |candidate: &std::ffi::OsStr| {
            let path = folder.join(candidate);
            planned.contains(&path) || exists(&path).unwrap_or(true)
        };
        let name = match transfer {
            Transfer::Duplicate => duplicate_name(name, source.is_dir, &mut taken),
            _ => available_name(name, source.is_dir, &mut taken),
        }
        .ok_or_else(|| FsError::new(FsErrorKind::AlreadyExists, &source.path, "no free name"))?;

        let to = folder.join(name);
        planned.insert(to.clone());
        steps.push(TransferStep {
            from: source.path.clone(),
            to,
        });
    }

    Ok(steps)
}
