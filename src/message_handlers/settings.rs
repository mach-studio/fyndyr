use crate::app::model::Fyndyr;

/// The settings.toml keys Show Hidden changes: hidden and read-only files are shown and hidden together.
pub const SHOW_HIDDEN_KEYS: &[&str] = &["show_hidden_files", "show_readonly_files"];

/// Cmd/Ctrl+Shift+.: shows or hides hidden (and read-only) files, and saves the choice.
pub fn toggle_hidden_files(model: &mut Fyndyr) {
    model.settings.show_hidden_files = !model.settings.show_hidden_files;
    model.settings.show_readonly_files = model.settings.show_hidden_files;
    save_settings(SHOW_HIDDEN_KEYS, model);
}

/// Saves the settings named in `keys` to settings.toml immediately and atomically.
/// Settings are saved when they change, not on quit, so a crash keeps them. Does nothing without a settings path.
pub fn save_settings(keys: &[&str], model: &Fyndyr) {
    let Some(path) = &model.settings_path else {
        return;
    };
    match model.settings.save_keys_to(path, keys) {
        Ok(()) => tracing::debug!("saved {} to {}", keys.join(", "), path.display()),
        Err(e) => tracing::warn!(
            "Couldn't save {} to {}: {e}",
            keys.join(", "),
            path.display()
        ),
    }
}
