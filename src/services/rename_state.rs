use crate::services::rename_target::RenameTarget;

#[derive(Clone, Debug)]
pub struct RenameState {
    pub target: RenameTarget,
    pub text: String,
}

/// Id of the text field used while renaming.
pub const RENAME_FIELD_ID: &str = "rename_text";
