use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Debug, Default)]
pub struct LaunchPlan {
    pub folders: Vec<PathBuf>,
    pub problems: Vec<String>,
}

impl LaunchPlan {
    /// Resolves each argument, using a file's parent folder, and keeps the argument order.
    pub fn from_args(args: impl IntoIterator<Item = OsString>) -> Self {
        let mut plan = Self::default();
        let mut seen = HashSet::new();
        for (index, argument) in args.into_iter().enumerate() {
            if index == 0 && argument == "--" {
                continue;
            }
            let supplied = PathBuf::from(argument);
            let folder = fs::canonicalize(&supplied).and_then(|path| {
                if fs::metadata(&path)?.is_dir() {
                    Ok(path)
                } else {
                    path.parent().map(Path::to_path_buf).ok_or_else(|| {
                        io::Error::new(io::ErrorKind::InvalidInput, "the item has no parent folder")
                    })
                }
            });
            match folder {
                Ok(folder) if seen.insert(folder.clone()) => plan.folders.push(folder),
                Ok(_) => {}
                Err(error) => plan
                    .problems
                    .push(format!("Could not open {}: {error}", supplied.display())),
            }
        }
        plan
    }

    /// Keeps the first folder for this process and opens each other folder in its own window.
    /// Each child gets one path, so it never launches further windows.
    pub fn spawn_additional_windows(&mut self) {
        if self.folders.len() < 2 {
            return;
        }
        let executable = std::env::current_exe();
        self.spawn_additional_with(|folder| {
            let executable = executable
                .as_ref()
                .map_err(|error| io::Error::new(error.kind(), error.to_string()))?;
            let mut child = Command::new(executable).arg("--").arg(folder).spawn()?;
            // Reaps the child off the UI thread so it doesn't become a zombie.
            std::thread::spawn(move || {
                if let Err(error) = child.wait() {
                    tracing::warn!("Couldn't wait for an additional Fyndyr window: {error}");
                }
            });
            Ok(())
        });
    }

    fn spawn_additional_with(&mut self, mut launch: impl FnMut(&Path) -> io::Result<()>) {
        for folder in self.folders.iter().skip(1) {
            if let Err(error) = launch(folder) {
                self.problems.push(format!(
                    "Could not open another window for {}: {error}",
                    folder.display()
                ));
            }
        }
    }
}

/// Opens another Fyndyr window at its default location, as Finder's New Window does.
/// Passes no folder, so the child doesn't launch further windows.
pub fn spawn_default_window() -> io::Result<()> {
    let executable = std::env::current_exe()?;
    let mut child = Command::new(executable).spawn()?;
    std::thread::spawn(move || {
        if let Err(error) = child.wait() {
            tracing::warn!("Couldn't wait for a new Fyndyr window: {error}");
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::LaunchPlan;
    use std::io;
    use std::path::{Path, PathBuf};

    #[test]
    fn additional_windows_get_every_remaining_folder_once() {
        let mut plan = LaunchPlan {
            folders: vec![
                PathBuf::from("/first"),
                PathBuf::from("/second"),
                PathBuf::from("/third"),
            ],
            ..Default::default()
        };
        let mut opened = Vec::new();
        plan.spawn_additional_with(|folder| {
            opened.push(folder.to_path_buf());
            Ok(())
        });
        assert_eq!(opened, [PathBuf::from("/second"), PathBuf::from("/third")]);
        assert_eq!(plan.folders[0], Path::new("/first"));
        assert!(plan.problems.is_empty());
    }

    #[test]
    fn a_failed_window_does_not_discard_later_requests() {
        let mut plan = LaunchPlan {
            folders: vec![
                PathBuf::from("/first"),
                PathBuf::from("/second"),
                PathBuf::from("/third"),
            ],
            ..Default::default()
        };
        let mut attempts = Vec::new();
        plan.spawn_additional_with(|folder| {
            attempts.push(folder.to_path_buf());
            if folder == Path::new("/second") {
                Err(io::ErrorKind::PermissionDenied.into())
            } else {
                Ok(())
            }
        });
        assert_eq!(attempts.len(), 2);
        assert_eq!(plan.problems.len(), 1);
        assert!(plan.problems[0].contains("/second"));
    }

    #[test]
    fn a_single_path_never_launches_a_child() {
        let mut plan = LaunchPlan {
            folders: vec![PathBuf::from("/one")],
            ..Default::default()
        };
        plan.spawn_additional_with(|_| panic!("must not launch another process"));
    }
}
