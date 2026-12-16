use ssh2::{Session, Sftp};
use std::fmt::{Debug, Formatter, Result};
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, TryLockError};
use uuid::Uuid;

pub struct RemoteSession {
    pub id: Uuid,
    pub ssh: Arc<Mutex<Session>>,
    pub sftp: Arc<Mutex<Sftp>>,
    pub home_dir: PathBuf,
}

impl Clone for RemoteSession {
    fn clone(&self) -> Self {
        Self {
            id: self.id,
            sftp: self.sftp.clone(),
            ssh: self.ssh.clone(),
            home_dir: self.home_dir.clone(),
        }
    }
}

/// Sessions are the same connection when their ids match: two connections to one server are different sessions.
impl PartialEq for RemoteSession {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for RemoteSession {}

impl Hash for RemoteSession {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

impl Debug for RemoteSession {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        let banner = describe_locked(&self.ssh, |ssh| ssh.banner().map(str::to_owned));
        f.debug_struct("RemoteSession")
            .field("id", &self.id)
            .field("ssh", &format_args!("{banner}"))
            .field("home_dir", &self.home_dir)
            .finish()
    }
}

/// Returns what is behind a lock, for debug output, without waiting for it or panicking if it is poisoned.
pub fn describe_locked<T, D: Debug>(mutex: &Mutex<T>, describe: impl FnOnce(&T) -> D) -> String {
    match mutex.try_lock() {
        Ok(value) => format!("{:?}", describe(&value)),
        Err(TryLockError::WouldBlock) => "<locked>".to_string(),
        Err(TryLockError::Poisoned(_)) => "<poisoned>".to_string(),
    }
}
