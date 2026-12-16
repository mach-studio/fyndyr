use crate::file_systems::tagged_entries::TaggedEntries;
use crate::hosts::drive::Drive;
use crate::hosts::erase::EraseRequest;
use crate::hosts::ssh_connect::UnverifiedHostKey;

/// What happens when the dialog is accepted.
#[derive(Debug)]
pub enum ConfirmAction {
    /// Deletes for good, where there is no trash (e.g. on a remote host).
    DeletePermanently(TaggedEntries),
    /// Adds a host's key to known_hosts, then connects again.
    TrustHostKey(UnverifiedHostKey),
    /// Erases everything in the system Trash.
    EmptyTrash,
    /// Checks a volume with First Aid (read-only).
    FirstAid(Drive),
    /// Erases a removable volume as chosen on the Erase sheet.
    Erase(EraseRequest),
}

#[derive(Debug)]
pub struct ConfirmDialog {
    pub title: String,
    pub message: String,
    /// The button that goes ahead (Cancel is always offered).
    pub confirm_label: String,
    /// Shows the button as dangerous (it can't be undone).
    pub destructive: bool,
    pub action: ConfirmAction,
}

impl ConfirmDialog {
    /// Uses Finder's wording for "Delete Immediately".
    pub fn delete_permanently(items: TaggedEntries) -> Self {
        let (title, message) = match items.entries.as_slice() {
            [entry] => (
                format!(
                    "Are you sure you want to delete \u{201c}{}\u{201d}?",
                    entry
                        .path
                        .file_name()
                        .map(|name| name.to_string_lossy())
                        .unwrap_or_default()
                ),
                "This item will be deleted immediately. You can\u{2019}t undo this action.",
            ),
            entries => (
                format!(
                    "Are you sure you want to delete these {} items?",
                    entries.len()
                ),
                "These items will be deleted immediately. You can\u{2019}t undo this action.",
            ),
        };
        Self {
            title,
            message: message.to_string(),
            confirm_label: "Delete".to_string(),
            destructive: true,
            action: ConfirmAction::DeletePermanently(items),
        }
    }

    /// Uses Finder's wording for Empty Trash. The confirm button is the default action, since Empty Trash… was already chosen.
    pub fn empty_trash() -> Self {
        Self {
            title: "Are you sure you want to permanently erase the items in the Trash?".to_string(),
            message: if cfg!(target_os = "linux") {
                "This empties the home Trash shown in Fyndyr. Trash on other volumes is kept. You can\u{2019}t undo this action.".to_string()
            } else {
                "You can\u{2019}t undo this action.".to_string()
            },
            confirm_label: "Empty Trash".to_string(),
            destructive: false,
            action: ConfirmAction::EmptyTrash,
        }
    }

    /// Asks before First Aid, as Disk Utility does; the check is read-only and may need an administrator password.
    pub fn first_aid(drive: Drive) -> Self {
        Self {
            title: format!("Run First Aid on \u{201c}{}\u{201d}?", drive.volume_label()),
            message: "First Aid checks the volume for errors without changing anything \
                      (fsck -n). It may ask for an administrator password, and a volume \
                      in use can report problems that aren\u{2019}t there."
                .to_string(),
            confirm_label: "Run".to_string(),
            destructive: false,
            action: ConfirmAction::FirstAid(drive),
        }
    }

    /// Asks before Erase; nothing has been touched yet.
    pub fn erase(request: EraseRequest) -> Self {
        let name = request.drive.volume_label();
        let what = if request.scheme.whole_disk() {
            "All data on this disk, including any other volumes on it, will be permanently \
             deleted."
        } else {
            "All data on this volume will be permanently deleted."
        };
        Self {
            title: format!("Erase \u{201c}{name}\u{201d}?"),
            message: format!(
                "{what} It will become \u{201c}{}\u{201d}, formatted as {} ({}). You \
                 can\u{2019}t undo this action.",
                request.volume_name(),
                request.format.label(),
                request.scheme.label()
            ),
            confirm_label: "Erase".to_string(),
            destructive: true,
            action: ConfirmAction::Erase(request),
        }
    }

    /// Asks about a host key known_hosts doesn't vouch for, showing its fingerprint.
    /// If the host is known by keys of other types, warns instead, as OpenSSH does: a new key type
    /// may mean an interception, so it is shown as dangerous.
    pub fn trust_host_key(host_label: &str, host: UnverifiedHostKey) -> Self {
        let label = if host_label.is_empty() {
            host.name.as_str()
        } else {
            host_label
        };
        if !host.known_types.is_empty() {
            return Self {
                title: format!("Warning: \u{201c}{label}\u{201d} offered a new kind of host key"),
                message: format!(
                    "Fyndyr knows {} by its {} key, but this time it offered a {} key \
                     that was never seen from it. A server upgrade can do this, but so \
                     can someone intercepting the connection. Its {} key fingerprint \
                     is\n{}\nOnly trust it if it matches the host\u{2019}s own \
                     (ssh-keygen -lf on the host). Trusting it adds it to \
                     ~/.ssh/known_hosts, next to the keys already there.",
                    host.name,
                    host.known_type_labels(),
                    host.key.type_label(),
                    host.key.type_label(),
                    host.key.fingerprint()
                ),
                confirm_label: "Trust New Key and Connect".to_string(),
                destructive: true,
                action: ConfirmAction::TrustHostKey(host),
            };
        }
        Self {
            title: format!("Trust \u{201c}{label}\u{201d}?"),
            message: format!(
                "Fyndyr hasn\u{2019}t connected to {} before, so it can\u{2019}t tell \
                 it\u{2019}s the right host. Its {} key fingerprint is\n{}\n\
                 Compare it with the host\u{2019}s own (ssh-keygen -lf on the host). \
                 Trusting it adds it to ~/.ssh/known_hosts.",
                host.name,
                host.key.type_label(),
                host.key.fingerprint()
            ),
            confirm_label: "Trust and Connect".to_string(),
            destructive: false,
            action: ConfirmAction::TrustHostKey(host),
        }
    }

    /// Returns the action to take.
    pub fn accept(self) -> ConfirmAction {
        self.action
    }

    /// Returns whether Return confirms: not for destructive warnings (permanent delete, Erase, an unexpected host key).
    pub fn confirms_on_return(&self) -> bool {
        !self.destructive
    }
}
